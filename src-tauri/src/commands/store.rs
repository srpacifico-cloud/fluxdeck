//! Cópia em arquivo dos dados que a interface guarda no localStorage (biblioteca, addons, progresso…).
//! Se o WebView for limpo (cache do sistema, reinstalação), a interface restaura a partir daqui.
use serde_json::Value;

use crate::settings::{write_private, Settings};

const MAX_BYTES: usize = 100 * 1024 * 1024;

fn path() -> std::path::PathBuf {
    Settings::path().with_file_name("store.json")
}

/// Devolve o objeto {chave: texto} salvo da última vez, ou null se ainda não existe.
#[tauri::command]
pub fn store_load() -> Value {
    std::fs::read_to_string(path()).ok().and_then(|s| serde_json::from_str::<Value>(&s).ok()).filter(|v| v.is_object()).unwrap_or(Value::Null)
}

#[tauri::command]
pub fn store_save(data: Value) -> Result<(), String> {
    if !data.is_object() {
        return Err("dados inválidos".into());
    }
    let text = serde_json::to_string(&data).map_err(|e| e.to_string())?;
    if text.len() > MAX_BYTES {
        return Err("dados grandes demais".into());
    }
    let p = path();
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    write_private(&p, text.as_bytes()).map_err(|e| e.to_string())
}
