use serde_json::{json, Value};
use tauri::State;

use crate::state::AppState;

const SYNC_FILE: &str = "fluxdeck-sync.json";

const SYNC_FILE_LEGACY: &str = "torrent-player-sync.json"; // nome antigo: ainda é lido se o novo não existir

pub fn sync_path(state: &State<'_, AppState>) -> Result<std::path::PathBuf, String> {
    let d = state.settings.lock().unwrap().sync_dir.trim().to_string();
    if d.is_empty() {
        return Err("Escolha uma pasta de sincronização nas configurações.".into());
    }
    Ok(std::path::PathBuf::from(d).join(SYNC_FILE))
}

pub fn mtime_ms(p: &std::path::Path) -> u64 {
    std::fs::metadata(p)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Lê o arquivo de sincronização da pasta escolhida (se existir).
#[tauri::command]
pub fn sync_read(state: State<'_, AppState>) -> Result<Value, String> {
    let mut p = sync_path(&state)?;
    if !p.exists() {
        let old = p.with_file_name(SYNC_FILE_LEGACY);
        if old.exists() {
            p = old;
        }
    }
    match std::fs::read_to_string(&p) {
        Ok(content) => Ok(json!({ "exists": true, "mtime": mtime_ms(&p), "content": content })),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(json!({ "exists": false, "mtime": 0, "content": null })),
        Err(e) => Err(format!("não consegui ler {}: {e}", p.display())),
    }
}

/// Grava de forma atômica (arquivo temporário + rename), para o Syncthing/Dropbox nunca ver meio arquivo.
#[tauri::command]
pub fn sync_write(content: String, state: State<'_, AppState>) -> Result<u64, String> {
    if content.len() > 50 * 1024 * 1024 {
        return Err("arquivo de sincronização grande demais".into());
    }
    serde_json::from_str::<Value>(&content).map_err(|e| format!("JSON inválido: {e}"))?;
    let p = sync_path(&state)?;
    let tmp = p.with_extension("json.tmp");
    std::fs::write(&tmp, content).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &p).map_err(|e| e.to_string())?;
    Ok(mtime_ms(&p))
}
