use serde_json::Value;
use tauri::{AppHandle, State};

use crate::{embed, player, state::AppState};

#[tauri::command]
pub fn media_meta(title: String, cover: Option<String>) {
    embed::set_meta(&title, cover);
}

#[tauri::command]
pub fn player_ready() -> bool {
    embed::ready()
}

#[tauri::command]
pub fn player_load(url: String, title: String, start: Option<f64>, key: Option<String>, subtitles: Option<Vec<String>>, headers: Option<Vec<String>>) -> Result<(), String> {
    embed::load(&url, &title, start.unwrap_or(0.0), &key.unwrap_or_default(), &subtitles.unwrap_or_default(), &headers.unwrap_or_default())
}

#[tauri::command]
pub fn player_stop() -> Result<(), String> {
    embed::stop()
}

#[tauri::command]
pub fn player_cmd(args: Vec<String>) -> Result<(), String> {
    embed::command(&args)
}

#[tauri::command]
pub fn player_set(name: String, value: Value) -> Result<(), String> {
    embed::set(&name, &value)
}

#[tauri::command]
pub fn player_tracks() -> Result<Value, String> {
    embed::tracks()
}

/// Alterna a tela cheia pelo estado real da janela (o JS não precisa adivinhar) e devolve o novo estado.
#[tauri::command]
pub fn toggle_fullscreen(window: tauri::WebviewWindow) -> Result<bool, String> {
    let on = !window.is_fullscreen().map_err(|e| e.to_string())?;
    window.set_fullscreen(on).map_err(|e| e.to_string())?;
    Ok(on)
}

#[tauri::command]
pub fn set_fullscreen(window: tauri::WebviewWindow, on: bool) -> Result<(), String> {
    window.set_fullscreen(on).map_err(|e| e.to_string())
}

/// Toca no mpv e emite `player-progress` / `player-closed`.
#[tauri::command]
#[allow(clippy::too_many_arguments)] // os argumentos vêm direto do invoke() da interface
pub fn play(
    app: AppHandle,
    url: String,
    title: String,
    start: Option<f64>,
    subtitles: Option<Vec<String>>,
    key: Option<String>,
    headers: Option<Vec<String>>,
    state: State<'_, AppState>,
) {
    let settings = state.settings.lock().unwrap().clone();
    let req = player::PlayRequest {
        url,
        title,
        start: start.unwrap_or(0.0),
        subtitles: subtitles.unwrap_or_default(),
        key: key.unwrap_or_default(),
        headers: headers.unwrap_or_default(),
    };
    tauri::async_runtime::spawn(async move {
        if let Err(e) = player::run(app.clone(), settings, req).await {
            use tauri::Emitter;
            let _ = app.emit("player-error", e.to_string());
        }
    });
}
