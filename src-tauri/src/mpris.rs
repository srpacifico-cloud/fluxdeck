//! Teclas de mídia / MPRIS (D-Bus): o ambiente de trabalho passa a mostrar e controlar o que está tocando.
use std::{sync::Mutex, time::Duration};

use souvlaki::{MediaControlEvent, MediaControls, MediaMetadata, MediaPlayback, MediaPosition, PlatformConfig};
use tauri::{AppHandle, Emitter};

static CONTROLS: Mutex<Option<MediaControls>> = Mutex::new(None);

pub fn init(app: AppHandle) {
    let cfg = PlatformConfig { dbus_name: "fluxdeck", display_name: "FluxDeck", hwnd: None };
    let mut c = match MediaControls::new(cfg) {
        Ok(c) => c,
        Err(e) => return eprintln!("[mpris] indisponível: {e:?}"),
    };
    let handle = app.clone();
    let _ = c.attach(move |ev| match ev {
        MediaControlEvent::Play => { let _ = crate::embed::set("pause", &serde_json::json!(false)); }
        MediaControlEvent::Pause => { let _ = crate::embed::set("pause", &serde_json::json!(true)); }
        MediaControlEvent::Toggle => { let _ = crate::embed::set("pause", &serde_json::json!(!crate::embed::paused())); }
        MediaControlEvent::Stop => { let _ = handle.emit("mpris", "stop"); }
        MediaControlEvent::Next => { let _ = handle.emit("mpris", "next"); }
        MediaControlEvent::Previous => { let _ = handle.emit("mpris", "previous"); }
        MediaControlEvent::SeekBy(dir, d) => {
            let s = d.as_secs_f64() * if matches!(dir, souvlaki::SeekDirection::Forward) { 1.0 } else { -1.0 };
            let _ = crate::embed::command(&["seek".into(), s.to_string(), "relative".into()]);
        }
        MediaControlEvent::SetPosition(MediaPosition(p)) => { let _ = crate::embed::command(&["seek".into(), p.as_secs_f64().to_string(), "absolute".into()]); }
        _ => {}
    });
    *CONTROLS.lock().unwrap() = Some(c);
}

pub fn metadata(title: &str, cover: Option<&str>, duration: f64) {
    if let Some(c) = CONTROLS.lock().unwrap().as_mut() {
        let _ = c.set_metadata(MediaMetadata {
            title: Some(title),
            cover_url: cover,
            duration: (duration > 0.0).then(|| Duration::from_secs_f64(duration)),
            ..Default::default()
        });
    }
}

/// state: "playing" | "paused" | "stopped"
pub fn state(state: &str, position: f64) {
    if let Some(c) = CONTROLS.lock().unwrap().as_mut() {
        let progress = Some(MediaPosition(Duration::from_secs_f64(position.max(0.0))));
        let _ = c.set_playback(match state {
            "playing" => MediaPlayback::Playing { progress },
            "paused" => MediaPlayback::Paused { progress },
            _ => MediaPlayback::Stopped,
        });
    }
}
