use serde_json::Value;
use tauri::State;

use crate::{state::AppState, trakt};

pub fn trakt_keys(state: &State<'_, AppState>) -> (String, String) {
    let s = state.settings.lock().unwrap();
    (s.trakt_client_id.trim().to_string(), s.trakt_client_secret.trim().to_string())
}

#[tauri::command]
pub fn trakt_status() -> bool {
    trakt::connected()
}

#[tauri::command]
pub async fn trakt_device_start(state: State<'_, AppState>) -> Result<Value, String> {
    trakt::device_start(&state.trakt_verifier, &trakt_keys(&state).0).await
}

#[tauri::command]
pub async fn trakt_device_poll(device_code: String, state: State<'_, AppState>) -> Result<Value, String> {
    let (id, secret) = trakt_keys(&state);
    trakt::device_poll(&state.trakt_verifier, &id, &secret, &device_code).await
}

#[tauri::command]
pub fn trakt_logout() {
    trakt::logout()
}

#[tauri::command]
pub async fn trakt_request(method: String, path: String, body: Option<Value>, state: State<'_, AppState>) -> Result<Value, String> {
    let (id, secret) = trakt_keys(&state);
    trakt::request(&id, &secret, &method, &path, body).await
}
