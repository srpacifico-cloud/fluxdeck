//! Player embutido no Windows: o libmpv (`libmpv-2.dll`, carregada em tempo de execução) desenha na janela filha criada por ele
//! que fica POR BAIXO do webview (transparente), como no Linux (a janela do Tauri é `transparent`). Os controles são HTML por cima do vídeo.
//! Sem a DLL o app continua funcionando e a interface cai para o mpv externo.
use std::{
    ffi::{c_char, c_int, c_void, CStr, CString},
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, AtomicIsize, Ordering},
        Mutex, OnceLock,
    },
    time::{Duration, Instant},
};

use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager, WindowEvent};

type Handle = *mut c_void;

/* ---- API C do libmpv (só o que usamos) ---- */
struct Mpv {
    h: Handle,
    initialize: unsafe extern "C" fn(Handle) -> c_int,
    set_option_string: unsafe extern "C" fn(Handle, *const c_char, *const c_char) -> c_int,
    set_property_string: unsafe extern "C" fn(Handle, *const c_char, *const c_char) -> c_int,
    get_property_string: unsafe extern "C" fn(Handle, *const c_char) -> *mut c_char,
    command: unsafe extern "C" fn(Handle, *const *const c_char) -> c_int,
    observe_property: unsafe extern "C" fn(Handle, u64, *const c_char, c_int) -> c_int,
    wait_event: unsafe extern "C" fn(Handle, f64) -> *mut RawEvent,
    free: unsafe extern "C" fn(*mut c_void),
    error_string: unsafe extern "C" fn(c_int) -> *const c_char,
    _lib: libloading::Library,
}
// o libmpv é thread-safe (cliente API)
unsafe impl Send for Mpv {}
unsafe impl Sync for Mpv {}

#[repr(C)]
struct RawEvent {
    event_id: c_int,
    error: c_int,
    reply_userdata: u64,
    data: *mut c_void,
}
#[repr(C)]
struct RawProp {
    name: *const c_char,
    format: c_int,
    data: *mut c_void,
}
#[repr(C)]
struct RawEnd {
    reason: c_int,
    error: c_int,
}

const EV_END_FILE: c_int = 7;
const EV_FILE_LOADED: c_int = 8;
const EV_PROPERTY_CHANGE: c_int = 22;
const FMT_STRING: c_int = 1;
const FMT_FLAG: c_int = 3;
const FMT_INT64: c_int = 4;
const FMT_DOUBLE: c_int = 5;

enum Ev {
    Prop(String, Value),
    Loaded,
    End(String),
    Other,
}

fn cs(s: &str) -> Result<CString, String> {
    CString::new(s).map_err(|_| "texto com byte nulo".to_string())
}

impl Mpv {
    fn open(path: &std::path::Path) -> Result<Self, String> {
        unsafe {
            let lib = libloading::Library::new(path).map_err(|e| format!("não consegui carregar {}: {e}", path.display()))?;
            macro_rules! sym {
                ($n:literal) => {
                    *lib.get(concat!($n, "\0").as_bytes()).map_err(|e| format!("{}: {e}", $n))?
                };
            }
            let create: unsafe extern "C" fn() -> Handle = sym!("mpv_create");
            let h: Handle = create();
            if h.is_null() {
                return Err("mpv_create falhou".into());
            }
            Ok(Mpv {
                h,
                initialize: sym!("mpv_initialize"),
                set_option_string: sym!("mpv_set_option_string"),
                set_property_string: sym!("mpv_set_property_string"),
                get_property_string: sym!("mpv_get_property_string"),
                command: sym!("mpv_command"),
                observe_property: sym!("mpv_observe_property"),
                wait_event: sym!("mpv_wait_event"),
                free: sym!("mpv_free"),
                error_string: sym!("mpv_error_string"),
                _lib: lib,
            })
        }
    }

    fn err(&self, code: c_int) -> String {
        unsafe {
            let p = (self.error_string)(code);
            if p.is_null() { format!("erro {code}") } else { CStr::from_ptr(p).to_string_lossy().into_owned() }
        }
    }

    fn check(&self, code: c_int) -> Result<(), String> {
        if code < 0 { Err(self.err(code)) } else { Ok(()) }
    }

    fn option(&self, name: &str, value: &str) -> Result<(), String> {
        let (n, v) = (cs(name)?, cs(value)?);
        self.check(unsafe { (self.set_option_string)(self.h, n.as_ptr(), v.as_ptr()) }).map_err(|e| format!("{name}: {e}"))
    }

    fn init(&self) -> Result<(), String> {
        self.check(unsafe { (self.initialize)(self.h) })
    }

