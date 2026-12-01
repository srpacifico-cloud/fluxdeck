//! Núcleo do player: sessão de torrent (librqbit) + servidor HTTP local de streaming.
//!
//! Diferente do Stremio (torrent-stream/Node: ~35-55 conexões, teto de ~2,5 MB/s,
//! buffer de 15 MB), aqui não há limite de velocidade e o número de peers é alto.
use std::{net::SocketAddr, path::PathBuf, sync::Arc};

use anyhow::Result;
use librqbit_dualstack_sockets::{BindOpts, TcpListener};
use librqbit::{
    api::Api,
    http_api::{HttpApi, HttpApiOptions},
    ListenerMode, ListenerOptions, Session, SessionOptions,
};

pub use librqbit;

pub struct Engine {
    pub session: Arc<Session>,
    pub http_addr: SocketAddr,
    /// Senha da API HTTP (usuário `fluxdeck`): sem ela, qualquer página do navegador ou processo local controlaria os torrents.
    pub token: String,
}

/// Token aleatório (hex, 192 bits) lido do sistema; falha em vez de cair para algo previsível.
pub fn random_token() -> Result<String> {
    use std::io::Read;
    let mut raw = [0u8; 24];
    std::fs::File::open("/dev/urandom")?.read_exact(&mut raw)?;
    Ok(raw.iter().map(|b| format!("{b:02x}")).collect())
}

impl Engine {
    /// Inicia a sessão e o servidor HTTP (API + `/torrents/{id}/stream/{file}`) em `127.0.0.1`.
    pub async fn start(download_dir: PathBuf, http_port: u16, peer_limit: usize) -> Result<Self> {
        let opts = SessionOptions {
            // DHT liga por padrão no librqbit; `None` o desativaria.
            peer_limit: Some(peer_limit),
            listen: Some(ListenerOptions {
                mode: ListenerMode::TcpAndUtp,
                enable_upnp_port_forwarding: true,
                ..Default::default()
            }),
            ..Default::default()
        };
        let session = Session::new_with_opts(download_dir, opts).await?;

        let api = Api::new(session.clone(), None, None);
        let http_addr: SocketAddr = ([127, 0, 0, 1], http_port).into();
        // porta ocupada por outro programa: em vez de abortar o app, usa uma porta livre qualquer
        let bind = |addr: SocketAddr| TcpListener::bind_tcp(addr, BindOpts { request_dualstack: false, ..Default::default() });
        let listener = bind(http_addr).or_else(|_| bind(([127, 0, 0, 1], 0).into()))?;
        let http_addr = listener.bind_addr();
        let token = random_token()?;
        let http = HttpApi::new(
            api,
            Some(HttpApiOptions { allow_create: false, basic_auth: Some(("fluxdeck".into(), token.clone())), ..Default::default() }),
        );
        tokio::spawn(async move {
            if let Err(e) = http.make_http_api_and_run(listener, None).await {
                eprintln!("http api error: {e:#}");
            }
        });
        Ok(Self { session, http_addr, token })
    }

    /// URL de streaming de um arquivo de um torrent já adicionado, com as credenciais embutidas (mpv e ffmpeg aceitam).
    pub fn stream_url(&self, torrent_id: usize, file_idx: usize) -> String {
        format!("http://fluxdeck:{}@{}/torrents/{}/stream/{}", self.token, self.http_addr, torrent_id, file_idx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A API HTTP exige a senha: sem ela (como uma página do navegador) responde 401; com ela, 200.
    #[tokio::test]
    async fn api_exige_senha() {
        let dir = std::env::temp_dir().join(format!("fluxdeck-core-test-{}", std::process::id()));
        let e = Engine::start(dir.clone(), 0, 10).await.unwrap();
        let base = format!("http://{}/torrents", e.http_addr);
        let anon = tokio::task::spawn_blocking({
            let base = base.clone();
            move || http_status(&base, None)
        });
        assert_eq!(anon.await.unwrap(), 401);
        let auth = format!("fluxdeck:{}", e.token);
        assert_eq!(tokio::task::spawn_blocking(move || http_status(&base, Some(&auth))).await.unwrap(), 200);
        assert!(e.stream_url(1, 0).contains(&format!("fluxdeck:{}@", e.token)));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// GET mínimo via TCP (evita depender de um cliente HTTP só para o teste).
    fn http_status(url: &str, userpass: Option<&str>) -> u16 {
        use std::io::{Read, Write};
        let rest = url.strip_prefix("http://").unwrap();
        let (host, path) = rest.split_once('/').unwrap();
        let mut s = std::net::TcpStream::connect(host).unwrap();
        let auth = userpass.map(|u| format!("Authorization: Basic {}\r\n", b64(u.as_bytes()))).unwrap_or_default();
        write!(s, "GET /{path} HTTP/1.1\r\nHost: {host}\r\n{auth}Connection: close\r\n\r\n").unwrap();
        let mut out = String::new();
        s.read_to_string(&mut out).unwrap();
        out.split_whitespace().nth(1).unwrap().parse().unwrap()
    }

    fn b64(b: &[u8]) -> String {
        const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut o = String::new();
        for c in b.chunks(3) {
            let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
            for i in 0..4 {
                if i <= c.len() { o.push(T[(n >> (18 - 6 * i) & 63) as usize] as char) } else { o.push('=') }
            }
        }
        o
    }
}
