use tauri::State;

use crate::{settings::Settings, state::AppState};

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> Settings {
    state.settings.lock().unwrap().clone()
}

#[tauri::command]
pub fn set_settings(settings: Settings, state: State<'_, AppState>) -> Result<(), String> {
    let dir = settings.download_path();
    std::fs::create_dir_all(&dir).map_err(|e| format!("não consegui criar a pasta {}: {e}", dir.display()))?;
    let probe = dir.join(".tp-write-test");
    std::fs::write(&probe, b"ok").map_err(|e| format!("sem permissão de escrita em {}: {e}", dir.display()))?;
    let _ = std::fs::remove_file(probe);
    if !settings.sync_dir.trim().is_empty() {
        let d = std::path::PathBuf::from(settings.sync_dir.trim());
        std::fs::create_dir_all(&d).map_err(|e| format!("não consegui criar a pasta de sincronização {}: {e}", d.display()))?;
        let probe = d.join(".tp-write-test");
        std::fs::write(&probe, b"ok").map_err(|e| format!("sem permissão de escrita em {}: {e}", d.display()))?;
        let _ = std::fs::remove_file(probe);
    }
    settings.save().map_err(|e| e.to_string())?;
    *state.settings.lock().unwrap() = settings;
    Ok(())
}

#[tauri::command]
pub fn take_launch_magnet(state: State<'_, AppState>) -> Option<String> {
    state.launch_magnet.lock().unwrap().take()
}
