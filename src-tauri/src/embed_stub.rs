//! Sem player embutido fora do Linux: `player_ready` devolve false e a interface cai para o mpv externo
//! (`player::run`). Mantém a mesma API de `embed.rs` para os comandos compilarem em qualquer sistema.
#![allow(dead_code)]
use serde_json::Value;
use tauri::AppHandle;

const MSG: &str = "player embutido indisponível neste sistema";

pub fn paused() -> bool {
    false
}

pub fn set_meta(_title: &str, _cover: Option<String>) {}

pub fn ready() -> bool {
    false
}

pub fn install(_app: &AppHandle, _hwdec: &str) -> Result<(), String> {
    Err(MSG.into())
}

pub fn load(_url: &str, _title: &str, _start: f64, _key: &str, _subs: &[String], _headers: &[String]) -> Result<(), String> {
    Err(MSG.into())
}

pub fn stop() -> Result<(), String> {
    Err(MSG.into())
}

pub fn command(_args: &[String]) -> Result<(), String> {
    Err(MSG.into())
}

pub fn set(_name: &str, _value: &Value) -> Result<(), String> {
    Err(MSG.into())
}

pub fn tracks() -> Result<Value, String> {
    Err(MSG.into())
}
