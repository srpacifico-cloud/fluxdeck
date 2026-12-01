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
        let listener = TcpListener::bind_tcp(
            http_addr,
            BindOpts { request_dualstack: false, ..Default::default() },
        )?;
        let http_addr = listener.bind_addr();
        let http = HttpApi::new(api, Some(HttpApiOptions { allow_create: false, ..Default::default() }));
        tokio::spawn(async move {
            if let Err(e) = http.make_http_api_and_run(listener, None).await {
                eprintln!("http api error: {e:#}");
            }
        });
        Ok(Self { session, http_addr })
    }

    /// URL de streaming de um arquivo de um torrent já adicionado.
    pub fn stream_url(&self, torrent_id: usize, file_idx: usize) -> String {
        format!("http://{}/torrents/{}/stream/{}", self.http_addr, torrent_id, file_idx)
    }
}
