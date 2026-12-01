//! Transmissão para Chromecast (CASTV2) e TVs/renderers DLNA (UPnP AVTransport).
//!
//! O librqbit só escuta em 127.0.0.1, então a TV não alcança o stream. Um proxy mínimo na LAN
//! (`0.0.0.0:3031`, ligado só no primeiro uso) repassa o stream com suporte a Range. Para arquivos que
//! os aparelhos não tocam (mkv, hevc…) há `/castx/` que remuxa/transcodifica com ffmpeg para MP4 fragmentado.
use std::{
    collections::HashMap,
    net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket},
    process::Stdio,
    sync::{mpsc, Arc, Mutex, OnceLock},
    time::{Duration, Instant},
};

use axum::{
    body::{Body, Bytes},
    extract::{Path, Query, State},
    http::{header, HeaderMap, HeaderName, HeaderValue, StatusCode},
    response::Response,
    routing::get,
    Router,
};
use futures_util::stream;
use rust_cast::{
    channels::{
        media::{Media, StreamType},
        receiver::CastDeviceApp,
    },
    CastDevice,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::{io::AsyncReadExt, process::Command};

pub const PROXY_PORT: u16 = 3031; // proxy da LAN

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Device {
    pub id: String,
    pub name: String,
    pub kind: String, // "chromecast" | "dlna"
    pub host: String,
    pub port: u16,
    pub control_url: Option<String>,
}

/* ------------------------------ proxy da LAN ------------------------------ */

/// Estado do proxy: senha do librqbit (loopback), token que a TV precisa apresentar e limite de transcodificações.
#[derive(Clone)]
struct ProxyState {
    auth_header: String,
    upstream_port: u16,
    token: Arc<String>,
    transcodes: Arc<tokio::sync::Semaphore>,
}

static PROXY: OnceLock<String> = OnceLock::new();
const MAX_TRANSCODES: usize = 3;

/// Liga o proxy da LAN (uma vez) e devolve o token que vai na URL entregue ao aparelho (`?t=…`).
pub async fn ensure_proxy(upstream_port: u16, upstream_token: &str) -> anyhow::Result<String> {
    if let Some(t) = PROXY.get() {
        return Ok(t.clone());
    }
    let token = torrent_core::random_token()?;
    let st = ProxyState {
        upstream_port,
        auth_header: torrent_core::basic_auth_header(upstream_token),
        token: Arc::new(token.clone()),
        transcodes: Arc::new(tokio::sync::Semaphore::new(MAX_TRANSCODES)),
    };
    let app = Router::new().route("/cast/{id}/{idx}", get(direct)).route("/castx/{id}/{idx}", get(transcoded)).with_state(st);
    let listener = tokio::net::TcpListener::bind(SocketAddr::from((Ipv4Addr::UNSPECIFIED, PROXY_PORT))).await?;
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    let _ = PROXY.set(token.clone());
    Ok(token)
}

fn authorized(st: &ProxyState, q: &HashMap<String, String>) -> bool {
    // comparação em tempo constante: o token é curto e fica exposto à rede local
    q.get("t").map(|t| t.len() == st.token.len() && t.bytes().zip(st.token.bytes()).fold(0u8, |a, (x, y)| a | (x ^ y)) == 0).unwrap_or(false)
}

/// Endereço do librqbit (sem senha: ela vai no cabeçalho `Authorization`, em `st.auth_header`).
fn upstream(st: &ProxyState, id: usize, idx: usize) -> String {
    format!("http://127.0.0.1:{}/torrents/{id}/stream/{idx}", st.upstream_port)
}

async fn direct(
    State(st): State<ProxyState>,
    Path((id, idx)): Path<(usize, usize)>,
    Query(q): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> Result<Response, StatusCode> {
    if !authorized(&st, &q) {
        return Err(StatusCode::FORBIDDEN);
    }
    let client = reqwest::Client::new();
    let mut req = client.get(upstream(&st, id, idx)).header(header::AUTHORIZATION, st.auth_header.trim_start_matches("Authorization: "));
    if let Some(r) = headers.get(header::RANGE) {
        req = req.header(header::RANGE, r.clone());
    }
    let up = req.send().await.map_err(|_| StatusCode::BAD_GATEWAY)?;
    let mut res = Response::builder().status(up.status().as_u16());
    for name in [header::CONTENT_TYPE, header::CONTENT_LENGTH, header::CONTENT_RANGE, header::ACCEPT_RANGES] {
        if let Some(v) = up.headers().get(name.as_str()) {
            res = res.header(name, HeaderValue::from_bytes(v.as_bytes()).unwrap());
        }
    }
    res = res.header("transferMode.dlna.org", "Streaming");
    res.body(Body::from_stream(up.bytes_stream())).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
}

/// ffprobe: dá para copiar o vídeo (h264 8-bit) ou precisa recodificar?
async fn can_copy_video(url: &str, auth_header: &str) -> bool {
    let out = Command::new("ffprobe")
        .args(["-v", "error", "-headers", &format!("{auth_header}\r\n"), "-select_streams", "v:0", "-show_entries", "stream=codec_name,pix_fmt", "-of", "csv=p=0", url])
        .output()
        .await;
    match out {
        Ok(o) => {
            let s = String::from_utf8_lossy(&o.stdout);
            s.contains("h264") && (s.contains("yuv420p") && !s.contains("10le"))
        }
        Err(_) => false,
    }
}

async fn transcoded(State(st): State<ProxyState>, Path((id, idx)): Path<(usize, usize)>, Query(q): Query<HashMap<String, String>>) -> Result<Response, StatusCode> {
    if !authorized(&st, &q) {
        return Err(StatusCode::FORBIDDEN);
    }
    // no máximo MAX_TRANSCODES ffmpeg ao mesmo tempo; a vaga só volta quando o aparelho desconecta
    let permit = st.transcodes.clone().try_acquire_owned().map_err(|_| StatusCode::TOO_MANY_REQUESTS)?;
    let url = upstream(&st, id, idx);
    let copy = can_copy_video(&url, &st.auth_header).await;
    let mut cmd = Command::new("ffmpeg");
    cmd.args(["-loglevel", "error", "-headers", &format!("{}\r\n", st.auth_header), "-i", &url, "-map", "0:v:0", "-map", "0:a:0?"]);
    if copy {
        cmd.args(["-c:v", "copy"]);
    } else {
        cmd.args(["-c:v", "libx264", "-preset", "veryfast", "-tune", "zerolatency", "-pix_fmt", "yuv420p", "-crf", "23"]);
    }
    cmd.args(["-c:a", "aac", "-ac", "2", "-b:a", "192k", "-f", "mp4", "-movflags", "frag_keyframe+empty_moov+default_base_moof", "pipe:1"])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    let mut child = cmd.spawn().map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let mut out = child.stdout.take().ok_or(StatusCode::INTERNAL_SERVER_ERROR)?;
    let (tx, rx) = tokio::sync::mpsc::channel::<Bytes>(8);
    tokio::spawn(async move {
        let _child = child; // vive enquanto o cliente estiver conectado
        let _permit = permit;
        let mut buf = vec![0u8; 64 * 1024];
        while let Ok(n) = out.read(&mut buf).await {
            if n == 0 || tx.send(Bytes::copy_from_slice(&buf[..n])).await.is_err() {
                break;
            }
        }
    });
    let body = Body::from_stream(stream::unfold(rx, |mut rx| async move {
        rx.recv().await.map(|b| (Ok::<_, std::io::Error>(b), rx))
    }));
    Response::builder()
        .header(header::CONTENT_TYPE, "video/mp4")
        .header(HeaderName::from_static("transfermode.dlna.org"), "Streaming")
        .body(body)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
}

/// IP local usado para chegar até o aparelho (o que a TV vai usar para nos buscar).
pub fn local_ip_for(host: &str, port: u16) -> Option<IpAddr> {
    let s = UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect((host, port)).ok()?;
    s.local_addr().ok().map(|a| a.ip())
}

/* -------------------------------- descoberta -------------------------------- */

pub async fn discover(window: Duration) -> Vec<Device> {
    let (a, b) = tokio::join!(discover_chromecast(window), discover_dlna(window));
    let mut all = a;
    all.extend(b);
    all
}

async fn discover_chromecast(window: Duration) -> Vec<Device> {
    tokio::task::spawn_blocking(move || {
        let mut out: Vec<Device> = vec![];
        let Ok(daemon) = mdns_sd::ServiceDaemon::new() else { return out };
        let Ok(rx) = daemon.browse("_googlecast._tcp.local.") else { return out };
        let end = Instant::now() + window;
        while let Some(left) = end.checked_duration_since(Instant::now()) {
            match rx.recv_timeout(left) {
                Ok(mdns_sd::ServiceEvent::ServiceResolved(info)) => {
                    let ip = info.get_addresses().iter().find(|a| a.is_ipv4()).map(|a| a.to_string());
                    let Some(host) = ip else { continue };
                    let name = info.get_property_val_str("fn").unwrap_or("Chromecast").to_string();
                    let id = info.get_property_val_str("id").unwrap_or(&host).to_string();
                    if !out.iter().any(|d| d.id == id) {
                        out.push(Device { id, name, kind: "chromecast".into(), host, port: info.get_port(), control_url: None });
                    }
                }
                Ok(_) => {}
                Err(_) => break,
            }
        }
        let _ = daemon.shutdown();
        out
    })
    .await
    .unwrap_or_default()
}

async fn discover_dlna(window: Duration) -> Vec<Device> {
    let mut found: Vec<Device> = vec![];
    let Ok(sock) = tokio::net::UdpSocket::bind("0.0.0.0:0").await else { return found };
    let msg = "M-SEARCH * HTTP/1.1\r\nHOST: 239.255.255.250:1900\r\nMAN: \"ssdp:discover\"\r\nMX: 2\r\nST: urn:schemas-upnp-org:service:AVTransport:1\r\n\r\n";
    for _ in 0..2 {
        let _ = sock.send_to(msg.as_bytes(), "239.255.255.250:1900").await;
    }
    let end = Instant::now() + window;
    let mut locations: Vec<String> = vec![];
    let mut buf = [0u8; 2048];
    while let Some(left) = end.checked_duration_since(Instant::now()) {
        match tokio::time::timeout(left, sock.recv_from(&mut buf)).await {
            Ok(Ok((n, _))) => {
                let text = String::from_utf8_lossy(&buf[..n]);
                if let Some(l) = text.lines().find_map(|l| l.to_ascii_lowercase().starts_with("location:").then(|| l[9..].trim().to_string())) {
                    if !locations.contains(&l) {
                        locations.push(l);
                    }
                }
            }
            _ => break,
        }
    }
    let client = reqwest::Client::builder().timeout(Duration::from_secs(3)).build().unwrap();
    for loc in locations {
        let Ok(r) = client.get(&loc).send().await else { continue };
        let Ok(xml) = r.text().await else { continue };
        let Some(name) = tag(&xml, "friendlyName") else { continue };
        let Some(ctrl) = av_transport_control(&xml) else { continue };
        let Ok(u) = reqwest::Url::parse(&loc) else { continue };
        let control_url = u.join(&ctrl).map(|u| u.to_string()).unwrap_or(ctrl);
        let id = tag(&xml, "UDN").unwrap_or_else(|| loc.clone());
        found.push(Device { id, name, kind: "dlna".into(), host: u.host_str().unwrap_or("").into(), port: u.port().unwrap_or(80), control_url: Some(control_url) });
    }
    found
}

fn tag(xml: &str, name: &str) -> Option<String> {
    let (open, close) = (format!("<{name}>"), format!("</{name}>"));
    let s = xml.find(&open)? + open.len();
    let e = xml[s..].find(&close)? + s;
    Some(xml[s..e].trim().to_string())
}

fn av_transport_control(xml: &str) -> Option<String> {
    let i = xml.find("urn:schemas-upnp-org:service:AVTransport")?;
    let rest = &xml[i..];
    let end = rest.find("</service>").unwrap_or(rest.len());
    tag(&rest[..end], "controlURL")
}

/* --------------------------------- controle --------------------------------- */

enum CastCmd {
    Pause,
    Play,
    Seek(f32),
    Stop,
    Status(mpsc::Sender<Value>),
}

enum Session {
    Chromecast(mpsc::Sender<CastCmd>),
    Dlna { control_url: String },
}

/// Aparelho que está recebendo a transmissão (um por vez). Mora no `AppState`.
#[derive(Default)]
pub struct CastState(Mutex<Option<Session>>);

fn didl(title: &str, url: &str, mime: &str) -> String {
    let esc = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;");
    format!(
        "<DIDL-Lite xmlns=\"urn:schemas-upnp-org:metadata-1-0/DIDL-Lite/\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:upnp=\"urn:schemas-upnp-org:metadata-1-0/upnp/\">\
<item id=\"0\" parentID=\"-1\" restricted=\"1\"><dc:title>{}</dc:title><upnp:class>object.item.videoItem</upnp:class>\
<res protocolInfo=\"http-get:*:{}:*\">{}</res></item></DIDL-Lite>",
        esc(title), mime, esc(url)
    )
}

async fn soap(control_url: &str, action: &str, args: &str) -> anyhow::Result<String> {
    let body = format!(
        "<?xml version=\"1.0\"?><s:Envelope xmlns:s=\"http://schemas.xmlsoap.org/soap/envelope/\" s:encodingStyle=\"http://schemas.xmlsoap.org/soap/encoding/\"><s:Body><u:{action} xmlns:u=\"urn:schemas-upnp-org:service:AVTransport:1\"><InstanceID>0</InstanceID>{args}</u:{action}></s:Body></s:Envelope>"
    );
    let r = reqwest::Client::builder()
        .timeout(Duration::from_secs(8))
        .build()?
        .post(control_url)
        .header("Content-Type", "text/xml; charset=\"utf-8\"")
        .header("SOAPACTION", format!("\"urn:schemas-upnp-org:service:AVTransport:1#{action}\""))
        .body(body)
        .send()
        .await?;
    let ok = r.status().is_success();
    let text = r.text().await?;
    if !ok {
        anyhow::bail!("{action} falhou: {}", tag(&text, "errorDescription").unwrap_or(text));
    }
    Ok(text)
}

fn hms(secs: f64) -> String {
    let s = secs.max(0.0) as u64;
    format!("{:02}:{:02}:{:02}", s / 3600, (s / 60) % 60, s % 60)
}
fn parse_hms(s: &str) -> f64 {
    s.split(':').filter_map(|p| p.split('.').next()?.parse::<f64>().ok()).fold(0.0, |a, p| a * 60.0 + p)
}

pub async fn start(cs: &CastState, device: Device, media_url: String, title: String, mime: String) -> anyhow::Result<()> {
    stop(cs).await;
    match device.kind.as_str() {
        "dlna" => {
            let ctrl = device.control_url.clone().ok_or_else(|| anyhow::anyhow!("aparelho sem controlURL"))?;
            soap(&ctrl, "SetAVTransportURI", &format!(
                "<CurrentURI>{}</CurrentURI><CurrentURIMetaData>{}</CurrentURIMetaData>",
                media_url.replace('&', "&amp;"),
                didl(&title, &media_url, &mime).replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
            ))
            .await?;
            soap(&ctrl, "Play", "<Speed>1</Speed>").await?;
            *cs.0.lock().unwrap() = Some(Session::Dlna { control_url: ctrl });
        }
        _ => {
            let (tx, rx) = mpsc::channel::<CastCmd>();
            let (ready_tx, ready_rx) = mpsc::channel::<Result<(), String>>();
            let (host, port) = (device.host.clone(), device.port);
            std::thread::spawn(move || chromecast_thread(host, port, media_url, title, mime, rx, ready_tx));
            tokio::task::spawn_blocking(move || ready_rx.recv_timeout(Duration::from_secs(20)))
                .await?
                .map_err(|_| anyhow::anyhow!("Chromecast não respondeu"))?
                .map_err(|e| anyhow::anyhow!(e))?;
            *cs.0.lock().unwrap() = Some(Session::Chromecast(tx));
        }
    }
    Ok(())
}

fn chromecast_thread(host: String, port: u16, url: String, title: String, mime: String, rx: mpsc::Receiver<CastCmd>, ready: mpsc::Sender<Result<(), String>>) {
    let run = || -> Result<(), String> {
        let dev = CastDevice::connect_without_host_verification(host, port).map_err(|e| e.to_string())?;
        dev.connection.connect("receiver-0").map_err(|e| e.to_string())?;
        let app = dev.receiver.launch_app(&CastDeviceApp::DefaultMediaReceiver).map_err(|e| e.to_string())?;
        dev.connection.connect(app.transport_id.as_str()).map_err(|e| e.to_string())?;
        let _ = title;
        let status = dev
            .media
            .load(
                app.transport_id.as_str(),
                app.session_id.as_str(),
                &Media { content_id: url, stream_type: StreamType::Buffered, content_type: mime, metadata: None, duration: None },
            )
            .map_err(|e| e.to_string())?;
        let mut msid = status.entries.first().map(|e| e.media_session_id).unwrap_or(1);
        let _ = ready.send(Ok(()));
        let transport = app.transport_id.clone();
        loop {
            match rx.recv_timeout(Duration::from_secs(4)) {
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    if dev.heartbeat.ping().is_err() {
                        break;
                    }
                }
                Err(_) => break,
                Ok(CastCmd::Pause) => { let _ = dev.media.pause(transport.as_str(), msid); }
                Ok(CastCmd::Play) => { let _ = dev.media.play(transport.as_str(), msid); }
                Ok(CastCmd::Seek(t)) => { let _ = dev.media.seek(transport.as_str(), msid, Some(t), None); }
                Ok(CastCmd::Stop) => {
                    let _ = dev.media.stop(transport.as_str(), msid);
                    let _ = dev.receiver.stop_app(app.session_id.as_str());
                    break;
                }
                Ok(CastCmd::Status(reply)) => {
                    let v = match dev.media.get_status(transport.as_str(), Some(msid)) {
                        Ok(s) => match s.entries.first() {
                            Some(e) => {
                                msid = e.media_session_id;
                                json!({"state": format!("{:?}", e.player_state), "time": e.current_time, "duration": e.media.as_ref().and_then(|m| m.duration)})
                            }
                            None => json!({"state": "Idle"}),
                        },
                        Err(_) => json!({"state": "Error"}),
                    };
                    let _ = reply.send(v);
                }
            }
        }
        Ok(())
    };
    if let Err(e) = run() {
        let _ = ready.send(Err(e));
    }
}

pub async fn control(cs: &CastState, action: &str, value: Option<f64>) -> anyhow::Result<Value> {
    enum Target { Cc(mpsc::Sender<CastCmd>), Dlna(String) }
    let target = match cs.0.lock().unwrap().as_ref() {
        Some(Session::Chromecast(tx)) => Target::Cc(tx.clone()),
        Some(Session::Dlna { control_url }) => Target::Dlna(control_url.clone()),
        None => anyhow::bail!("nenhuma transmissão ativa"),
    };
    match target {
        Target::Cc(tx) => match action {
            "pause" => { tx.send(CastCmd::Pause)?; Ok(Value::Null) }
            "play" => { tx.send(CastCmd::Play)?; Ok(Value::Null) }
            "seek" => { tx.send(CastCmd::Seek(value.unwrap_or(0.0) as f32))?; Ok(Value::Null) }
            "status" => {
                let (rtx, rrx) = mpsc::channel();
                tx.send(CastCmd::Status(rtx))?;
                Ok(tokio::task::spawn_blocking(move || rrx.recv_timeout(Duration::from_secs(5)).unwrap_or(Value::Null)).await?)
            }
            _ => anyhow::bail!("ação desconhecida"),
        },
        Target::Dlna(c) => match action {
            "pause" => { soap(&c, "Pause", "").await?; Ok(Value::Null) }
            "play" => { soap(&c, "Play", "<Speed>1</Speed>").await?; Ok(Value::Null) }
            "seek" => { soap(&c, "Seek", &format!("<Unit>REL_TIME</Unit><Target>{}</Target>", hms(value.unwrap_or(0.0)))).await?; Ok(Value::Null) }
            "status" => {
                let x = soap(&c, "GetPositionInfo", "").await?;
                let state = soap(&c, "GetTransportInfo", "").await.ok().and_then(|t| tag(&t, "CurrentTransportState")).unwrap_or_default();
                Ok(json!({"state": state, "time": tag(&x, "RelTime").map(|t| parse_hms(&t)), "duration": tag(&x, "TrackDuration").map(|t| parse_hms(&t))}))
            }
            _ => anyhow::bail!("ação desconhecida"),
        },
    }
}

pub async fn stop(cs: &CastState) {
    let s = cs.0.lock().unwrap().take();
    match s {
        Some(Session::Chromecast(tx)) => { let _ = tx.send(CastCmd::Stop); }
        Some(Session::Dlna { control_url }) => { let _ = soap(&control_url, "Stop", "").await; }
        None => {}
    }
}
