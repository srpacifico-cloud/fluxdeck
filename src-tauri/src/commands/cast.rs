use serde_json::Value;
use tauri::State;

use crate::{cast, state::AppState};

#[tauri::command]
pub async fn cast_discover() -> Vec<cast::Device> {
    cast::discover(std::time::Duration::from_secs(3)).await
}

#[tauri::command]
pub async fn cast_start(
    device: cast::Device,
    torrent_id: usize,
    file_idx: usize,
    name: String,
    title: String,
    transcode: Option<bool>,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let token = cast::ensure_proxy(state.engine.http_addr.port(), &state.engine.token).await.map_err(|e| format!("proxy da rede local: {e}"))?;
    let ip = cast::local_ip_for(&device.host, device.port).ok_or("não consegui descobrir o IP local")?;
    let lower = name.to_lowercase();
    let is_mp4 = lower.ends_with(".mp4") || lower.ends_with(".m4v");
    let tr = transcode.unwrap_or(!is_mp4);
    let url = format!("http://{ip}:{}/{}/{torrent_id}/{file_idx}?t={token}", cast::PROXY_PORT, if tr { "castx" } else { "cast" });
    let mime = if tr || is_mp4 { "video/mp4" } else if lower.ends_with(".webm") { "video/webm" } else { "video/x-matroska" };
    cast::start(&state.cast, device, url, title, mime.into()).await.map_err(|e| format!("{e:#}"))
}

#[tauri::command]
pub async fn cast_control(action: String, value: Option<f64>, state: State<'_, AppState>) -> Result<Value, String> {
    cast::control(&state.cast, &action, value).await.map_err(|e| format!("{e:#}"))
}

#[tauri::command]
pub async fn cast_stop(state: State<'_, AppState>) -> Result<(), String> {
    cast::stop(&state.cast).await;
    Ok(())
}
