//! Baixar a legenda, traduzir e guardar no cache em disco.
use super::*;

pub(crate) fn cache_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .filter(|_| cfg!(windows))
        .or_else(|| std::env::var_os("XDG_CACHE_HOME"))
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
        .unwrap_or_else(std::env::temp_dir);
    base.join("fluxdeck").join("subs")
}

pub(crate) fn cache_path(url: &str, target: &str) -> PathBuf {
    use sha2::{Digest, Sha256};
    let h: String = Sha256::digest(format!("{url}|{target}").as_bytes()).iter().take(8).map(|b| format!("{b:02x}")).collect();
    cache_dir().join(format!("{h}.{target}.srt"))
}

/// Pasta das legendas extraídas de dentro do vídeo (só ela pode ser lida como origem local).
fn embedded_dir() -> PathBuf {
    cache_dir().join("embedded")
}

fn read_embedded(path: &str) -> Result<String, String> {
    // checagem só pelo texto do caminho (sem `..` e dentro da pasta das legendas extraídas): resolver o caminho no disco
    // falha onde o Windows redireciona a pasta do usuário (apps empacotados), e a UI só recebe caminhos que nós mesmos devolvemos
    let p = std::path::Path::new(path);
    let escapes = p.components().any(|c| matches!(c, std::path::Component::ParentDir));
    if escapes || !p.starts_with(embedded_dir()) || p.extension().and_then(|e| e.to_str()) != Some("srt") {
        return Err("endereço de legenda inválido".into());
    }
    let bytes = std::fs::read(p).map_err(|e| e.to_string())?;
    if bytes.len() > 5 * 1024 * 1024 {
        return Err("legenda grande demais".into());
    }
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// Extrai a faixa de legenda de texto `sub_index` (ordem entre as legendas do arquivo, a partir de 0) para um .srt,
/// com o ffmpeg. `src` é uma URL http(s) (stream do torrent) ou um arquivo local. Num torrent ainda em download o ffmpeg
/// precisa ler o arquivo inteiro (as legendas ficam espalhadas por ele), então pode demorar.
pub async fn extract_embedded(src: &str, sub_index: u32, headers: &[String], cancel: &AtomicBool) -> Result<String, String> {
    use sha2::{Digest, Sha256};
    use std::process::Stdio;
    let is_http = src.starts_with("http://") || src.starts_with("https://");
    if !is_http && !std::path::Path::new(src).is_file() {
        return Err("origem do vídeo inválida".into());
    }
    if headers.iter().any(|h| h.contains('\r') || h.contains('\n')) {
        return Err("cabeçalho inválido".into());
    }
    let h: String = Sha256::digest(format!("{src}|{sub_index}").as_bytes()).iter().take(8).map(|b| format!("{b:02x}")).collect();
    let dir = embedded_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let out = dir.join(format!("{h}.srt"));
    if out.metadata().map(|m| m.len() > 0).unwrap_or(false) {
        return Ok(out.display().to_string());
    }
    let tmp = dir.join(format!("{h}.part.srt"));
    let mut cmd = tokio::process::Command::new("ffmpeg");
    cmd.args(["-hide_banner", "-loglevel", "error", "-y", "-nostdin", "-protocol_whitelist", "file,http,https,tcp,tls,crypto"]);
    if is_http && !headers.is_empty() {
        cmd.arg("-headers").arg(headers.iter().map(|h| format!("{h}\r\n")).collect::<String>());
    }
    cmd.arg("-i").arg(if is_http { src.to_string() } else { format!("file:{src}") });
    cmd.args(["-map", &format!("0:s:{sub_index}"), "-c:s", "srt", "-f", "srt"]).arg(&tmp);
    cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped()).kill_on_drop(true);
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    let mut child = cmd.spawn().map_err(|e| format!("não consegui iniciar o ffmpeg (instalado e no PATH?): {e}"))?;
    let status = loop {
        if cancel.load(Ordering::SeqCst) {
            let _ = child.kill().await;
            let _ = std::fs::remove_file(&tmp);
            return Err("cancelado".into());
        }
        if let Some(s) = child.try_wait().map_err(|e| e.to_string())? {
            break s;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    };
    if !status.success() {
        use tokio::io::AsyncReadExt;
        let mut err = String::new();
        if let Some(mut e) = child.stderr.take() {
            let _ = e.read_to_string(&mut err).await;
        }
        let _ = std::fs::remove_file(&tmp);
        if err.contains("bitmap") {
            return Err("Essa legenda é de imagem (PGS/DVD) e não pode ser traduzida como texto.".into());
        }
        let first = err.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("erro desconhecido");
        return Err(format!("o ffmpeg não conseguiu extrair a legenda: {first}"));
    }
    std::fs::rename(&tmp, &out).map_err(|e| e.to_string())?;
    Ok(out.display().to_string())
}

pub(crate) async fn download(url: &str) -> Result<String, String> {
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return read_embedded(url);
    }
    let r = client().get(url).send().await.map_err(|e| format!("não consegui baixar a legenda ({})", e.without_url()))?;
    if !r.status().is_success() {
        return Err(format!("o servidor da legenda respondeu HTTP {}", r.status().as_u16()));
    }
    let bytes = r.bytes().await.map_err(|e| e.to_string())?;
    if bytes.len() > 5 * 1024 * 1024 {
        return Err("legenda grande demais".into());
    }
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

pub struct Done {
    pub path: String,
    pub cached: bool,
    pub lines: usize,
}

#[allow(clippy::too_many_arguments)] // cada argumento é um dado distinto do pedido; agrupar só mudaria a forma
pub async fn translate_url(
    cfg: &Settings,
    ep: &Endpoints,
    url: &str,
    target: &str,
    title: &str,
    force: bool,
    cancel: &AtomicBool,
    progress: impl FnMut(usize, usize),
) -> Result<Done, String> {
    let out = cache_path(url, target);
    if !force && out.exists() {
        let n = std::fs::read_to_string(&out).map(|s| parse(&s).len()).unwrap_or(0);
        return Ok(Done { path: out.display().to_string(), cached: true, lines: n });
    }
    let raw = download(url).await?;
    let cues = parse(&raw);
    if cues.len() < 5 {
        return Err("Não consegui ler essa legenda (formato não suportado).".into());
    }
    let preps: Vec<Prep> = cues.iter().map(|c| prep(&c.text)).collect();
    let lines: Vec<String> = preps.iter().map(|p| p.text.clone()).collect();
    let translated = translate_lines(cfg, ep, &lines, target, title, cancel, progress).await?;
    let texts: Vec<String> = translated.iter().zip(&preps).map(|(t, p)| post(t, p)).collect();
    std::fs::create_dir_all(cache_dir()).map_err(|e| e.to_string())?;
    let tmp = out.with_extension("srt.tmp");
    std::fs::write(&tmp, to_srt(&cues, &texts)).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &out).map_err(|e| e.to_string())?;
    Ok(Done { path: out.display().to_string(), cached: false, lines: cues.len() })
}