    fn set(&self, name: &str, value: &str) -> Result<(), String> {
        let (n, v) = (cs(name)?, cs(value)?);
        self.check(unsafe { (self.set_property_string)(self.h, n.as_ptr(), v.as_ptr()) })
    }

    fn get(&self, name: &str) -> Option<String> {
        let n = cs(name).ok()?;
        unsafe {
            let p = (self.get_property_string)(self.h, n.as_ptr());
            if p.is_null() {
                return None;
            }
            let s = CStr::from_ptr(p).to_string_lossy().into_owned();
            (self.free)(p as *mut c_void);
            Some(s)
        }
    }

    fn cmd(&self, args: &[&str]) -> Result<(), String> {
        let owned: Vec<CString> = args.iter().map(|a| cs(a)).collect::<Result<_, _>>()?;
        let mut ptrs: Vec<*const c_char> = owned.iter().map(|c| c.as_ptr()).collect();
        ptrs.push(std::ptr::null());
        self.check(unsafe { (self.command)(self.h, ptrs.as_ptr()) })
    }

    fn observe(&self, id: u64, name: &str, fmt: c_int) {
        if let Ok(n) = cs(name) {
            unsafe { (self.observe_property)(self.h, id, n.as_ptr(), fmt) };
        }
    }

    fn wait(&self, timeout: f64) -> Ev {
        unsafe {
            let e = (self.wait_event)(self.h, timeout);
            if e.is_null() {
                return Ev::Other;
            }
            let e = &*e;
            match e.event_id {
                EV_FILE_LOADED => Ev::Loaded,
                EV_END_FILE if !e.data.is_null() => {
                    let end = &*(e.data as *const RawEnd);
                    Ev::End(match end.reason {
                        0 => "eof",
                        2 => "stop",
                        3 => "quit",
                        4 => "error",
                        5 => "redirect",
                        _ => "unknown",
                    }
                    .into())
                }
                EV_PROPERTY_CHANGE if !e.data.is_null() => {
                    let p = &*(e.data as *const RawProp);
                    let name = CStr::from_ptr(p.name).to_string_lossy().into_owned();
                    let v = if p.data.is_null() {
                        Value::Null
                    } else {
                        match p.format {
                            FMT_FLAG => json!(*(p.data as *const c_int) != 0),
                            FMT_INT64 => json!(*(p.data as *const i64)),
                            FMT_DOUBLE => json!(*(p.data as *const f64)),
                            FMT_STRING => {
                                let sp = *(p.data as *const *const c_char);
                                if sp.is_null() { Value::Null } else { json!(CStr::from_ptr(sp).to_string_lossy()) }
                            }
                            _ => Value::Null,
                        }
                    };
                    Ev::Prop(name, v)
                }
                _ => Ev::Other,
            }
        }
    }
}

static PLAYER: OnceLock<&'static Mpv> = OnceLock::new();
static CURRENT_KEY: Mutex<String> = Mutex::new(String::new());
static READY: OnceLock<bool> = OnceLock::new();
static PAUSED: AtomicBool = AtomicBool::new(false);
static META: Mutex<(String, Option<String>)> = Mutex::new((String::new(), None));
static PARENT: AtomicIsize = AtomicIsize::new(0);
static CHILD: AtomicIsize = AtomicIsize::new(0);

#[allow(dead_code)] // só o MPRIS (Linux) usa
pub fn paused() -> bool {
    PAUSED.load(Ordering::Relaxed)
}

pub fn set_meta(title: &str, cover: Option<String>) {
    *META.lock().unwrap() = (title.to_string(), cover.clone());
    crate::mpris::metadata(title, cover.as_deref(), 0.0);
}

pub fn ready() -> bool {
    READY.get().copied().unwrap_or(false)
}

