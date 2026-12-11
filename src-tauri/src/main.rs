// no Windows o app (release) abre sem janela de console
#![cfg_attr(windows, windows_subsystem = "windows")]

mod cast;
mod commands;
#[cfg_attr(windows, path = "embed_win.rs")]
#[cfg_attr(not(any(target_os = "linux", windows)), path = "embed_stub.rs")]
mod embed;
mod local;
#[cfg_attr(not(target_os = "linux"), path = "mpris_stub.rs")]
mod mpris;
mod player;
mod settings;
mod state;
mod trakt;
mod translate;

use std::sync::{Arc, Mutex};

use settings::Settings;
use state::AppState;
use tauri::{
    menu::{Menu, MenuItem},
    tray::TrayIconBuilder,
    Manager,
};
use torrent_core::Engine;

/* ---- player embutido (libmpv dentro da janela) ---- */
/// Textos da bandeja no idioma escolhido ("auto" segue o idioma do sistema).
/// Idioma do sistema (ex.: "pt_BR", "en-US").
#[cfg(windows)]
fn system_locale() -> String {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetUserDefaultLocaleName(buf: *mut u16, len: i32) -> i32;
    }
    let mut buf = [0u16; 85];
    let n = unsafe { GetUserDefaultLocaleName(buf.as_mut_ptr(), buf.len() as i32) };
    if n > 1 { String::from_utf16_lossy(&buf[..n as usize - 1]) } else { String::new() }
}

#[cfg(not(windows))]
fn system_locale() -> String {
    std::env::var("LC_ALL").or_else(|_| std::env::var("LC_MESSAGES")).or_else(|_| std::env::var("LANG")).unwrap_or_default()
}

fn tray_labels(pref: &str) -> (&'static str, &'static str) {
    let sys = system_locale();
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
    let builder = tauri::Builder::default();
    #[cfg(windows)]
    let builder = builder.plugin(tauri_plugin_notification::init());
    builder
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
        .manage(AppState { engine: engine_arc.clone(), settings: Mutex::new(settings), launch_magnet: Mutex::new(launch_magnet), jobs: Default::default(), cast: Default::default(), trakt_verifier: Mutex::new(None) })
        .setup(|app| {
            mpris::init(app.handle().clone());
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
            commands::torrent::prepare_stream, commands::torrent::torrent_stats, commands::torrent::stop_torrent, commands::torrent::list_torrents, commands::torrent::cache_size, commands::torrent::clear_cache,
            commands::settings::get_settings, commands::settings::set_settings, commands::settings::take_launch_magnet,
            commands::store::store_load, commands::store::store_save, commands::sync::sync_read, commands::sync::sync_write,
            commands::translate::translate_subtitle, commands::translate::extract_embedded_sub, commands::translate::ollama_status, commands::translate::ollama_pull, commands::translate::ollama_pull_cancel, commands::translate::hw_info, commands::translate::translate_cancel, commands::translate::translate_test, commands::translate::deepl_usage, commands::translate::ai_list_models,
            commands::trakt::trakt_status, commands::trakt::trakt_device_start, commands::trakt::trakt_device_poll, commands::trakt::trakt_logout, commands::trakt::trakt_request,
            commands::system::fetch_text, commands::system::open_external, commands::system::notify, commands::system::open_local, commands::system::path_kind, commands::system::handlers_registered, commands::system::register_handlers, commands::system::unregister_handlers,
            commands::player::play, commands::player::media_meta, commands::player::player_ready, commands::player::player_load, commands::player::player_stop, commands::player::player_cmd, commands::player::player_set, commands::player::player_tracks, commands::player::toggle_fullscreen, commands::player::set_fullscreen,
            commands::cast::cast_discover, commands::cast::cast_start, commands::cast::cast_control, commands::cast::cast_stop
        ])
        .run(tauri::generate_context!())
        .expect("erro ao rodar o app");
}
