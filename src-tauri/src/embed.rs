//! Player embutido: o libmpv desenha num `GtkGLArea` que fica POR BAIXO do webview (transparente),
//! como o shell Linux do Stremio faz. Os controles são HTML por cima do vídeo.
use std::{
    cell::RefCell,
    ffi::c_void,
    rc::Rc,
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};

use gtk::{glib, prelude::*};
use libmpv2::{
    events::{Event, PropertyData},
    render::{OpenGLInitParams, RenderContext, RenderParam, RenderParamApiType},
    Format, Mpv,
};
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager};

static PLAYER: OnceLock<&'static Mpv> = OnceLock::new();
static CURRENT_KEY: Mutex<String> = Mutex::new(String::new());
static READY: OnceLock<bool> = OnceLock::new();
static PAUSED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static META: Mutex<(String, Option<String>)> = Mutex::new((String::new(), None));

pub fn paused() -> bool {
    PAUSED.load(std::sync::atomic::Ordering::Relaxed)
}

/// Título/capa para o MPRIS (o ambiente de trabalho mostra o que está tocando).
pub fn set_meta(title: &str, cover: Option<String>) {
    *META.lock().unwrap() = (title.to_string(), cover.clone());
    crate::mpris::metadata(title, cover.as_deref(), 0.0);
}

pub fn ready() -> bool {
    READY.get().copied().unwrap_or(false)
}

/* ---- funções OpenGL via libepoxy: ela exporta variáveis `epoxy_glXxx` que guardam o ponteiro da função ---- */
static EPOXY: OnceLock<Option<libloading::Library>> = OnceLock::new();

fn epoxy() -> Option<&'static libloading::Library> {
    EPOXY
        .get_or_init(|| unsafe { libloading::Library::new("libepoxy.so.0").or_else(|_| libloading::Library::new("libepoxy.so")).ok() })
        .as_ref()
}

fn gl_proc(_: &(), name: &str) -> *mut c_void {
    let Some(lib) = epoxy() else { return std::ptr::null_mut() };
    let sym = format!("epoxy_{name}\0");
    unsafe {
        match lib.get::<*const c_void>(sym.as_bytes()) {
            Ok(s) => {
                let var = *s as *const *const c_void; // endereço da variável
                if var.is_null() { std::ptr::null_mut() } else { *var as *mut c_void }
            }
            Err(_) => std::ptr::null_mut(),
        }
    }
}

fn current_fbo() -> i32 {
    type GetInt = unsafe extern "C" fn(u32, *mut i32);
    let p = gl_proc(&(), "glGetIntegerv");
    if p.is_null() {
        return 0;
    }
    let f: GetInt = unsafe { std::mem::transmute(p) };
    let mut fbo = 0i32;
    unsafe { f(0x8CA6, &mut fbo) }; // GL_FRAMEBUFFER_BINDING
    fbo
}