/* ---- janela filha (Win32) onde o mpv desenha ---- */
#[repr(C)]
struct Rect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[link(name = "user32")]
extern "system" {
    fn GetClientRect(h: isize, r: *mut Rect) -> i32;
    fn SetWindowPos(h: isize, after: isize, x: i32, y: i32, cx: i32, cy: i32, flags: u32) -> i32;
    fn FindWindowExW(parent: isize, after: isize, class: *const u16, name: *const u16) -> isize;
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Cobre toda a área do cliente da janela principal, no fundo da ordem Z (o webview fica por cima).
fn fit() {
    let parent = PARENT.load(Ordering::Relaxed);
    if parent == 0 {
        return;
    }
    // a janela de vídeo é criada pelo próprio mpv (classe "mpv") como filha da principal
    let mut child = CHILD.load(Ordering::Relaxed);
    if child == 0 {
        let class = wide("mpv");
        child = unsafe { FindWindowExW(parent, 0, class.as_ptr(), std::ptr::null()) };
        if child == 0 {
            return;
        }
        CHILD.store(child, Ordering::Relaxed);
    }
    let mut r = Rect { left: 0, top: 0, right: 0, bottom: 0 };
    unsafe {
        if GetClientRect(parent, &mut r) != 0 {
            const HWND_BOTTOM: isize = 1;
            const SWP_NOACTIVATE: u32 = 0x0010;
            SetWindowPos(child, HWND_BOTTOM, 0, 0, r.right - r.left, r.bottom - r.top, SWP_NOACTIVATE);
        }
    }
}

/// Procura a libmpv-2.dll: ao lado do executável (instalado), em resources/ (desenvolvimento) ou no PATH.
fn find_dll() -> PathBuf {
    let mut cands: Vec<PathBuf> = vec![];
    if let Some(dir) = std::env::current_exe().ok().and_then(|e| e.parent().map(|p| p.to_path_buf())) {
        cands.push(dir.join("libmpv-2.dll"));
        cands.push(dir.join("resources").join("libmpv-2.dll"));
    }
    cands.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources").join("libmpv-2.dll"));
    cands.into_iter().find(|p| p.is_file()).unwrap_or_else(|| PathBuf::from("libmpv-2.dll"))
}

/* ---- instala o player na janela principal ---- */
pub fn install(app: &AppHandle, hwdec: &str) -> Result<(), String> {
    let win = app.get_webview_window("main").ok_or("janela principal não encontrada")?;
    let parent = win.hwnd().map_err(|e| e.to_string())?.0 as isize;
    let mpv = Mpv::open(&find_dll())?;
    PARENT.store(parent, Ordering::Relaxed);
    win.on_window_event(|ev| {
        if matches!(ev, WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. }) {
            fit();
        }
    });

    mpv.option("wid", &parent.to_string())?;
    mpv.option("vo", "gpu")?;
    mpv.option("hwdec", hwdec)?;
    for (k, v) in [
        ("force-window", "yes"),
        ("osc", "no"),
        ("input-default-bindings", "no"),
        ("input-vo-keyboard", "no"),
        ("input-cursor", "no"),
        ("keep-open", "yes"),
        ("idle", "yes"),
        ("cache", "yes"),
        ("demuxer-max-bytes", "256MiB"),
        ("demuxer-readahead-secs", "120"),
        ("sub-auto", "no"),
        ("audio-display", "no"),
        ("sub-font", "Segoe UI"),
    ] {
        mpv.option(k, v)?;
    }
    if std::env::var_os("FLUXDECK_MPV_LOG").is_some() {
        let _ = mpv.option("terminal", "yes");
        let _ = mpv.option("msg-level", "all=v");
    }
    mpv.init().map_err(|e| format!("não consegui iniciar o libmpv: {e}"))?;
    let mpv: &'static Mpv = Box::leak(Box::new(mpv));
    let _ = PLAYER.set(mpv);
    let _ = READY.set(true);
    fit();
    eprintln!("[player] vídeo embutido pronto");
    spawn_event_loop(app.clone(), mpv);
    Ok(())
}

/* ---- eventos do mpv -> UI ---- */
fn spawn_event_loop(app: AppHandle, mpv: &'static Mpv) {
    for (i, (name, fmt)) in [
        ("time-pos", FMT_DOUBLE), ("duration", FMT_DOUBLE), ("pause", FMT_FLAG), ("volume", FMT_DOUBLE),
        ("mute", FMT_FLAG), ("speed", FMT_DOUBLE), ("paused-for-cache", FMT_FLAG), ("seeking", FMT_FLAG),
        ("eof-reached", FMT_FLAG), ("aid", FMT_STRING), ("sid", FMT_STRING), ("sub-delay", FMT_DOUBLE),
        ("audio-delay", FMT_DOUBLE), ("track-list/count", FMT_INT64), ("demuxer-cache-time", FMT_DOUBLE),
    ]
    .into_iter()
    .enumerate()
    {
        mpv.observe(i as u64 + 1, name, fmt);
    }
    std::thread::spawn(move || {
        let (mut time, mut duration, mut last_emit, mut last_prog) = (0.0_f64, 0.0_f64, Instant::now(), Instant::now());
        loop {
            match mpv.wait(0.5) {
                Ev::Prop(name, v) => {
                    match name.as_str() {
                        "time-pos" => {
                            time = v.as_f64().unwrap_or(time);
                            if last_emit.elapsed() < Duration::from_millis(250) {
                                continue;
                            }
                            last_emit = Instant::now();
                        }
                        "duration" => duration = v.as_f64().unwrap_or(duration),
                        "pause" => PAUSED.store(v.as_bool().unwrap_or(false), Ordering::Relaxed),
                        _ => {}
                    }
                    let _ = app.emit("mpv-prop", json!({ "name": name, "value": v }));
                    if name == "time-pos" && duration > 0.0 && last_prog.elapsed() >= Duration::from_secs(2) {
                        last_prog = Instant::now();
                        let key = CURRENT_KEY.lock().unwrap().clone();
                        let _ = app.emit("player-progress", json!({ "key": key, "time": time, "duration": duration }));
                    }
                }
                Ev::Loaded => {
                    let _ = app.emit("mpv-loaded", json!({}));
                }
                Ev::End(r) => {
                    let key = CURRENT_KEY.lock().unwrap().clone();
                    let eof = r.contains("eof");
                    let _ = app.emit("mpv-end", json!({ "reason": r }));
                    if eof || r.contains("error") {
                        let ended = eof || (duration > 0.0 && time >= duration - 30.0);
                        let _ = app.emit("player-closed", json!({ "key": key, "time": time, "duration": duration, "ended": ended, "error": r.contains("error") }));
                    }
                }
                Ev::Other => {}
            }
        }
    });
}

