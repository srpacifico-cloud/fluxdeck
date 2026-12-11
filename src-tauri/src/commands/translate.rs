use serde_json::{json, Value};
use tauri::{AppHandle, State};

use crate::{state::AppState, translate};

/* ---- tradução de legendas ---- */
#[tauri::command]
pub async fn translate_subtitle(app: AppHandle, url: String, target: String, title: String, key: String, force: Option<bool>, state: State<'_, AppState>) -> Result<Value, String> {
    let cfg = state.settings.lock().unwrap().clone();
    let k = key.clone();
    let job = format!("tr:{key}");
    let cancel = state.jobs.start(&job);
    let r = translate::translate_url(&cfg, &translate::Endpoints::from_settings(&cfg), &url, &target, &title, force.unwrap_or(false), &cancel, move |done, total| {
        use tauri::Emitter;
        let _ = app.emit("translate-progress", json!({ "key": k, "done": done, "total": total }));
    })
    .await;
    state.jobs.finish(&job, &cancel);
    let r = r?;
    Ok(json!({ "path": r.path, "cached": r.cached, "lines": r.lines, "engine": cfg.translate_engine }))
}

/// Extrai uma legenda de texto de dentro do vídeo (ffmpeg) e devolve o caminho do .srt, para servir de origem da tradução.
/// Usa a mesma chave de cancelamento da tradução (`tr:<key>`).
#[tauri::command]
pub async fn extract_embedded_sub(url: String, sub_index: u32, headers: Option<Vec<String>>, key: String, state: State<'_, AppState>) -> Result<String, String> {
    let job = format!("tr:{key}");
    let cancel = state.jobs.start(&job);
    let r = translate::extract_embedded(&url, sub_index, &headers.unwrap_or_default(), &cancel).await;
    state.jobs.finish(&job, &cancel);
    r
}

#[tauri::command]
pub async fn ollama_status(state: State<'_, AppState>) -> Result<Value, String> {
    let ep = translate::Endpoints::from_settings(&state.settings.lock().unwrap());
    Ok(translate::ollama_status(&ep).await)
}

/// Baixa um modelo pelo Ollama, emitindo `ollama-pull` com o progresso.
#[tauri::command]
pub async fn ollama_pull(app: AppHandle, model: String, state: State<'_, AppState>) -> Result<(), String> {
    let ep = translate::Endpoints::from_settings(&state.settings.lock().unwrap());
    let m = model.clone();
    let job = format!("pull:{model}");
    let cancel = state.jobs.start(&job);
    let r = translate::ollama_pull(&ep, &model, &cancel, move |v| {
        use tauri::Emitter;
        let _ = app.emit("ollama-pull", json!({ "model": m, "status": v["status"], "completed": v["completed"], "total": v["total"] }));
    })
    .await;
    state.jobs.finish(&job, &cancel);
    r
}

#[tauri::command]
pub fn ollama_pull_cancel(model: Option<String>, state: State<'_, AppState>) {
    state.jobs.cancel(model.map(|m| format!("pull:{m}")).as_deref(), "pull:");
}

#[tauri::command]
pub fn hw_info() -> Value {
    translate::hw_info()
}

#[tauri::command]
pub fn translate_cancel(key: Option<String>, state: State<'_, AppState>) {
    state.jobs.cancel(key.map(|k| format!("tr:{k}")).as_deref(), "tr:");
}

/// Traduz duas frases de exemplo com o motor e a chave atuais (botão "Testar" das Configurações).
#[tauri::command]
pub async fn translate_test(target: String, state: State<'_, AppState>) -> Result<Vec<String>, String> {
    let cfg = state.settings.lock().unwrap().clone();
    translate::test(&cfg, &translate::Endpoints::from_settings(&cfg), &target).await
}

#[tauri::command]
pub async fn deepl_usage(state: State<'_, AppState>) -> Result<Value, String> {
    let key = state.settings.lock().unwrap().deepl_key.clone();
    translate::deepl_usage(&translate::Endpoints::default(), &key).await
}

#[tauri::command]
pub async fn ai_list_models(provider: String, state: State<'_, AppState>) -> Result<Vec<String>, String> {
    let (key, ep) = {
        let s = state.settings.lock().unwrap();
        let ep = translate::Endpoints::from_settings(&s);
        let key = match provider.as_str() {
            "claude" => s.ai_key_claude.clone(),
            "gemini" => s.ai_key_gemini.clone(),
            "gpt" => s.ai_key_gpt.clone(),
            "ollama" => String::new(),
            _ => s.ai_key_deepseek.clone(),
        };
        (key, ep)
    };
    translate::list_models(&ep, &provider, &key).await
}