/* ---- instala o player na janela principal ---- */
pub fn install(app: &AppHandle, hwdec: &str) -> Result<(), String> {
    // o mpv só inicia com LC_NUMERIC=C (o GTK deixa a localidade do sistema, com vírgula decimal)
    unsafe { libc::setlocale(libc::LC_NUMERIC, c"C".as_ptr()) };
    let mpv: &'static Mpv = Box::leak(Box::new(
        Mpv::with_initializer(|i| {
            i.set_property("vo", "libmpv")?;
            i.set_property("hwdec", if hwdec == "auto-safe" { "auto-copy-safe" } else { hwdec })?;
            i.set_property("osc", false)?;
            i.set_property("input-default-bindings", false)?;
            i.set_property("input-vo-keyboard", false)?;
            i.set_property("keep-open", "yes")?;
            i.set_property("idle", "yes")?;
            i.set_property("cache", "yes")?;
            i.set_property("demuxer-max-bytes", "256MiB")?;
            i.set_property("demuxer-readahead-secs", 120i64)?;
            i.set_property("sub-auto", "no")?;
            i.set_property("audio-display", "no")?;
            i.set_property("sub-font", "Roboto")?;
            if std::env::var_os("FLUXDECK_MPV_LOG").is_some() {
                i.set_property("terminal", "yes")?;
                i.set_property("msg-level", "all=v")?;
            }
            Ok(())
        })
        .map_err(|e| format!("não consegui iniciar o libmpv: {e}"))?,
    ));
    let _ = PLAYER.set(mpv);
    if epoxy().is_none() {
        return Err("libepoxy não encontrada".into());
    }

    let win = app.get_webview_window("main").ok_or("janela principal não encontrada")?;
    win.with_webview(move |wv| {
        let webview = wv.inner(); // webkit2gtk::WebView
        let Some(parent) = webview.parent() else { eprintln!("[player] webview sem pai"); return };
        let Ok(container) = parent.downcast::<gtk::Container>() else { eprintln!("[player] pai do webview não é um container"); return };

        let glarea = gtk::GLArea::new();
        glarea.set_auto_render(false);
        glarea.set_has_depth_buffer(false);
        glarea.set_hexpand(true);
        glarea.set_vexpand(true);

        // IMPORTANTE: conectar os sinais ANTES de mostrar o widget (senão o `realize` já passou)
        let rc: Rc<RefCell<Option<RenderContext<'static>>>> = Rc::new(RefCell::new(None));
        {
            let rc = rc.clone();
            let weak = glib::SendWeakRef::from(glarea.downgrade());
            glarea.connect_realize(move |area| {
                area.make_current();
                if let Some(e) = area.error() {
                    eprintln!("[player] GLArea sem contexto GL: {e}");
                    return;
                }
                let ctx = mpv.create_render_context::<()>([
                    RenderParam::ApiType(RenderParamApiType::OpenGl),
                    RenderParam::InitParams(OpenGLInitParams { get_proc_address: gl_proc, ctx: () }),
                ]);
                match ctx {
                    Ok(mut c) => {
                        let weak = weak.clone();
                        c.set_update_callback(move || {
                            let weak = weak.clone();
                            glib::idle_add_once(move || {
                                if let Some(a) = weak.upgrade() {
                                    a.queue_render();
                                }
                            });
                        });
                        *rc.borrow_mut() = Some(c);
                        let _ = READY.set(true);
                        eprintln!("[player] vídeo embutido pronto");
                    }
                    Err(e) => eprintln!("[player] render context falhou: {e}"),
                }
            });
        }
        {
            let rc = rc.clone();
            glarea.connect_render(move |area, _| {
                if let Some(c) = rc.borrow().as_ref() {
                    let s = area.scale_factor();
                    let _ = c.render::<()>(current_fbo(), area.allocated_width() * s, area.allocated_height() * s, true);
                }
                glib::Propagation::Stop
            });
        }
        glarea.connect_unrealize({
            let rc = rc.clone();
            move |area| {
                // liberar o contexto do mpv chama funções GL: o contexto precisa estar atual (senão a libepoxy aborta)
                area.make_current();
                rc.borrow_mut().take();
            }
        });

        // reparenta: [vbox]-(webview)  =>  [vbox]-(overlay: glarea base + webview por cima)
        let overlay = gtk::Overlay::new();
        container.remove(&webview);
        overlay.add(&glarea);
        overlay.add_overlay(&webview);
        if let Some(b) = container.downcast_ref::<gtk::Box>() {
            b.pack_start(&overlay, true, true, 0);
        } else {
            container.add(&overlay);
        }
        // fundo do webview transparente (a página decide quando mostrar o vídeo por baixo)
        use webkit2gtk::WebViewExt;
        webview.set_background_color(&gtk::gdk::RGBA::new(0.0, 0.0, 0.0, 0.0));
        overlay.show_all();
        eprintln!("[player] área de vídeo instalada (realizada: {})", glarea.is_realized());
    })
    .map_err(|e| e.to_string())?;

    spawn_event_loop(app.clone(), mpv);
    Ok(())
}

