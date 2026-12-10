//! MPRIS é do Linux (D-Bus). Fora dele, estas funções não fazem nada.
#![allow(dead_code)]
use tauri::AppHandle;

pub fn init(_app: AppHandle) {}
pub fn metadata(_title: &str, _cover: Option<&str>, _duration: f64) {}
pub fn state(_state: &str, _position: f64) {}
