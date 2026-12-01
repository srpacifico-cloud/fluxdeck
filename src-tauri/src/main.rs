mod cast;
mod embed;
mod local;
mod mpris;
mod player;
mod settings;
mod translate;
mod trakt;

use std::sync::{Arc, Mutex};

use serde::Serialize;
use serde_json::{json, Value};
use settings::Settings;
use tauri::{
    menu::{Menu, MenuItem},
    tray::TrayIconBuilder,
    AppHandle, Manager, State,
};
use torrent_core::{
    librqbit::{api::TorrentIdOrHash, AddTorrent, AddTorrentOptions, AddTorrentResponse},
    Engine,
};

struct AppState {
    engine: Arc<Engine>,
    settings: Mutex<Settings>,
    launch_magnet: Mutex<Option<String>>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Playable {
    url: String,
    name: String,
    torrent_id: usize,
    file_idx: usize,
    size: u64,
}

const VIDEO_EXT: &[&str] = &["mkv", "mp4", "avi", "webm", "mov", "m4v", "ts", "wmv", "flv"];

fn is_video(name: &str) -> bool {
    name.rsplit('.').next().map(|e| VIDEO_EXT.contains(&e.to_lowercase().as_str())).unwrap_or(false)
}

/// Máximo que `fetch_text` aceita de uma resposta (manifests e catálogos de addons são pequenos).
const FETCH_MAX_BYTES: usize = 20 * 1024 * 1024;

/// GET que ignora CORS (usado para falar com os addons). Só http/https, sem a API interna do próprio app.
#[tauri::command]
async fn fetch_text(url: String, state: State<'_, AppState>) -> Result<String, String> {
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

/// Adiciona o magnet, espera metadados e escolhe o arquivo (índice do addon, episódio ou maior vídeo).
#[tauri::command]
async fn prepare_stream(
    magnet: String,
    file_idx: Option<usize>,
    season: Option<u32>,
    episode: Option<u32>,
    state: State<'_, AppState>,
) -> Result<Playable, String> {
    let engine = state.engine.clone();
    let out_dir = state.settings.lock().unwrap().download_path();
    let _ = std::fs::create_dir_all(&out_dir);
    let resp = engine
        .session
        .add_torrent(
            AddTorrent::from_url(magnet),
            Some(AddTorrentOptions { overwrite: true, output_folder: Some(out_dir.to_string_lossy().into_owned()), ..Default::default() }),
        )
        .await
        .map_err(|e| format!("{e:#}"))?;
    let handle = match resp {
        AddTorrentResponse::Added(_, h) | AddTorrentResponse::AlreadyManaged(_, h) => h,
        _ => return Err("torrent em modo list_only".into()),
    };
    handle.wait_until_initialized().await.map_err(|e| format!("{e:#}"))?;

    let (idx, name, size) = handle
        .with_metadata(|m| {
            let files: Vec<(usize, String, u64)> = m
                .file_infos
                .iter()
                .enumerate()
                .map(|(i, f)| (i, f.relative_filename.to_string_lossy().into_owned(), f.len))
                .collect();
            if let Some(i) = file_idx.filter(|i| *i < files.len()) {
                return Some(files[i].clone());
            }
            let videos: Vec<_> = files.iter().filter(|f| is_video(&f.1)).cloned().collect();
            if let (Some(s), Some(e)) = (season, episode) {
                let a = format!("s{s:02}e{e:02}");
                let b = format!("{s}x{e:02}");
                if let Some(f) = videos.iter().find(|f| {
                    let n = f.1.to_lowercase();
                    n.contains(&a) || n.contains(&b)
                }) {
                    return Some(f.clone());
                }
            }
            videos.into_iter().max_by_key(|f| f.2)
        })
        .map_err(|e| format!("{e:#}"))?
        .ok_or("nenhum arquivo de vídeo no torrent")?;

    Ok(Playable { url: engine.stream_url(handle.id(), idx), name, torrent_id: handle.id(), file_idx: idx, size })
}

/// Toca no mpv e emite `player-progress` / `player-closed`.
#[tauri::command]
fn play(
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

#[tauri::command]
fn torrent_stats(id: usize, state: State<'_, AppState>) -> Result<Value, String> {
    let h = state.engine.session.get(TorrentIdOrHash::Id(id)).ok_or("torrent não encontrado")?;
    let s = serde_json::to_value(h.stats()).map_err(|e| e.to_string())?;
    let mbps = |k: &str| s["live"][k]["mbps"].as_f64().unwrap_or(0.0);
    Ok(json!({
        "state": s["state"],
        "progressBytes": s["progress_bytes"],
        "totalBytes": s["total_bytes"],
        "downMiBs": mbps("download_speed"),
        "upMiBs": mbps("upload_speed"),
        "peers": s["live"]["snapshot"]["peer_stats"]["live"],
        "finished": s["finished"],
    }))
}

#[tauri::command]
async fn stop_torrent(id: usize, delete_files: bool, state: State<'_, AppState>) -> Result<(), String> {
    state.engine.session.delete(TorrentIdOrHash::Id(id), delete_files).await.map_err(|e| format!("{e:#}"))
}

#[tauri::command]
fn list_torrents(state: State<'_, AppState>) -> Value {
    state.engine.session.with_torrents(|it| {
        Value::Array(
            it.map(|(id, h)| {
                let s = serde_json::to_value(h.stats()).unwrap_or(Value::Null);
                json!({"id": id, "name": h.name(), "progressBytes": s["progress_bytes"], "totalBytes": s["total_bytes"],
                       "downMiBs": s["live"]["download_speed"]["mbps"], "finished": s["finished"],
                       "peers": s["live"]["snapshot"]["peer_stats"]["live"], "state": s["state"]})
            })
            .collect(),
        )
    })
}

#[tauri::command]
fn get_settings(state: State<'_, AppState>) -> Settings {
    state.settings.lock().unwrap().clone()
}

#[tauri::command]
fn set_settings(settings: Settings, state: State<'_, AppState>) -> Result<(), String> {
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
fn cache_size(state: State<'_, AppState>) -> u64 {
    fn dir_size(p: &std::path::Path) -> u64 {
        std::fs::read_dir(p)
            .map(|rd| {
                rd.flatten()
                    .map(|e| match e.metadata() {
                        Ok(m) if m.is_dir() => dir_size(&e.path()),
                        Ok(m) => m.len(),
                        _ => 0,
                    })
                    .sum()
            })
            .unwrap_or(0)
    }
    dir_size(&state.settings.lock().unwrap().download_path())
}

#[tauri::command]
async fn clear_cache(state: State<'_, AppState>) -> Result<(), String> {
    let ids: Vec<usize> = state.engine.session.with_torrents(|it| it.map(|(id, _)| id).collect());
    for id in ids {
        let _ = state.engine.session.delete(TorrentIdOrHash::Id(id), true).await;
    }
    Ok(())
}

#[tauri::command]
fn take_launch_magnet(state: State<'_, AppState>) -> Option<String> {
    state.launch_magnet.lock().unwrap().take()
}

fn trakt_keys(state: &State<'_, AppState>) -> (String, String) {
    let s = state.settings.lock().unwrap();
    (s.trakt_client_id.trim().to_string(), s.trakt_client_secret.trim().to_string())
}

const SYNC_FILE: &str = "fluxdeck-sync.json";
const SYNC_FILE_LEGACY: &str = "torrent-player-sync.json"; // nome antigo: ainda é lido se o novo não existir

fn sync_path(state: &State<'_, AppState>) -> Result<std::path::PathBuf, String> {
    let d = state.settings.lock().unwrap().sync_dir.trim().to_string();
    if d.is_empty() {
        return Err("Escolha uma pasta de sincronização nas configurações.".into());
    }
    Ok(std::path::PathBuf::from(d).join(SYNC_FILE))
}

fn mtime_ms(p: &std::path::Path) -> u64 {
    std::fs::metadata(p)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Lê o arquivo de sincronização da pasta escolhida (se existir).
#[tauri::command]
fn sync_read(state: State<'_, AppState>) -> Result<Value, String> {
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
fn sync_write(content: String, state: State<'_, AppState>) -> Result<u64, String> {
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

/* ---- tradução de legendas ---- */
#[tauri::command]
async fn translate_subtitle(app: AppHandle, url: String, target: String, title: String, key: String, force: Option<bool>, state: State<'_, AppState>) -> Result<Value, String> {
    let cfg = state.settings.lock().unwrap().clone();
    let k = key.clone();
    let r = translate::translate_url(&cfg, &translate::Endpoints::from_settings(&cfg), &url, &target, &title, force.unwrap_or(false), move |done, total| {
        use tauri::Emitter;
        let _ = app.emit("translate-progress", json!({ "key": k, "done": done, "total": total }));
    })
    .await?;
    Ok(json!({ "path": r.path, "cached": r.cached, "lines": r.lines, "engine": cfg.translate_engine }))
}

#[tauri::command]
async fn ollama_status(state: State<'_, AppState>) -> Result<Value, String> {
    let ep = translate::Endpoints::from_settings(&state.settings.lock().unwrap());
    Ok(translate::ollama_status(&ep).await)
}

/// Baixa um modelo pelo Ollama, emitindo `ollama-pull` com o progresso.
#[tauri::command]
async fn ollama_pull(app: AppHandle, model: String, state: State<'_, AppState>) -> Result<(), String> {
    let ep = translate::Endpoints::from_settings(&state.settings.lock().unwrap());
    let m = model.clone();
    translate::ollama_pull(&ep, &model, move |v| {
        use tauri::Emitter;
        let _ = app.emit("ollama-pull", json!({ "model": m, "status": v["status"], "completed": v["completed"], "total": v["total"] }));
    })
    .await
}

#[tauri::command]
fn ollama_pull_cancel() {
    translate::PULL_CANCEL.store(true, std::sync::atomic::Ordering::SeqCst);
}

#[tauri::command]
fn hw_info() -> Value {
    translate::hw_info()
}

#[tauri::command]
fn translate_cancel() {
    translate::CANCEL.store(true, std::sync::atomic::Ordering::SeqCst);
}

/// Traduz duas frases de exemplo com o motor e a chave atuais (botão "Testar" das Configurações).
#[tauri::command]
async fn translate_test(target: String, state: State<'_, AppState>) -> Result<Vec<String>, String> {
    let cfg = state.settings.lock().unwrap().clone();
    translate::test(&cfg, &translate::Endpoints::from_settings(&cfg), &target).await
}

#[tauri::command]
async fn deepl_usage(state: State<'_, AppState>) -> Result<Value, String> {
    let key = state.settings.lock().unwrap().deepl_key.clone();
    translate::deepl_usage(&translate::Endpoints::default(), &key).await
}

#[tauri::command]
async fn ai_list_models(provider: String, state: State<'_, AppState>) -> Result<Vec<String>, String> {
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

/// Abre no navegador só endereços https de sites conhecidos (páginas para criar chaves de API, Trakt).
#[tauri::command]
fn open_external(url: String) -> Result<(), String> {
    const OK: &[&str] = &["trakt.tv", "console.anthropic.com", "aistudio.google.com", "platform.openai.com", "platform.deepseek.com", "www.deepl.com", "ollama.com"];
    let host = url.strip_prefix("https://").and_then(|r| r.split('/').next()).unwrap_or("");
    if !OK.contains(&host) {
        return Err("endereço não permitido".into());
    }
    std::process::Command::new("xdg-open").arg(&url).spawn().map(|_| ()).map_err(|e| e.to_string())
}

#[tauri::command]
fn trakt_status() -> bool {
    trakt::connected()
}

#[tauri::command]
async fn trakt_device_start(state: State<'_, AppState>) -> Result<Value, String> {
    trakt::device_start(&trakt_keys(&state).0).await
}

#[tauri::command]
async fn trakt_device_poll(device_code: String, state: State<'_, AppState>) -> Result<Value, String> {
    let (id, secret) = trakt_keys(&state);
    trakt::device_poll(&id, &secret, &device_code).await
}

#[tauri::command]
fn trakt_logout() {
    trakt::logout()
}

#[tauri::command]
async fn trakt_request(method: String, path: String, body: Option<Value>, state: State<'_, AppState>) -> Result<Value, String> {
    let (id, secret) = trakt_keys(&state);
    trakt::request(&id, &secret, &method, &path, body).await
}

/// Abre no navegador só endereços do Trakt (para a ativação do código).
#[tauri::command]
fn open_trakt_url(url: String) -> Result<(), String> {
    if !url.starts_with("https://trakt.tv/") {
        return Err("endereço não permitido".into());
    }
    std::process::Command::new("xdg-open").arg(&url).spawn().map(|_| ()).map_err(|e| e.to_string())
}

/* ---- player embutido (libmpv dentro da janela) ---- */
/// Textos da bandeja no idioma escolhido ("auto" segue o idioma do sistema).
fn tray_labels(pref: &str) -> (&'static str, &'static str) {
    let sys = std::env::var("LC_ALL").or_else(|_| std::env::var("LC_MESSAGES")).or_else(|_| std::env::var("LANG")).unwrap_or_default();
    let code = if pref.is_empty() || pref == "auto" { sys.chars().take(2).collect::<String>().to_lowercase() } else { pref.to_string() };
    match code.as_str() {
        "pt" => ("Mostrar", "Sair"),
        "es" => ("Mostrar", "Salir"),
        "fr" => ("Afficher", "Quitter"),
        "de" => ("Anzeigen", "Beenden"),
        "it" => ("Mostra", "Esci"),
        _ => ("Show", "Quit"),
    }
}

/// Notificação do sistema (libnotify). Os textos vão como argumentos separados, nunca por shell.
#[tauri::command]
fn notify(title: String, body: String) {
    let cut = |s: String, n: usize| s.chars().take(n).collect::<String>();
    let _ = std::process::Command::new("notify-send").args(["-a", "FluxDeck", "-i", "video-x-generic", "--"]).arg(cut(title, 120)).arg(cut(body, 300)).spawn();
}

#[tauri::command]
fn media_meta(title: String, cover: Option<String>) {
    embed::set_meta(&title, cover);
}

/// Abre um arquivo local (vídeo ou .zip/.7z/.rar) e devolve o caminho do vídeo para tocar.
#[tauri::command]
async fn open_local(path: String, state: State<'_, AppState>) -> Result<Value, String> {
    let work = state.settings.lock().unwrap().download_path();
    let r = tokio::task::spawn_blocking(move || local::resolve(std::path::Path::new(&path), &work)).await.map_err(|e| e.to_string())??;
    Ok(json!({ "path": r.path, "title": r.title, "fromArchive": r.from_archive }))
}

#[tauri::command]
fn path_kind(path: String) -> &'static str {
    let p = std::path::Path::new(&path);
    if local::is_sub(p) { "sub" } else if local::is_video(p) || local::is_archive(p) { "media" } else { "other" }
}

#[tauri::command]
fn handlers_registered() -> bool {
    local::handlers_registered()
}

#[tauri::command]
fn register_handlers() -> Result<(), String> {
    local::register_handlers()
}

#[tauri::command]
fn unregister_handlers() -> Result<(), String> {
    local::unregister_handlers()
}

#[tauri::command]
fn player_ready() -> bool {
    embed::ready()
}

#[tauri::command]
fn player_load(url: String, title: String, start: Option<f64>, key: Option<String>, subtitles: Option<Vec<String>>, headers: Option<Vec<String>>) -> Result<(), String> {
    embed::load(&url, &title, start.unwrap_or(0.0), &key.unwrap_or_default(), &subtitles.unwrap_or_default(), &headers.unwrap_or_default())
}

#[tauri::command]
fn player_stop() -> Result<(), String> {
    embed::stop()
}

#[tauri::command]
fn player_cmd(args: Vec<String>) -> Result<(), String> {
    embed::command(&args)
}

#[tauri::command]
fn player_set(name: String, value: Value) -> Result<(), String> {
    embed::set(&name, &value)
}

#[tauri::command]
fn player_tracks() -> Result<Value, String> {
    embed::tracks()
}

/// Alterna a tela cheia pelo estado real da janela (o JS não precisa adivinhar) e devolve o novo estado.
#[tauri::command]
fn toggle_fullscreen(window: tauri::WebviewWindow) -> Result<bool, String> {
    let on = !window.is_fullscreen().map_err(|e| e.to_string())?;
    window.set_fullscreen(on).map_err(|e| e.to_string())?;
    Ok(on)
}

#[tauri::command]
fn set_fullscreen(window: tauri::WebviewWindow, on: bool) -> Result<(), String> {
    let r = window.set_fullscreen(on).map_err(|e| e.to_string());
    if std::env::var_os("TP_PLAY_TEST").is_some() {
        eprintln!("[fs] set_fullscreen({on}) -> {r:?}");
    }
    r
}

#[tauri::command]
async fn cast_discover() -> Vec<cast::Device> {
    cast::discover(std::time::Duration::from_secs(3)).await
}

#[tauri::command]
async fn cast_start(
    device: cast::Device,
    torrent_id: usize,
    file_idx: usize,
    name: String,
    title: String,
    transcode: Option<bool>,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let token = cast::ensure_proxy(&state.engine.token).await.map_err(|e| format!("proxy da rede local: {e}"))?;
    let ip = cast::local_ip_for(&device.host, device.port).ok_or("não consegui descobrir o IP local")?;
    let lower = name.to_lowercase();
    let is_mp4 = lower.ends_with(".mp4") || lower.ends_with(".m4v");
    let tr = transcode.unwrap_or(!is_mp4);
    let url = format!("http://{ip}:{}/{}/{torrent_id}/{file_idx}?t={token}", cast::PROXY_PORT, if tr { "castx" } else { "cast" });
    let mime = if tr || is_mp4 { "video/mp4" } else if lower.ends_with(".webm") { "video/webm" } else { "video/x-matroska" };
    cast::start(device, url, title, mime.into()).await.map_err(|e| format!("{e:#}"))
}

#[tauri::command]
async fn cast_control(action: String, value: Option<f64>) -> Result<Value, String> {
    cast::control(&action, value).await.map_err(|e| format!("{e:#}"))
}

#[tauri::command]
async fn cast_stop() {
    cast::stop().await
}

fn main() {
    let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap();
    settings::Settings::migrate_legacy();
    let settings = Settings::load();
    let engine = rt
        .block_on(Engine::start(settings.download_path(), 3030, settings.peer_limit))
        .expect("falha ao iniciar engine");
    let engine_arc = Arc::new(engine);
    let is_open_arg = |a: &String| a.starts_with("magnet:") || a.starts_with("stremio:") || std::path::Path::new(a).is_file();
    let launch_magnet = std::env::args().skip(1).find(is_open_arg);
    tauri::async_runtime::set(rt.handle().clone());
    if std::env::var_os("TP_CAST_DEBUG").is_some() {
        // modo de depuração: sobe o proxy da LAN e lista os aparelhos encontrados
        let proxy_token = rt.block_on(cast::ensure_proxy(&engine_arc.token)).expect("proxy");
        rt.spawn(async {
            let devs = cast::discover(std::time::Duration::from_secs(4)).await;
            eprintln!("[cast-debug] {} aparelho(s): {:?}", devs.len(), devs.iter().map(|d| (&d.name, &d.kind, &d.host)).collect::<Vec<_>>());
        });
        // teste de ponta a ponta num aparelho escolhido: TP_CAST_TEST="Sala de estar"
        if let Ok(target) = std::env::var("TP_CAST_TEST") {
            let eng = engine_arc.clone();
            let proxy_token = proxy_token.clone();
            rt.spawn(async move {
                use std::time::Duration;
                let log = |m: &str| eprintln!("[cast-test] {m}");
                let devs = cast::discover(Duration::from_secs(4)).await;
                let Some(dev) = devs.into_iter().find(|d| d.name == target) else { return log("aparelho não encontrado") };
                let r = eng.session.add_torrent(
                    AddTorrent::from_url("magnet:?xt=urn:btih:dd8255ecdc7ca55fb0bbf81323d87062db1f6d1c&tr=udp%3A%2F%2Ftracker.opentrackr.org%3A1337&tr=udp%3A%2F%2Fexplodie.org%3A6969"),
                    Some(AddTorrentOptions { overwrite: true, ..Default::default() }),
                ).await;
                let h = match r { Ok(AddTorrentResponse::Added(_, h)) | Ok(AddTorrentResponse::AlreadyManaged(_, h)) => h, _ => return log("falha ao adicionar torrent") };
                if h.wait_until_initialized().await.is_err() { return log("torrent não inicializou") }
                let ip = cast::local_ip_for(&dev.host, dev.port).unwrap();
                let url = format!("http://{ip}:{}/cast/{}/1?t={proxy_token}", cast::PROXY_PORT, h.id());
                log(&format!("transmitindo {url} para {} ({})", dev.name, dev.host));
                match cast::start(dev, url, "Big Buck Bunny (teste)".into(), "video/mp4".into()).await {
                    Ok(()) => log("cast_start OK"),
                    Err(e) => return log(&format!("cast_start ERRO: {e:#}")),
                }
                for i in 0..5 {
                    tokio::time::sleep(Duration::from_secs(3)).await;
                    log(&format!("status {i}: {:?}", cast::control("status", None).await.map_err(|e| e.to_string())));
                }
                log(&format!("pause: {:?}", cast::control("pause", None).await.map_err(|e| e.to_string())));
                tokio::time::sleep(Duration::from_secs(3)).await;
                log(&format!("status pausado: {:?}", cast::control("status", None).await.map_err(|e| e.to_string())));
                log(&format!("play: {:?}", cast::control("play", None).await.map_err(|e| e.to_string())));
                tokio::time::sleep(Duration::from_secs(2)).await;
                log(&format!("seek 60s: {:?}", cast::control("seek", Some(60.0)).await.map_err(|e| e.to_string())));
                tokio::time::sleep(Duration::from_secs(4)).await;
                log(&format!("status após seek: {:?}", cast::control("status", None).await.map_err(|e| e.to_string())));
                cast::stop().await;
                log("stop enviado — fim do teste");
            });
        }
    }

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            // outro lançamento (magnet:, stremio://, arquivo): repassa para esta instância e traz a janela
            use tauri::Emitter;
            if let Some(a) = args.iter().skip(1).find(|a| a.starts_with("magnet:") || a.starts_with("stremio:") || std::path::Path::new(a.as_str()).is_file()) {
                let _ = app.emit("open-external", a.clone());
            }
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.show();
                let _ = w.set_focus();
            }
        }))
        .plugin(tauri_plugin_window_state::Builder::default().build())
        .plugin(tauri_plugin_dialog::init())
        .manage(AppState { engine: engine_arc.clone(), settings: Mutex::new(settings), launch_magnet: Mutex::new(launch_magnet) })
        .setup(|app| {
            mpris::init(app.handle().clone());
            // depuração: TP_PLAY_TEST=/caminho/video abre o player embutido sozinho e imprime o estado
            if let Ok(path) = std::env::var("TP_PLAY_TEST") {
                let win = app.get_webview_window("main");
                let win2 = win.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_secs(7));
                    let js = format!("openEmbedded({{ url: {:?}, title: 'Teste embutido', start: 0, subs: [], key: 't', ctx: {{ meta: {{ id: 't', type: 'movie', name: 'Teste', poster: '' }}, videoId: 't' }} }})", path);
                    if let Some(w) = win { let _ = w.eval(&js); }
                    let sub = || embed::debug_state().split(" sub-pos=").nth(1).and_then(|x| x.split(' ').next()).unwrap_or("?").to_string();
                    std::thread::sleep(std::time::Duration::from_secs(2));
                    eprintln!("[play-test] controles visíveis      -> sub-pos={}", sub());
                    std::thread::sleep(std::time::Duration::from_millis(2600));        // passa dos 3 s de inatividade
                    eprintln!("[play-test] controles escondidos    -> sub-pos={}", sub());
                    if let Some(w) = win2.as_ref() { let _ = w.eval("bumpIdle()"); }
                    std::thread::sleep(std::time::Duration::from_millis(900));
                    eprintln!("[play-test] controles voltaram      -> sub-pos={}", sub());
                    // clica no botão de tela cheia como o usuário e lê o estado real da janela
                    if let Some(w) = win2 {
                        for n in 0..2 {
                            let _ = w.eval("document.querySelector('#vp-fs').click()");
                            std::thread::sleep(std::time::Duration::from_millis(1800));
                            eprintln!("[play-test] clique {n} no botão: is_fullscreen={:?}", w.is_fullscreen());
                        }
                    }
                });
            }
            // player embutido: se falhar (sem libmpv/GL), a UI cai para o mpv externo
            let hw = app.state::<AppState>().settings.lock().unwrap().hwdec.clone();
            if let Err(e) = embed::install(app.handle(), &hw) {
                eprintln!("[player] embutido indisponível: {e}");
            }
            // bandeja do sistema (como o shell do Stremio)
            let ui_lang = app.state::<AppState>().settings.lock().unwrap().ui_lang.clone();
            let (l_show, l_quit) = tray_labels(&ui_lang);
            let show = MenuItem::with_id(app, "show", l_show, true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", l_quit, true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show, &quit])?;
            let mut tray = TrayIconBuilder::new().tooltip("FluxDeck").menu(&menu).on_menu_event(|app, ev| match ev.id.as_ref() {
                "show" => {
                    if let Some(w) = app.get_webview_window("main") {
                        let _ = w.show();
                        let _ = w.set_focus();
                    }
                }
                "quit" => app.exit(0),
                _ => {}
            });
            if let Some(icon) = app.default_window_icon() {
                tray = tray.icon(icon.clone());
            }
            tray.build(app)?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            fetch_text, prepare_stream, play, torrent_stats, stop_torrent, list_torrents,
            get_settings, set_settings, cache_size, clear_cache, take_launch_magnet,
            cast_discover, cast_start, cast_control, cast_stop,
            notify, media_meta, open_local, path_kind, handlers_registered, register_handlers, unregister_handlers, player_ready, player_load, player_stop, player_cmd, player_set, player_tracks, set_fullscreen, toggle_fullscreen,
            sync_read, sync_write, translate_subtitle, translate_cancel, ollama_status, ollama_pull, ollama_pull_cancel, hw_info, translate_test, deepl_usage, ai_list_models, open_external, trakt_status, trakt_device_start, trakt_device_poll, trakt_logout, trakt_request, open_trakt_url
        ])
        .run(tauri::generate_context!())
        .expect("erro ao rodar o app");
}