/* ---- eventos do mpv -> UI ---- */
fn spawn_event_loop(app: AppHandle, mpv: &'static Mpv) {
    for (i, (name, fmt)) in [
        ("time-pos", Format::Double), ("duration", Format::Double), ("pause", Format::Flag), ("volume", Format::Double),
        ("mute", Format::Flag), ("speed", Format::Double), ("paused-for-cache", Format::Flag), ("seeking", Format::Flag),
        ("eof-reached", Format::Flag), ("aid", Format::String), ("sid", Format::String), ("sub-delay", Format::Double),
        ("audio-delay", Format::Double), ("track-list/count", Format::Int64), ("demuxer-cache-time", Format::Double),
    ]
    .into_iter()
    .enumerate()
    {
        let _ = mpv.observe_property(name, fmt, i as u64 + 1);
    }
    std::thread::spawn(move || {
        let (mut time, mut duration, mut last_emit, mut last_prog, mut last_mpris) = (0.0_f64, 0.0_f64, Instant::now(), Instant::now(), Instant::now());
        loop {
            let Some(ev) = mpv.wait_event(0.5) else { continue };
            let Ok(ev) = ev else { continue };
            match ev {
                Event::PropertyChange { name, change, .. } => {
                    let v = match change {
                        PropertyData::Double(d) => json!(d),
                        PropertyData::Flag(b) => json!(b),
                        PropertyData::Int64(n) => json!(n),
                        PropertyData::Str(s) | PropertyData::OsdStr(s) => json!(s),
                        PropertyData::None => Value::Null,
                    };
                    match name {
                        "time-pos" => {
                            time = v.as_f64().unwrap_or(time);
                            if last_emit.elapsed() < Duration::from_millis(250) {
                                continue;
                            }
                            last_emit = Instant::now();
                        }
                        "duration" => {
                            duration = v.as_f64().unwrap_or(duration);
                            let m = META.lock().unwrap().clone();
                            crate::mpris::metadata(&m.0, m.1.as_deref(), duration);
                        }
                        "pause" => {
                            let p = v.as_bool().unwrap_or(false);
                            PAUSED.store(p, std::sync::atomic::Ordering::Relaxed);
                            crate::mpris::state(if p { "paused" } else { "playing" }, time);
                        }
                        _ => {}
                    }
                    let _ = app.emit("mpv-prop", json!({ "name": name, "value": v }));
                    if name == "time-pos" && last_mpris.elapsed() >= Duration::from_secs(1) {
                        last_mpris = Instant::now();
                        crate::mpris::state(if paused() { "paused" } else { "playing" }, time);
                    }
                    if name == "time-pos" && duration > 0.0 && last_prog.elapsed() >= Duration::from_secs(2) {
                        last_prog = Instant::now();
                        let key = CURRENT_KEY.lock().unwrap().clone();
                        let _ = app.emit("player-progress", json!({ "key": key, "time": time, "duration": duration }));
                    }
                }
                Event::FileLoaded => {
                    let _ = app.emit("mpv-loaded", json!({}));
                }
                Event::EndFile(reason) => {
                    let r = format!("{reason:?}").to_lowercase();
                    let key = CURRENT_KEY.lock().unwrap().clone();
                    let eof = r.contains("eof");
                    crate::mpris::state("stopped", 0.0);
                    let _ = app.emit("mpv-end", json!({ "reason": r }));
                    if eof || r.contains("error") {
                        let ended = eof || (duration > 0.0 && time >= duration - 30.0);
                        let _ = app.emit("player-closed", json!({ "key": key, "time": time, "duration": duration, "ended": ended, "error": r.contains("error") }));
                    }
                }
                _ => {}
            }
        }
    });
}

/* ---- comandos ---- */
fn player() -> Result<&'static Mpv, String> {
    PLAYER.get().copied().ok_or_else(|| "player embutido indisponível".to_string())
}