/* ---- comandos ---- */
fn player() -> Result<&'static Mpv, String> {
    PLAYER.get().copied().ok_or_else(|| "player embutido indisponível".to_string())
}

pub fn load(url: &str, title: &str, start: f64, key: &str, subs: &[String], headers: &[String]) -> Result<(), String> {
    let p = player()?;
    *CURRENT_KEY.lock().unwrap() = key.to_string();
    // um item por vez com `change-list append`, que não interpreta escapes
    let _ = p.cmd(&["change-list", "http-header-fields", "clr", ""]);
    for h in headers {
        let _ = p.cmd(&["change-list", "http-header-fields", "append", h]);
    }
    let mut opts = format!("force-media-title={},pause=no", title.replace(',', " ").replace('=', ":"));
    if start > 5.0 {
        opts.push_str(&format!(",start={start}"));
    }
    p.cmd(&["loadfile", url, "replace", "-1", &opts])?;
    for s in subs {
        let _ = p.cmd(&["sub-add", s, "auto"]);
    }
    Ok(())
}

pub fn stop() -> Result<(), String> {
    player()?.cmd(&["stop"])
}

const CMDS: &[&str] = &["seek", "sub-add", "sub-remove", "audio-add", "cycle", "add", "show-text", "frame-step", "frame-back-step", "sub-seek", "stop"];

pub fn command(args: &[String]) -> Result<(), String> {
    let name = args.first().ok_or("comando vazio")?;
    if !CMDS.contains(&name.as_str()) {
        return Err(format!("comando não permitido: {name}"));
    }
    let rest: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
    player()?.cmd(&rest)
}

const PROPS: &[&str] = &[
    "pause", "volume", "mute", "speed", "aid", "sid", "secondary-sid", "sub-delay", "audio-delay", "sub-scale", "sub-pos",
    "sub-color", "sub-bold", "sub-visibility", "time-pos", "video-zoom", "panscan", "hwdec",
];

pub fn set(name: &str, value: &Value) -> Result<(), String> {
    if !PROPS.contains(&name) {
        return Err(format!("propriedade não permitida: {name}"));
    }
    let v = match value {
        Value::Bool(b) => (if *b { "yes" } else { "no" }).to_string(),
        Value::Number(n) => n.to_string(),
        Value::String(s) => s.clone(),
        _ => return Err("valor inválido".into()),
    };
    player()?.set(name, &v)
}

/// Lista de faixas (áudio, legenda, vídeo) lida propriedade por propriedade.
pub fn tracks() -> Result<Value, String> {
    let p = player()?;
    let n: i64 = p.get("track-list/count").and_then(|s| s.parse().ok()).unwrap_or(0);
    let mut out = vec![];
    for i in 0..n {
        let s = |k: &str| p.get(&format!("track-list/{i}/{k}"));
        let b = |k: &str| s(k).map(|v| v == "yes").unwrap_or(false);
        out.push(json!({
            "id": s("id").and_then(|v| v.parse::<i64>().ok()).unwrap_or(0),
            "type": s("type"), "lang": s("lang"), "title": s("title"), "codec": s("codec"),
            "selected": b("selected"), "external": b("external"), "forced": b("forced"), "default": b("default"),
            "channels": s("demux-channel-count").and_then(|v| v.parse::<i64>().ok()),
        }));
    }
    Ok(Value::Array(out))
}
