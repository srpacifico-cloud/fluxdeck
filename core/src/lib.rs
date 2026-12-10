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

pub fn basic_auth_header(token: &str) -> String {
    use base64::{engine::general_purpose::STANDARD, Engine as _};
    format!("Authorization: Basic {}", STANDARD.encode(format!("fluxdeck:{token}")))
}

/// Token aleatório (hex, 192 bits) lido do sistema; falha em vez de cair para algo previsível.
pub fn random_token() -> Result<String> {
    let mut raw = [0u8; 24];
    getrandom::fill(&mut raw).map_err(|e| anyhow::anyhow!("sem fonte de aleatoriedade do sistema: {e}"))?;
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

    /// URL de streaming de um arquivo de um torrent já adicionado. Quem abre precisa mandar `auth_header()`.
    pub fn stream_url(&self, torrent_id: usize, file_idx: usize) -> String {
        format!("http://{}/torrents/{}/stream/{}", self.http_addr, torrent_id, file_idx)
    }

    /// Cabeçalho `Authorization` da API. Vai sempre explícito (e não como usuário:senha na URL): o ffmpeg do libmpv
    /// só tenta de novo com a senha da URL quando não há `http-header-fields`, e o app sempre define essa opção.
    pub fn auth_header(&self) -> String {
        basic_auth_header(&self.token)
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
        assert!(!e.stream_url(1, 0).contains('@'), "a URL não leva a senha");
        assert!(e.auth_header().starts_with("Authorization: Basic "));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Reproduz o uso real: torrent já completo no disco, stream com Range e senha (como o mpv faz).
    #[tokio::test]
    async fn stream_de_arquivo_completo_com_senha() {
        use librqbit::{create_torrent, spawn_utils::BlockingSpawner, AddTorrent, AddTorrentOptions, AddTorrentResponse, CreateTorrentOptions};
        let dir = std::env::temp_dir().join(format!("fluxdeck-core-stream-{}", std::process::id()));
        let media = dir.join("media");
        std::fs::create_dir_all(&media).unwrap();
        let file = media.join("ep.mkv");
        let data: Vec<u8> = (0..3_000_000u32).map(|i| (i % 251) as u8).collect();
        std::fs::write(&file, &data).unwrap();
        let t = create_torrent(&file, CreateTorrentOptions::default(), &BlockingSpawner::new(1)).await.unwrap();
        let e = Engine::start(dir.join("state"), 0, 10).await.unwrap();
        let resp = e
            .session
            .add_torrent(AddTorrent::from_bytes(t.as_bytes().unwrap()), Some(AddTorrentOptions { overwrite: true, output_folder: Some(media.to_string_lossy().into_owned()), ..Default::default() }))
            .await
            .unwrap();
        let h = match resp {
            AddTorrentResponse::Added(_, h) | AddTorrentResponse::AlreadyManaged(_, h) => h,
            _ => panic!("list_only"),
        };
        h.wait_until_initialized().await.unwrap();
        let url = e.stream_url(h.id(), 0);
        let path = url.strip_prefix(&format!("http://{}", e.http_addr)).unwrap().to_string();
        let addr = e.http_addr;
        let auth = format!("fluxdeck:{}", e.token);
        let (status, body_len) = tokio::task::spawn_blocking(move || raw_get(&addr.to_string(), &path, Some(&auth), Some("bytes=1000-1999"))).await.unwrap();
        assert_eq!(status, 206, "stream com Range e senha");
        assert_eq!(body_len, 1000);
        let _ = std::fs::remove_dir_all(dir);
    }

    fn raw_get(host: &str, path: &str, userpass: Option<&str>, range: Option<&str>) -> (u16, usize) {
        use std::io::{Read, Write};
        let mut s = std::net::TcpStream::connect(host).unwrap();
        s.set_read_timeout(Some(std::time::Duration::from_secs(10))).unwrap();
        let auth = userpass.map(|u| format!("Authorization: Basic {}\r\n", b64(u.as_bytes()))).unwrap_or_default();
        let rg = range.map(|r| format!("Range: {r}\r\n")).unwrap_or_default();
        write!(s, "GET {path} HTTP/1.1\r\nHost: {host}\r\n{auth}{rg}Connection: close\r\n\r\n").unwrap();
        let mut out = Vec::new();
        let _ = s.read_to_end(&mut out);
        let text = String::from_utf8_lossy(&out);
        let status = text.split_whitespace().nth(1).and_then(|c| c.parse().ok()).unwrap_or(0);
        let body = out.windows(4).position(|w| w == b"\r\n\r\n").map(|i| out.len() - i - 4).unwrap_or(0);
        (status, body)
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