/// Manda o `loadfile` com os cabeçalhos (senha da API local, Referer de addon…). Separado de `load` para o teste
/// de ponta a ponta poder usar um libmpv sem janela com exatamente o mesmo caminho.
fn open_url(p: &Mpv, url: &str, title: &str, start: f64, headers: &[String]) -> Result<(), String> {
    // um item por vez com `change-list append`, que não interpreta escapes
    // (o formato "%tamanho%valor" do --http-header-fields chegava ao servidor como um cabeçalho inválido e dava 401)
    let _ = p.command("change-list", &["http-header-fields", "clr", ""]);
    for h in headers {
        let _ = p.command("change-list", &["http-header-fields", "append", h]);
    }
    let mut opts = format!("force-media-title={},pause=no", title.replace(',', " ").replace('=', ":"));
    if start > 5.0 {
        opts.push_str(&format!(",start={start}"));
    }
    p.command("loadfile", &[url, "replace", "-1", &opts]).map_err(|e| e.to_string())
}

pub fn load(url: &str, title: &str, start: f64, key: &str, subs: &[String], headers: &[String]) -> Result<(), String> {
    let p = player()?;
    *CURRENT_KEY.lock().unwrap() = key.to_string();
    open_url(p, url, title, start, headers)?;
    for s in subs {
        let _ = p.command("sub-add", &[s, "auto"]);
    }
    Ok(())
}

pub fn stop() -> Result<(), String> {
    player()?.command("stop", &[]).map_err(|e| e.to_string())
}

const CMDS: &[&str] = &["seek", "sub-add", "sub-remove", "audio-add", "cycle", "add", "show-text", "frame-step", "frame-back-step", "sub-seek", "stop"];

pub fn command(args: &[String]) -> Result<(), String> {
    let name = args.first().ok_or("comando vazio")?;
    if !CMDS.contains(&name.as_str()) {
        return Err(format!("comando não permitido: {name}"));
    }
    let rest: Vec<&str> = args[1..].iter().map(|s| s.as_str()).collect();
    player()?.command(name, &rest).map_err(|e| e.to_string())
}

const PROPS: &[&str] = &[
    "pause", "volume", "mute", "speed", "aid", "sid", "secondary-sid", "sub-delay", "audio-delay", "sub-scale", "sub-pos",
    "sub-color", "sub-bold", "sub-visibility", "time-pos", "video-zoom", "panscan", "hwdec",
];

pub fn set(name: &str, value: &Value) -> Result<(), String> {
    if !PROPS.contains(&name) {
        return Err(format!("propriedade não permitida: {name}"));
    }
    let p = player()?;
    let r = match value {
        Value::Bool(b) => p.set_property(name, *b),
        Value::Number(n) if n.is_i64() && !matches!(name, "volume" | "speed" | "sub-delay" | "audio-delay" | "sub-scale" | "time-pos" | "video-zoom" | "panscan") => p.set_property(name, n.as_i64().unwrap()),
        Value::Number(n) => p.set_property(name, n.as_f64().unwrap_or(0.0)),
        Value::String(s) => p.set_property(name, s.as_str()),
        _ => return Err("valor inválido".into()),
    };
    r.map_err(|e| e.to_string())
}

/// Lista de faixas (áudio, legenda, vídeo) lida propriedade por propriedade (não depende de JSON do mpv).
pub fn tracks() -> Result<Value, String> {
    let p = player()?;
    let n: i64 = p.get_property("track-list/count").unwrap_or(0);
    let mut out = vec![];
    for i in 0..n {
        let s = |k: &str| p.get_property::<String>(&format!("track-list/{i}/{k}")).ok();
        let b = |k: &str| p.get_property::<bool>(&format!("track-list/{i}/{k}")).unwrap_or(false);
        out.push(json!({
            "id": p.get_property::<i64>(&format!("track-list/{i}/id")).unwrap_or(0),
            "type": s("type"), "lang": s("lang"), "title": s("title"), "codec": s("codec"),
            "selected": b("selected"), "external": b("external"), "forced": b("forced"), "default": b("default"),
            "channels": p.get_property::<i64>(&format!("track-list/{i}/demux-channel-count")).ok(),
        }));
    }
    Ok(Value::Array(out))
}

