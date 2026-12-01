use serde::Serialize;
use serde_json::{json, Value};
use tauri::State;
use torrent_core::librqbit::{api::TorrentIdOrHash, AddTorrent, AddTorrentOptions, AddTorrentResponse};

use crate::state::AppState;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Playable {
    pub url: String,
    pub name: String,
    pub torrent_id: usize,
    pub file_idx: usize,
    pub size: u64,
    /// Cabeçalhos que o player precisa mandar ao abrir `url` (a senha da API local).
    pub headers: Vec<String>,
}

/// Adiciona o magnet, espera metadados e escolhe o arquivo (índice do addon, episódio ou maior vídeo).
#[tauri::command]
pub async fn prepare_stream(
    magnet: String,
    file_idx: Option<usize>,
    season: Option<u32>,
    episode: Option<u32>,
    state: State<'_, AppState>,
) -> Result<Playable, String> {
    let engine = state.engine.clone();
    let out_dir = state.settings.lock().unwrap().download_path();
    let _ = std::fs::create_dir_all(&out_dir);
    let resp = engine
        .session
        .add_torrent(
            AddTorrent::from_url(magnet),
            Some(AddTorrentOptions { overwrite: true, output_folder: Some(out_dir.to_string_lossy().into_owned()), ..Default::default() }),
        )
        .await
        .map_err(|e| format!("{e:#}"))?;
    let handle = match resp {
        AddTorrentResponse::Added(_, h) | AddTorrentResponse::AlreadyManaged(_, h) => h,
        _ => return Err("torrent em modo list_only".into()),
    };
    handle.wait_until_initialized().await.map_err(|e| format!("{e:#}"))?;

    let (idx, name, size) = handle
        .with_metadata(|m| {
            let files: Vec<(usize, String, u64)> = m
                .file_infos
                .iter()
                .enumerate()
                .map(|(i, f)| (i, f.relative_filename.to_string_lossy().into_owned(), f.len))
                .collect();
            if let Some(i) = file_idx.filter(|i| *i < files.len()) {
                return Some(files[i].clone());
            }
            let videos: Vec<_> = files.iter().filter(|f| crate::local::is_video(std::path::Path::new(&f.1))).cloned().collect();
            if let (Some(s), Some(e)) = (season, episode) {
                let a = format!("s{s:02}e{e:02}");
                let b = format!("{s}x{e:02}");
                if let Some(f) = videos.iter().find(|f| {
                    let n = f.1.to_lowercase();
                    n.contains(&a) || n.contains(&b)
                }) {
                    return Some(f.clone());
                }
            }
            videos.into_iter().max_by_key(|f| f.2)
        })
        .map_err(|e| format!("{e:#}"))?
        .ok_or("nenhum arquivo de vídeo no torrent")?;

    Ok(Playable { url: engine.stream_url(handle.id(), idx), name, torrent_id: handle.id(), file_idx: idx, size, headers: vec![engine.auth_header()] })
}

#[tauri::command]
pub fn torrent_stats(id: usize, state: State<'_, AppState>) -> Result<Value, String> {
    let h = state.engine.session.get(TorrentIdOrHash::Id(id)).ok_or("torrent não encontrado")?;
    let s = serde_json::to_value(h.stats()).map_err(|e| e.to_string())?;
    let mbps = |k: &str| s["live"][k]["mbps"].as_f64().unwrap_or(0.0);
    Ok(json!({
        "state": s["state"],
        "progressBytes": s["progress_bytes"],
        "totalBytes": s["total_bytes"],
        "downMiBs": mbps("download_speed"),
        "upMiBs": mbps("upload_speed"),
        "peers": s["live"]["snapshot"]["peer_stats"]["live"],
        "finished": s["finished"],
    }))
}

#[tauri::command]
pub async fn stop_torrent(id: usize, delete_files: bool, state: State<'_, AppState>) -> Result<(), String> {
    state.engine.session.delete(TorrentIdOrHash::Id(id), delete_files).await.map_err(|e| format!("{e:#}"))
}

#[tauri::command]
pub fn list_torrents(state: State<'_, AppState>) -> Value {
    state.engine.session.with_torrents(|it| {
        Value::Array(
            it.map(|(id, h)| {
                let s = serde_json::to_value(h.stats()).unwrap_or(Value::Null);
                json!({"id": id, "name": h.name(), "progressBytes": s["progress_bytes"], "totalBytes": s["total_bytes"],
                       "downMiBs": s["live"]["download_speed"]["mbps"], "finished": s["finished"],
                       "peers": s["live"]["snapshot"]["peer_stats"]["live"], "state": s["state"]})
            })
            .collect(),
        )
    })
}

#[tauri::command]
pub fn cache_size(state: State<'_, AppState>) -> u64 {
    fn dir_size(p: &std::path::Path) -> u64 {
        std::fs::read_dir(p)
            .map(|rd| {
                rd.flatten()
                    .map(|e| match e.metadata() {
                        Ok(m) if m.is_dir() => dir_size(&e.path()),
                        Ok(m) => m.len(),
                        _ => 0,
                    })
                    .sum()
            })
            .unwrap_or(0)
    }
    dir_size(&state.settings.lock().unwrap().download_path())
}

#[tauri::command]
pub async fn clear_cache(state: State<'_, AppState>) -> Result<(), String> {
    let ids: Vec<usize> = state.engine.session.with_torrents(|it| it.map(|(id, _)| id).collect());
    for id in ids {
        let _ = state.engine.session.delete(TorrentIdOrHash::Id(id), true).await;
    }
    Ok(())
}
