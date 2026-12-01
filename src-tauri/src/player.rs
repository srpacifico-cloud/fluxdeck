//! Controla o mpv: lança com IPC, observa tempo/duração e avisa a UI (retomar, marcar como visto, binge).
use std::{process::Stdio, time::Duration};

use serde_json::{json, Value};
use tauri::{AppHandle, Emitter};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    net::UnixStream,
    process::Command,
};

use crate::settings::Settings;

pub struct PlayRequest {
    pub url: String,
    pub title: String,
    pub start: f64,
    pub subtitles: Vec<String>,
    pub key: String, // identifica o item (library id / video id) para a UI
    pub headers: Vec<String>,
}

/// Códigos que o mpv deve aceitar para cada idioma escolhido (o mpv compara com a tag da faixa).
fn mpv_langs(code: &str) -> String {
    match code {
        "por" => "por,pob,pt-BR,pt".into(),
        "spa" => "spa,es,lat".into(),
        "fra" => "fra,fre,fr".into(),
        "deu" => "deu,ger,de".into(),
        "zho" => "zho,chi,zh".into(),
        "nld" => "nld,dut,nl".into(),
        "ces" => "ces,cze,cs".into(),
        "ell" => "ell,gre,el".into(),
        "ron" => "ron,rum,ro".into(),
        other => other.into(),
    }
}

/// Opções do mpv que carregam script, arquivo de comandos ou abrem canal de controle: executam código,
/// então não passam pelo campo "argumentos extras" (que um addon ou página comprometida poderia preencher).
const BLOCKED_MPV_OPTS: &[&str] = &[
    "script", "scripts", "script-opts", "load-scripts", "include", "input-conf", "input-commands", "input-ipc-server", "input-ipc-client", "input-file",
    "use-filedir-conf", "config", "config-dir", "ytdl-raw-options", "ytdl-format", "ytdl", "js-memory-limit", "lavfi-complex", "log-file", "write-filename-in-watch-later-config",
    "cover-art-files", "input-test", "input-media-keys", "player-operation-mode", "profile", "watch-later-directory", "icc-cache-dir", "gpu-shader-cache-dir", "vf-add", "af-add",
];

pub fn safe_extra_args(raw: &str) -> Vec<String> {
    raw.split_whitespace()
        .filter(|a| {
            let Some(opt) = a.strip_prefix("--") else { return false }; // só opções; nada de arquivo/URL solto
            let name = opt.split('=').next().unwrap_or("").trim_start_matches("no-");
            !name.is_empty() && !BLOCKED_MPV_OPTS.contains(&name) && !name.starts_with("script") && !name.starts_with("input-")
        })
        .map(String::from)
        .collect()
}

fn build_args(s: &Settings, r: &PlayRequest, sock: &std::path::Path) -> Vec<String> {
    let mut a = vec![
        format!("--input-ipc-server={}", sock.display()),
        format!("--hwdec={}", s.hwdec),
        format!("--force-media-title={}", r.title),
        "--force-window=immediate".into(),
        "--cache=yes".into(),
        "--demuxer-max-bytes=256MiB".into(),
        "--demuxer-readahead-secs=120".into(),
        "--keep-open=no".into(),
        format!("--sub-scale={}", s.subtitle_size as f64 / 100.0),
        format!("--sub-color={}", s.subtitle_color),
        format!("--sub-bold={}", if s.subtitle_bold { "yes" } else { "no" }),
    ];
    if !s.audio_lang.is_empty() {
        a.push(format!("--alang={}", mpv_langs(&s.audio_lang)));
    }
    if s.subtitle_lang == "off" {
        a.push("--sid=no".into());
    } else if !s.subtitle_lang.is_empty() {
        a.push(format!("--slang={}", mpv_langs(&s.subtitle_lang)));
    }
    if s.fullscreen {
        a.push("--fullscreen".into());
    }
    if r.start > 5.0 {
        a.push(format!("--start={}", r.start));
    }
    for sub in &r.subtitles {
        a.push(format!("--sub-file={sub}"));
    }
    // um --http-header-fields-append por cabeçalho (sem escapes; o formato "%tamanho%valor" não é aceito pelo mpv)
    for h in &r.headers {
        a.push(format!("--http-header-fields-append={h}"));
    }
    a.extend(safe_extra_args(&s.mpv_extra_args));
    a.push(r.url.clone());
    a
}

pub async fn run(app: AppHandle, settings: Settings, req: PlayRequest) -> anyhow::Result<()> {
    let sock = std::env::temp_dir().join(format!("tp-mpv-{}.sock", std::process::id()));
    let _ = std::fs::remove_file(&sock);
    let mut child = Command::new("mpv")
        .args(build_args(&settings, &req, &sock))
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| anyhow::anyhow!("não consegui iniciar o mpv (instalado?): {e}"))?;

    // espera o socket do IPC
    let mut stream = None;
    for _ in 0..50 {
        if let Ok(s) = UnixStream::connect(&sock).await {
            stream = Some(s);
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }

    let (mut time, mut duration, mut eof) = (0.0_f64, 0.0_f64, false);
    if let Some(stream) = stream {
        let (rd, mut wr) = stream.into_split();
        for (i, p) in ["time-pos", "duration", "pause"].iter().enumerate() {
            let cmd = json!({"command": ["observe_property", i + 1, p]});
            wr.write_all(format!("{cmd}\n").as_bytes()).await?;
        }
        let mut lines = BufReader::new(rd).lines();
        let mut last_emit = std::time::Instant::now();
        while let Ok(Some(line)) = lines.next_line().await {
            let Ok(v) = serde_json::from_str::<Value>(&line) else { continue };
            match v["event"].as_str() {
                Some("property-change") => match v["name"].as_str() {
                    Some("time-pos") => time = v["data"].as_f64().unwrap_or(time),
                    Some("duration") => duration = v["data"].as_f64().unwrap_or(duration),
                    _ => {}
                },
                Some("end-file") if v["reason"] == "eof" => eof = true,
                _ => {}
            }
            if last_emit.elapsed() >= Duration::from_secs(2) && duration > 0.0 {
                last_emit = std::time::Instant::now();
                let _ = app.emit("player-progress", json!({"key": req.key, "time": time, "duration": duration}));
            }
        }
    }
    let _ = child.wait().await;
    let _ = std::fs::remove_file(&sock);
    let ended = eof || (duration > 0.0 && time >= duration - 30.0);
    let _ = app.emit(
        "player-closed",
        json!({"key": req.key, "time": time, "duration": duration, "ended": ended}),
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::safe_extra_args;

    #[test]
    fn extra_args_block_code_execution_options() {
        let got = safe_extra_args("--script=/tmp/x.lua --input-ipc-server=/tmp/s --no-script --scripts=a --include=/tmp/c.conf --cache-secs=30 --sub-gauss=0.5 /etc/passwd");
        assert_eq!(got, vec!["--cache-secs=30", "--sub-gauss=0.5"]);
    }
}
