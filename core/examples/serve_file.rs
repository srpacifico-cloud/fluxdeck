//! Diagnóstico: serve um arquivo local pelo mesmo caminho do app (torrent completo + API com senha) e imprime a URL.
//!   cargo run -p torrent-core --example serve_file -- /caminho/video.mkv
use librqbit::{create_torrent, spawn_utils::BlockingSpawner, AddTorrent, AddTorrentOptions, AddTorrentResponse, CreateTorrentOptions};
use torrent_core::Engine;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let file = std::path::PathBuf::from(std::env::args().nth(1).expect("uso: serve_file <arquivo>"));
    let dir = std::env::temp_dir().join("fluxdeck-serve-file");
    let t = create_torrent(&file, CreateTorrentOptions::default(), &BlockingSpawner::new(1)).await?;
    let engine = Engine::start(dir, 0, 50).await?;
    let out = file.parent().unwrap().to_string_lossy().into_owned();
    let resp = engine.session.add_torrent(AddTorrent::from_bytes(t.as_bytes()?), Some(AddTorrentOptions { overwrite: true, output_folder: Some(out), ..Default::default() })).await?;
    let h = match resp {
        AddTorrentResponse::Added(_, h) | AddTorrentResponse::AlreadyManaged(_, h) => h,
        _ => anyhow::bail!("list_only"),
    };
    h.wait_until_initialized().await?;
    println!("URL {}", engine.stream_url(h.id(), 0));
    println!("HEADER {}", engine.auth_header());
    tokio::time::sleep(std::time::Duration::from_secs(120)).await;
    Ok(())
}
