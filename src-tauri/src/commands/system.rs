use serde_json::{json, Value};
use tauri::State;

use crate::{cast, local, state::AppState};

/// Máximo que `fetch_text` aceita de uma resposta (manifests e catálogos de addons são pequenos).
const FETCH_MAX_BYTES: usize = 20 * 1024 * 1024;

/// GET que ignora CORS (usado para falar com os addons). Só http/https, sem a API interna do próprio app.
#[tauri::command]
pub async fn fetch_text(url: String, state: State<'_, AppState>) -> Result<String, String> {
    let parsed = reqwest::Url::parse(&url).map_err(|_| "endereço inválido".to_string())?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err("endereço não permitido".into());
    }
    // a API do librqbit (loopback) e o proxy de cast são internos; um addon malicioso não deve conseguir apontar para eles
    let internal = [state.engine.http_addr.port(), cast::PROXY_PORT];
    if matches!(parsed.host_str(), Some("localhost" | "127.0.0.1" | "[::1]" | "::1")) && parsed.port_or_known_default().map(|p| internal.contains(&p)).unwrap_or(false) {
        return Err("endereço não permitido".into());
    }
    let blocked = internal;
    let no_internal_redirect = reqwest::redirect::Policy::custom(move |a| {
        let u = a.url();
        let loopback = matches!(u.host_str(), Some("localhost" | "127.0.0.1" | "[::1]" | "::1"));
        if a.previous().len() >= 5 || !matches!(u.scheme(), "http" | "https") || (loopback && u.port_or_known_default().map(|p| blocked.contains(&p)).unwrap_or(false)) {
            a.stop()
        } else {
            a.follow()
        }
    });
    let client = reqwest::Client::builder()
        .user_agent(concat!("FluxDeck/", env!("CARGO_PKG_VERSION")))
        .timeout(std::time::Duration::from_secs(15))
        .redirect(no_internal_redirect)
        .build()
        .map_err(|e| e.to_string())?;
    let r = client.get(parsed).send().await.map_err(|e| e.to_string())?;
    if !r.status().is_success() {
        return Err(format!("HTTP {}", r.status()));
    }
    if r.content_length().map(|n| n as usize > FETCH_MAX_BYTES).unwrap_or(false) {
        return Err("resposta grande demais".into());
    }
    let bytes = r.bytes().await.map_err(|e| e.to_string())?;
    if bytes.len() > FETCH_MAX_BYTES {
        return Err("resposta grande demais".into());
    }
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// Abre no navegador só endereços https de sites conhecidos (páginas para criar chaves de API, Trakt).
#[tauri::command]
pub fn open_external(url: String) -> Result<(), String> {
    const OK: &[&str] = &["trakt.tv", "console.anthropic.com", "aistudio.google.com", "platform.openai.com", "platform.deepseek.com", "www.deepl.com", "ollama.com"];
    let host = url.strip_prefix("https://").and_then(|r| r.split('/').next()).unwrap_or("");
    if !OK.contains(&host) {
        return Err("endereço não permitido".into());
    }
    open_url(&url)
}

#[cfg(windows)]
fn open_url(url: &str) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    // rundll32 abre no navegador padrão sem passar a URL por um shell (cmd/start interpretariam & e %)
    std::process::Command::new("rundll32").args(["url.dll,FileProtocolHandler", url]).creation_flags(0x0800_0000).spawn().map(|_| ()).map_err(|e| e.to_string())
}

#[cfg(not(windows))]
fn open_url(url: &str) -> Result<(), String> {
    std::process::Command::new("xdg-open").arg(url).spawn().map(|_| ()).map_err(|e| e.to_string())
}

/// Notificação do sistema (libnotify no Linux, toast no Windows). Os textos nunca passam por shell.
#[tauri::command]
pub fn notify(app: tauri::AppHandle, title: String, body: String) {
    let cut = |s: String, n: usize| s.chars().take(n).collect::<String>();
    let (title, body) = (cut(title, 120), cut(body, 300));
    #[cfg(windows)]
    {
        use tauri_plugin_notification::NotificationExt;
        let _ = app.notification().builder().title(title).body(body).show();
    }
    #[cfg(not(windows))]
    {
        let _ = app;
        let _ = std::process::Command::new("notify-send").args(["-a", "FluxDeck", "-i", "video-x-generic", "--"]).arg(title).arg(body).spawn();
    }
}

/// Abre um arquivo local (vídeo ou .zip/.7z/.rar) e devolve o caminho do vídeo para tocar.
#[tauri::command]
pub async fn open_local(path: String, state: State<'_, AppState>) -> Result<Value, String> {
    let work = state.settings.lock().unwrap().download_path();
    let r = tokio::task::spawn_blocking(move || local::resolve(std::path::Path::new(&path), &work)).await.map_err(|e| e.to_string())??;
    Ok(json!({ "path": r.path, "title": r.title, "fromArchive": r.from_archive }))
}

#[tauri::command]
pub fn path_kind(path: String) -> &'static str {
    let p = std::path::Path::new(&path);
    if local::is_sub(p) { "sub" } else if local::is_video(p) || local::is_archive(p) { "media" } else { "other" }
}

#[tauri::command]
pub fn handlers_registered() -> bool {
    local::handlers_registered()
}

#[tauri::command]
pub fn register_handlers() -> Result<(), String> {
    local::register_handlers()
}

#[tauri::command]
pub fn unregister_handlers() -> Result<(), String> {
    local::unregister_handlers()
}
