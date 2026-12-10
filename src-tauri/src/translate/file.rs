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

pub(crate) async fn download(url: &str) -> Result<String, String> {
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return Err("endereço de legenda inválido".into());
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
