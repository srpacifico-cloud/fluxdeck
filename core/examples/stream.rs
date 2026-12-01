use librqbit::{AddTorrent, AddTorrentOptions, AddTorrentResponse};
use torrent_core::Engine;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let magnet = std::env::args().nth(1).expect("uso: stream <magnet>");
    let dir = std::env::temp_dir().join("torrent-player-dl");
    let engine = Engine::start(dir, 3030, 500).await?;
    let resp = engine
        .session
        .add_torrent(AddTorrent::from_url(magnet), Some(AddTorrentOptions { overwrite: true, ..Default::default() }))
        .await?;
    let handle = match resp {
        AddTorrentResponse::Added(_, h) | AddTorrentResponse::AlreadyManaged(_, h) => h,
        _ => anyhow::bail!("list_only"),
    };
    println!("stream: {}", engine.stream_url(handle.id(), 0));
    loop {
        let s = handle.stats();
        println!("{}", s);
        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
    }
}