#[cfg(test)]
mod tests {
    use super::*;
    use libmpv2::events::Event as Ev;
    use torrent_core::{
        librqbit::{create_torrent, spawn_utils::BlockingSpawner, AddTorrent, AddTorrentOptions, AddTorrentResponse, CreateTorrentOptions},
        Engine,
    };

    /// Gera um vídeo curto de verdade (precisa do ffmpeg; sem ele o teste é pulado).
    fn make_video(path: &std::path::Path) -> bool {
        std::process::Command::new("ffmpeg")
            .args(["-loglevel", "error", "-y", "-f", "lavfi", "-i", "testsrc=d=3:s=160x120:r=15", "-f", "lavfi", "-i", "sine=d=3", "-shortest", "-pix_fmt", "yuv420p"])
            .arg(path)
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }

    /// libmpv sem janela e sem áudio, só para abrir e decodificar.
    fn headless() -> Mpv {
        unsafe { libc::setlocale(libc::LC_NUMERIC, c"C".as_ptr()) };
        Mpv::with_initializer(|i| {
            i.set_property("vo", "null")?;
            i.set_property("ao", "null")?;
            i.set_property("idle", "yes")?;
            i.set_property("ytdl", false)?;
            Ok(())
        })
        .expect("libmpv")
    }

    /// Espera o arquivo carregar (true) ou falhar (false).
    fn wait_loaded(p: &Mpv, secs: u64) -> bool {
        let t0 = Instant::now();
        while t0.elapsed() < Duration::from_secs(secs) {
            match p.wait_event(0.5) {
                Some(Ok(Ev::FileLoaded)) => return true,
                Some(Ok(Ev::EndFile(_))) => return false,
                _ => {}
            }
        }
        false
    }

    /// O mesmo caminho do app: torrent completo no disco, API com senha, player abrindo a URL com `open_url`.
    /// Foi esse trecho que travou na 0.2.1/0.2.2 (HTTP 401 por causa do formato dos cabeçalhos).
    #[tokio::test(flavor = "multi_thread")]
    async fn player_abre_stream_com_senha() {
        let dir = std::env::temp_dir().join(format!("fluxdeck-e2e-{}", std::process::id()));
        let media = dir.join("media");
        std::fs::create_dir_all(&media).unwrap();
        let file = media.join("ep.mp4");
        if !make_video(&file) {
            eprintln!("ffmpeg indisponível: teste pulado");
            return;
        }
        let t = create_torrent(&file, CreateTorrentOptions::default(), &BlockingSpawner::new(1)).await.unwrap();
        let e = Engine::start(dir.join("state"), 0, 10).await.unwrap();
        let resp = e
            .session
            .add_torrent(AddTorrent::from_bytes(t.as_bytes().unwrap()), Some(AddTorrentOptions { overwrite: true, output_folder: Some(media.to_string_lossy().into_owned()), ..Default::default() }))
            .await
            .unwrap();
        let h = match resp {
            AddTorrentResponse::Added(_, h) | AddTorrentResponse::AlreadyManaged(_, h) => h,
            _ => panic!("list_only"),
        };
        h.wait_until_initialized().await.unwrap();
        let url = e.stream_url(h.id(), 0);
        let auth = e.auth_header();
        let (ok_with, ok_without) = tokio::task::spawn_blocking(move || {
            let p = headless();
            open_url(&p, &url, "Teste", 0.0, &[auth]).unwrap();
            let with = wait_loaded(&p, 20);
            let p2 = headless();
            open_url(&p2, &url, "Teste", 0.0, &[]).unwrap();
            (with, wait_loaded(&p2, 5))
        })
        .await
        .unwrap();
        assert!(ok_with, "o player deve abrir o stream com o cabeçalho de senha");
        assert!(!ok_without, "sem a senha a API deve recusar (401)");
        let _ = std::fs::remove_dir_all(dir);
    }
}
