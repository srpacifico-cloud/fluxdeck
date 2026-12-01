//! Tradução de legendas: baixa uma legenda (SRT/VTT), traduz o texto mantendo os tempos e grava um .srt novo.
//! Motores: Google (sem chave), DeepL, e APIs de IA (Claude, Gemini, GPT, DeepSeek).
//! As chaves ficam só no settings.json do usuário e nunca são registradas em log nem em mensagens de erro.
use std::{
    path::PathBuf,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

use serde_json::{json, Value};

use crate::settings::Settings;

/* ------------------------------ endereços (trocáveis nos testes) ------------------------------ */

#[derive(Clone)]
pub struct Endpoints {
    pub google: String,
    pub deepl_free: String,
    pub deepl_pro: String,
    pub anthropic: String,
    pub openai: String,
    pub deepseek: String,
    pub gemini: String,
    pub ollama: String,
}

impl Default for Endpoints {
    fn default() -> Self {
        Self {
            google: "https://translate.googleapis.com".into(),
            deepl_free: "https://api-free.deepl.com".into(),
            deepl_pro: "https://api.deepl.com".into(),
            anthropic: "https://api.anthropic.com".into(),
            openai: "https://api.openai.com".into(),
            deepseek: "https://api.deepseek.com".into(),
            gemini: "https://generativelanguage.googleapis.com".into(),
            ollama: "http://localhost:11434".into(),
        }
    }
}

impl Endpoints {
    /// Endereços padrão, com o do Ollama vindo das configurações do usuário.
    pub fn from_settings(cfg: &Settings) -> Self {
        let url = cfg.ai_url_ollama.trim().trim_end_matches('/');
        Self { ollama: if url.is_empty() { Self::default().ollama } else { url.to_string() }, ..Self::default() }
    }
}

pub static CANCEL: AtomicBool = AtomicBool::new(false);

/* ------------------------------ legendas: leitura e escrita ------------------------------ */

#[derive(Clone, Debug, PartialEq)]
pub struct Cue {
    pub start: String,
    pub end: String,
    pub text: String,
}

fn fix_ms(s: &str) -> String {
    let (sec, ms) = s.split_once(',').unwrap_or((s, "0"));
    format!("{:0>2},{:0<3}", sec, &ms[..ms.len().min(3)])
}

fn norm_time(t: &str) -> String {
    let t = t.replace('.', ",");
    let p: Vec<&str> = t.split(':').collect();
    match p.len() {
        3 => format!("{:0>2}:{:0>2}:{}", p[0], p[1], fix_ms(p[2])),
        2 => format!("00:{:0>2}:{}", p[0], fix_ms(p[1])),
        _ => String::new(),
    }
}

/// Lê SRT ou WebVTT. Blocos sem "-->" (cabeçalho WEBVTT, NOTE, STYLE) são ignorados.
pub fn parse(raw: &str) -> Vec<Cue> {
    let raw = raw.trim_start_matches('\u{feff}').replace("\r\n", "\n").replace('\r', "\n");
    let mut cues = vec![];
    for block in raw.split("\n\n") {
        let lines: Vec<&str> = block.lines().collect();
        let Some(ti) = lines.iter().position(|l| l.contains("-->")) else { continue };
        let Some((s, rest)) = lines[ti].split_once("-->") else { continue };
        let start = norm_time(s.trim());
        let end = norm_time(rest.split_whitespace().next().unwrap_or(""));
        if start.is_empty() || end.is_empty() {
            continue;
        }
        let text = lines[ti + 1..].join("\n").trim().to_string();
        if !text.is_empty() {
            cues.push(Cue { start, end, text });
        }
    }
    cues
}

pub fn to_srt(cues: &[Cue], texts: &[String]) -> String {
    let mut out = String::new();
    for (i, (c, t)) in cues.iter().zip(texts).enumerate() {
        out.push_str(&format!("{}\n{} --> {}\n{}\n\n", i + 1, c.start, c.end, t));
    }
    out
}

/// Texto "limpo" para traduzir: sem tags, numa linha só; guarda o que precisa voltar depois.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Prep {
    pub text: String,
    pub italic: bool,
    pub dialog: bool,
    pub an: String,
}

pub fn prep(text: &str) -> Prep {
    let t = text.trim();
    let an = if t.starts_with("{\\an") { t.split('}').next().map(|x| format!("{x}}}")).unwrap_or_default() } else { String::new() };
    let lines: Vec<&str> = t.lines().collect();
    let dialog = lines.len() >= 2 && lines.iter().all(|l| l.trim_start_matches(|c| c == '<' || c == 'i' || c == '>' || c == ' ').starts_with('-'));
    let italic = t.starts_with("<i>") && t.trim_end().ends_with("</i>");
    let (mut out, mut depth_tag, mut depth_brace) = (String::new(), 0u32, 0u32);
    for ch in t.chars() {
        match ch {
            '<' => depth_tag += 1,
            '>' if depth_tag > 0 => depth_tag -= 1,
            '{' => depth_brace += 1,
            '}' if depth_brace > 0 => depth_brace -= 1,
            _ if depth_tag == 0 && depth_brace == 0 => out.push(if ch == '\n' { ' ' } else { ch }),
            _ => {}
        }
    }
    let text = out.split_whitespace().collect::<Vec<_>>().join(" ");
    Prep { text, italic, dialog, an }
}

fn wrap(text: &str, max: usize) -> String {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= max {
        return text.to_string();
    }
    let mid = chars.len() / 2;
    let mut best = None;
    'outer: for d in 0..chars.len() {
        for i in [mid.saturating_sub(d), mid + d] {
            if i > 0 && i < chars.len() && chars[i] == ' ' {
                best = Some(i);
                break 'outer;
            }
        }
    }
    match best {
        Some(i) => format!("{}\n{}", chars[..i].iter().collect::<String>().trim(), chars[i + 1..].iter().collect::<String>().trim()),
        None => text.to_string(),
    }
}

/// Devolve ao texto traduzido a formatação original (itálico, posição, diálogo com travessão) e quebra em até 2 linhas.
pub fn post(translated: &str, p: &Prep) -> String {
    let t = translated.trim();
    let mut s = if p.dialog && t.contains(" - ") {
        let parts: Vec<&str> = t.split(" - ").collect();
        let first = parts[0].trim_start_matches('-').trim();
        std::iter::once(format!("- {first}")).chain(parts[1..].iter().map(|x| format!("- {}", x.trim()))).collect::<Vec<_>>().join("\n")
    } else {
        wrap(t, 42)
    };
    if p.italic {
        s = s.lines().map(|l| format!("<i>{l}</i>")).collect::<Vec<_>>().join("\n");
    }
    format!("{}{}", p.an, s)
}

/* ------------------------------ idiomas ------------------------------ */

fn lang_google(code: &str) -> &str {
    match code {
        "por" => "pt", "eng" => "en", "spa" => "es", "fra" => "fr", "deu" => "de", "ita" => "it", "jpn" => "ja", "kor" => "ko",
        "zho" => "zh-CN", "rus" => "ru", "ara" => "ar", "hin" => "hi", "tur" => "tr", "pol" => "pl", "nld" => "nl", "swe" => "sv",
        "nor" => "no", "dan" => "da", "fin" => "fi", "ces" => "cs", "hun" => "hu", "ell" => "el", "heb" => "iw", "tha" => "th",
        "vie" => "vi", "ind" => "id", "ukr" => "uk", "ron" => "ro", other => other,
    }
}

fn lang_deepl(code: &str) -> Option<&'static str> {
    Some(match code {
        "por" => "PT-BR", "eng" => "EN-US", "spa" => "ES", "fra" => "FR", "deu" => "DE", "ita" => "IT", "jpn" => "JA", "kor" => "KO",
        "zho" => "ZH", "rus" => "RU", "ara" => "AR", "tur" => "TR", "pol" => "PL", "nld" => "NL", "swe" => "SV", "nor" => "NB",
        "dan" => "DA", "fin" => "FI", "ces" => "CS", "hun" => "HU", "ell" => "EL", "ukr" => "UK", "ron" => "RO", "ind" => "ID",
        _ => return None,
    })
}

fn lang_name(code: &str) -> String {
    match code {
        "por" => "Brazilian Portuguese", "eng" => "English", "spa" => "Spanish", "fra" => "French", "deu" => "German", "ita" => "Italian",
        "jpn" => "Japanese", "kor" => "Korean", "zho" => "Simplified Chinese", "rus" => "Russian", "ara" => "Arabic", "hin" => "Hindi",
        "tur" => "Turkish", "pol" => "Polish", "nld" => "Dutch", "swe" => "Swedish", "nor" => "Norwegian", "dan" => "Danish",
        "fin" => "Finnish", "ces" => "Czech", "hun" => "Hungarian", "ell" => "Greek", "heb" => "Hebrew", "tha" => "Thai",
        "vie" => "Vietnamese", "ind" => "Indonesian", "ukr" => "Ukrainian", "ron" => "Romanian",
        other => other,
    }
    .to_string()
}

/* ------------------------------ HTTP com tentativas ------------------------------ */

fn client() -> reqwest::Client {
    reqwest::Client::builder().user_agent("FluxDeck/0.1").timeout(Duration::from_secs(120)).build().unwrap()
}

/// Modelos locais podem demorar bem mais para responder (principalmente sem GPU).
fn client_local() -> reqwest::Client {
    reqwest::Client::builder().user_agent("FluxDeck/0.1").timeout(Duration::from_secs(900)).build().unwrap()
}

fn short(s: &str) -> String {
    s.chars().take(220).collect()
}

/// Envia a requisição, tentando de novo em erros temporários. As mensagens nunca incluem a chave.
async fn call(req: reqwest::RequestBuilder, quem: &str) -> Result<Value, String> {
    let mut wait = 1u64;
    for attempt in 0..4 {
        let r = req.try_clone().ok_or("requisição não repetível")?.send().await.map_err(|e| {
            let dica = if quem == "Ollama" { " Confira se o Ollama está aberto (comando: ollama serve) e o endereço nas Configurações." } else { "" };
            format!("{quem}: sem conexão ({}).{dica}", e.without_url())
        })?;
        let code = r.status().as_u16();
        let text = r.text().await.unwrap_or_default();
        if (200..300).contains(&code) {
            return serde_json::from_str(&text).map_err(|_| format!("{quem}: resposta inesperada"));
        }
        let detail = serde_json::from_str::<Value>(&text)
            .ok()
            .and_then(|v| v["error"]["message"].as_str().or(v["message"].as_str()).or(v["error"].as_str()).map(|s| s.to_string()))
            .unwrap_or_else(|| short(&text));
        match code {
            401 | 403 => return Err(format!("{quem}: chave recusada (HTTP {code}). Confira a chave nas Configurações.")),
            456 => return Err(format!("{quem}: a cota do mês acabou (HTTP 456).")),
            402 => return Err(format!("{quem}: sem saldo/crédito na conta (HTTP 402).")),
            404 => return Err(format!("{quem}: modelo ou endereço não encontrado (HTTP 404). {}", short(&detail))),
            429 | 500 | 502 | 503 | 504 | 529 if attempt < 3 => {
                tokio::time::sleep(Duration::from_secs(wait)).await;
                wait *= 2;
            }
            _ => return Err(format!("{quem}: erro HTTP {code}. {}", short(&detail))),
        }
    }
    Err(format!("{quem}: muitas tentativas sem sucesso"))
}

/* ------------------------------ motores ------------------------------ */

async fn google_batch(ep: &Endpoints, batch: &[String], target: &str) -> Result<Vec<String>, String> {
    async fn one(ep: &Endpoints, q: &str, tl: &str) -> Result<String, String> {
        let v = call(
            client().post(format!("{}/translate_a/single", ep.google)).form(&[("client", "gtx"), ("sl", "auto"), ("tl", tl), ("dt", "t"), ("q", q)]),
            "Google",
        )
        .await?;
        Ok(v[0].as_array().map(|segs| segs.iter().filter_map(|s| s[0].as_str()).collect::<String>()).unwrap_or_default())
    }
    let tl = lang_google(target);
    let joined = one(ep, &batch.join("\n"), tl).await?;
    let lines: Vec<String> = joined.split('\n').map(|s| s.trim().to_string()).collect();
    if lines.len() == batch.len() {
        return Ok(lines);
    }
    // o Google juntou ou separou linhas: traduz uma a uma (mais lento, mas exato)
    let mut out = Vec::with_capacity(batch.len());
    for l in batch {
        out.push(one(ep, l, tl).await?.trim().to_string());
    }
    Ok(out)
}

fn deepl_base<'a>(ep: &'a Endpoints, key: &str) -> &'a str {
    if key.trim().ends_with(":fx") { &ep.deepl_free } else { &ep.deepl_pro }
}

async fn deepl_batch(ep: &Endpoints, key: &str, batch: &[String], target: &str) -> Result<Vec<String>, String> {
    let tl = lang_deepl(target).ok_or("O DeepL não traduz para esse idioma. Escolha outro motor.")?;
    let v = call(
        client()
            .post(format!("{}/v2/translate", deepl_base(ep, key)))
            .header("Authorization", format!("DeepL-Auth-Key {}", key.trim()))
            .json(&json!({ "text": batch, "target_lang": tl, "preserve_formatting": true })),
        "DeepL",
    )
    .await?;
    let out: Vec<String> = v["translations"].as_array().map(|a| a.iter().map(|t| t["text"].as_str().unwrap_or("").trim().to_string()).collect()).unwrap_or_default();
    if out.len() != batch.len() {
        return Err("DeepL: número de linhas diferente do enviado".into());
    }
    Ok(out)
}

fn system_prompt(title: &str, target: &str) -> String {
    format!(
        "You are a professional subtitle translator working on \"{title}\". Translate each numbered line into {}. \
Rules: keep the exact numbering; output exactly one line per input line in the form `N|translation`; never merge, split, skip or reorder lines; \
keep proper names; keep the register and tone of spoken dialogue; keep each line short enough to read as a subtitle; \
if a line starts with \"- \" (a second speaker) keep that dash; do not add notes, comments or code fences.",
        lang_name(target)
    )
}

pub fn parse_numbered(reply: &str, n: usize) -> Vec<Option<String>> {
    let mut out = vec![None; n];
    for line in reply.lines() {
        let l = line.trim().trim_start_matches('`');
        let Some((num, text)) = l.split_once('|') else { continue };
        if let Ok(i) = num.trim().parse::<usize>() {
            if i >= 1 && i <= n {
                out[i - 1] = Some(text.trim().to_string());
            }
        }
    }
    out
}

/// Pergunta ao modelo e devolve o texto da resposta.
async fn ask_ai(ep: &Endpoints, provider: &str, key: &str, model: &str, system: &str, user: &str) -> Result<String, String> {
    let key = key.trim();
    match provider {
        "claude" => {
            let v = call(
                client()
                    .post(format!("{}/v1/messages", ep.anthropic))
                    .header("x-api-key", key)
                    .header("anthropic-version", "2023-06-01")
                    .json(&json!({ "model": model, "max_tokens": 8192, "system": system, "messages": [{ "role": "user", "content": user }] })),
                "Claude",
            )
            .await?;
            Ok(v["content"].as_array().map(|a| a.iter().filter_map(|b| b["text"].as_str()).collect::<Vec<_>>().join("")).unwrap_or_default())
        }
        "gemini" => {
            let v = call(
                client()
                    .post(format!("{}/v1beta/models/{}:generateContent", ep.gemini, model.trim_start_matches("models/")))
                    .header("x-goog-api-key", key)
                    .json(&json!({ "systemInstruction": { "parts": [{ "text": system }] }, "contents": [{ "role": "user", "parts": [{ "text": user }] }] })),
                "Gemini",
            )
            .await?;
            Ok(v["candidates"][0]["content"]["parts"].as_array().map(|a| a.iter().filter_map(|b| b["text"].as_str()).collect::<Vec<_>>().join("")).unwrap_or_default())
        }
        "gpt" | "deepseek" => {
            let (base, quem) = if provider == "gpt" { (&ep.openai, "GPT") } else { (&ep.deepseek, "DeepSeek") };
            let path = if provider == "gpt" { "/v1/chat/completions" } else { "/chat/completions" };
            let v = call(
                client()
                    .post(format!("{base}{path}"))
                    .bearer_auth(key)
                    .json(&json!({ "model": model, "messages": [{ "role": "system", "content": system }, { "role": "user", "content": user }] })),
                quem,
            )
            .await?;
            Ok(v["choices"][0]["message"]["content"].as_str().unwrap_or("").to_string())
        }
        "ollama" => {
            let v = call(
                client_local().post(format!("{}/api/chat", ep.ollama)).json(&json!({
                    "model": model, "stream": false, "keep_alive": "10m", "options": { "temperature": 0.2 },
                    "messages": [{ "role": "system", "content": system }, { "role": "user", "content": user }]
                })),
                "Ollama",
            )
            .await?;
            Ok(strip_think(v["message"]["content"].as_str().unwrap_or("")))
        }
        _ => Err("provedor de IA desconhecido".into()),
    }
}

/// Modelos de raciocínio (ex.: qwen3) às vezes devolvem `<think>…</think>` antes da resposta.
pub fn strip_think(s: &str) -> String {
    let mut out = s.to_string();
    while let (Some(a), Some(b)) = (out.find("<think>"), out.find("</think>")) {
        if b < a { break; }
        out.replace_range(a..b + "</think>".len(), "");
    }
    out.trim().to_string()
}

fn ai_cfg(cfg: &Settings) -> (String, String, String) {
    let p = cfg.ai_provider.as_str();
    let (key, model) = match p {
        "claude" => (&cfg.ai_key_claude, &cfg.ai_model_claude),
        "gemini" => (&cfg.ai_key_gemini, &cfg.ai_model_gemini),
        "gpt" => (&cfg.ai_key_gpt, &cfg.ai_model_gpt),
        "ollama" => (&cfg.ai_url_ollama, &cfg.ai_model_ollama), // sem chave; o primeiro campo aqui é só um valor de preenchimento
        _ => (&cfg.ai_key_deepseek, &cfg.ai_model_deepseek),
    };
    (p.to_string(), key.trim().to_string(), model.trim().to_string())
}

async fn ai_batch(ep: &Endpoints, cfg: &Settings, batch: &[String], target: &str, title: &str) -> Result<Vec<String>, String> {
    let (prov, key, model) = ai_cfg(cfg);
    if prov != "ollama" && key.is_empty() {
        return Err("Cadastre a chave da API de IA nas Configurações.".into());
    }
    if model.is_empty() {
        return Err(if prov == "ollama" {
            "Escolha o modelo do Ollama nas Configurações (use “Atualizar lista”). Se a lista vier vazia, baixe um modelo com: ollama pull <modelo>".into()
        } else {
            "Escolha o modelo da IA nas Configurações (use “Atualizar lista”).".into()
        });
    }
    let sys = system_prompt(title, target);
    let user = batch.iter().enumerate().map(|(i, t)| format!("{}|{}", i + 1, t)).collect::<Vec<_>>().join("\n");
    let reply = ask_ai(ep, &prov, &key, &model, &sys, &user).await?;
    let mut got = parse_numbered(&reply, batch.len());
    // linhas que a IA pulou: pede de novo só elas, uma vez
    let missing: Vec<usize> = got.iter().enumerate().filter(|(_, g)| g.is_none()).map(|(i, _)| i).collect();
    if !missing.is_empty() && missing.len() < batch.len() {
        let again = missing.iter().enumerate().map(|(k, &i)| format!("{}|{}", k + 1, batch[i])).collect::<Vec<_>>().join("\n");
        if let Ok(r2) = ask_ai(ep, &prov, &key, &model, &sys, &again).await {
            for (k, g) in parse_numbered(&r2, missing.len()).into_iter().enumerate() {
                if g.is_some() {
                    got[missing[k]] = g;
                }
            }
        }
    }
    if got.iter().filter(|g| g.is_none()).count() * 5 > batch.len() {
        return Err("A IA não devolveu as linhas no formato pedido. Tente outro modelo.".into());
    }
    Ok(got.into_iter().enumerate().map(|(i, g)| g.unwrap_or_else(|| batch[i].clone())).collect())
}

/// Traduz uma lista de textos com o motor escolhido. Linhas sem letras (notas musicais, etc.) passam direto.
pub async fn translate_lines(
    cfg: &Settings,
    ep: &Endpoints,
    lines: &[String],
    target: &str,
    title: &str,
    mut progress: impl FnMut(usize, usize),
) -> Result<Vec<String>, String> {
    let engine = cfg.translate_engine.as_str();
    let size = match engine {
        "google" => 40,
        "deepl" => 50,
        "ai" if cfg.ai_provider == "ollama" => 30, // contexto padrão do Ollama é curto: lotes pequenos evitam corte
        "ai" => 90,
        _ => return Err("Escolha um motor de tradução nas Configurações.".into()),
    };
    if engine == "deepl" && cfg.deepl_key.trim().is_empty() {
        return Err("Cadastre a chave do DeepL nas Configurações.".into());
    }
    let todo: Vec<usize> = (0..lines.len()).filter(|&i| lines[i].chars().any(|c| c.is_alphabetic())).collect();
    let mut out: Vec<String> = lines.to_vec();
    let mut done = 0usize;
    for chunk in todo.chunks(size) {
        if CANCEL.load(Ordering::SeqCst) {
            return Err("Tradução cancelada.".into());
        }
        let batch: Vec<String> = chunk.iter().map(|&i| lines[i].clone()).collect();
        let res = match engine {
            "google" => google_batch(ep, &batch, target).await?,
            "deepl" => deepl_batch(ep, &cfg.deepl_key, &batch, target).await?,
            _ => ai_batch(ep, cfg, &batch, target, title).await?,
        };
        for (k, &i) in chunk.iter().enumerate() {
            out[i] = res[k].clone();
        }
        done += chunk.len();
        progress(done, todo.len());
    }
    Ok(out)
}

/* ------------------------------ arquivo: baixar, traduzir, guardar ------------------------------ */

fn cache_dir() -> PathBuf {
    let base = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
        .unwrap_or_else(std::env::temp_dir);
    base.join("fluxdeck").join("subs")
}

fn cache_path(url: &str, target: &str) -> PathBuf {
    use sha2::{Digest, Sha256};
    let h: String = Sha256::digest(format!("{url}|{target}").as_bytes()).iter().take(8).map(|b| format!("{b:02x}")).collect();
    cache_dir().join(format!("{h}.{target}.srt"))
}

async fn download(url: &str) -> Result<String, String> {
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

pub async fn translate_url(
    cfg: &Settings,
    ep: &Endpoints,
    url: &str,
    target: &str,
    title: &str,
    force: bool,
    progress: impl FnMut(usize, usize),
) -> Result<Done, String> {
    let out = cache_path(url, target);
    if !force && out.exists() {
        let n = std::fs::read_to_string(&out).map(|s| parse(&s).len()).unwrap_or(0);
        return Ok(Done { path: out.display().to_string(), cached: true, lines: n });
    }
    CANCEL.store(false, Ordering::SeqCst);
    let raw = download(url).await?;
    let cues = parse(&raw);
    if cues.len() < 5 {
        return Err("Não consegui ler essa legenda (formato não suportado).".into());
    }
    let preps: Vec<Prep> = cues.iter().map(|c| prep(&c.text)).collect();
    let lines: Vec<String> = preps.iter().map(|p| p.text.clone()).collect();
    let translated = translate_lines(cfg, ep, &lines, target, title, progress).await?;
    let texts: Vec<String> = translated.iter().zip(&preps).map(|(t, p)| post(t, p)).collect();
    std::fs::create_dir_all(cache_dir()).map_err(|e| e.to_string())?;
    let tmp = out.with_extension("srt.tmp");
    std::fs::write(&tmp, to_srt(&cues, &texts)).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &out).map_err(|e| e.to_string())?;
    Ok(Done { path: out.display().to_string(), cached: false, lines: cues.len() })
}

/* ------------------------------ utilidades das Configurações ------------------------------ */

/// Traduz duas frases de exemplo (para o botão "Testar").
pub async fn test(cfg: &Settings, ep: &Endpoints, target: &str) -> Result<Vec<String>, String> {
    CANCEL.store(false, Ordering::SeqCst);
    let lines = vec!["Hello, how are you? I haven't seen you in ages.".to_string(), "We need to leave before it gets dark.".to_string()];
    translate_lines(cfg, ep, &lines, target, "teste", |_, _| {}).await
}

pub async fn deepl_usage(ep: &Endpoints, key: &str) -> Result<Value, String> {
    if key.trim().is_empty() {
        return Err("Cadastre a chave do DeepL primeiro.".into());
    }
    call(client().get(format!("{}/v2/usage", deepl_base(ep, key))).header("Authorization", format!("DeepL-Auth-Key {}", key.trim())), "DeepL").await
}

/// Lista os modelos que a própria API oferece (assim o app não depende de nomes de modelo fixos).
pub async fn list_models(ep: &Endpoints, provider: &str, key: &str) -> Result<Vec<String>, String> {
    let key = key.trim();
    if key.is_empty() && provider != "ollama" {
        return Err("Cadastre a chave primeiro.".into());
    }
    let mut ids: Vec<String> = match provider {
        "claude" => {
            let v = call(client().get(format!("{}/v1/models?limit=100", ep.anthropic)).header("x-api-key", key).header("anthropic-version", "2023-06-01"), "Claude").await?;
            v["data"].as_array().map(|a| a.iter().filter_map(|m| m["id"].as_str().map(String::from)).collect()).unwrap_or_default()
        }
        "gemini" => {
            let v = call(client().get(format!("{}/v1beta/models?pageSize=200", ep.gemini)).header("x-goog-api-key", key), "Gemini").await?;
            v["models"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter(|m| m["supportedGenerationMethods"].as_array().map(|g| g.iter().any(|x| x == "generateContent")).unwrap_or(true))
                        .filter_map(|m| m["name"].as_str().map(|n| n.trim_start_matches("models/").to_string()))
                        .collect()
                })
                .unwrap_or_default()
        }
        "gpt" => {
            let v = call(client().get(format!("{}/v1/models", ep.openai)).bearer_auth(key), "GPT").await?;
            let bad = ["audio", "realtime", "tts", "image", "embedding", "transcribe", "search", "moderation", "whisper", "dall", "instruct", "codex"];
            v["data"]
                .as_array()
                .map(|a| a.iter().filter_map(|m| m["id"].as_str()).filter(|id| id.starts_with("gpt") && !bad.iter().any(|b| id.contains(b))).map(String::from).collect())
                .unwrap_or_default()
        }
        "deepseek" => {
            let v = call(client().get(format!("{}/models", ep.deepseek)).bearer_auth(key), "DeepSeek").await?;
            v["data"].as_array().map(|a| a.iter().filter_map(|m| m["id"].as_str().map(String::from)).collect()).unwrap_or_default()
        }
        "ollama" => {
            let v = call(client().get(format!("{}/api/tags", ep.ollama)), "Ollama").await?;
            v["models"].as_array().map(|a| a.iter().filter_map(|m| m["name"].as_str().map(String::from)).collect()).unwrap_or_default()
        }
        _ => return Err("provedor de IA desconhecido".into()),
    };
    ids.sort();
    ids.dedup();
    Ok(ids)
}

/* ------------------------------ Ollama: status, baixar modelo, hardware ------------------------------ */

pub static PULL_CANCEL: AtomicBool = AtomicBool::new(false);

/// {running, version, models:[{name,size}]} — nunca falha: se o Ollama não responde, running=false.
pub async fn ollama_status(ep: &Endpoints) -> Value {
    let c = reqwest::Client::builder().timeout(Duration::from_secs(3)).build().unwrap();
    let Ok(r) = c.get(format!("{}/api/version", ep.ollama)).send().await else { return json!({ "running": false, "url": ep.ollama }) };
    let version = r.json::<Value>().await.ok().and_then(|v| v["version"].as_str().map(String::from));
    let models = match c.get(format!("{}/api/tags", ep.ollama)).send().await {
        Ok(r) => r.json::<Value>().await.ok().and_then(|v| v["models"].as_array().cloned()).unwrap_or_default(),
        Err(_) => vec![],
    };
    json!({ "running": true, "url": ep.ollama, "version": version,
            "models": models.iter().map(|m| json!({ "name": m["name"], "size": m["size"] })).collect::<Vec<_>>() })
}

/// Baixa um modelo pelo próprio Ollama (POST /api/pull com resposta em linhas JSON) e reporta o progresso.
pub async fn ollama_pull(ep: &Endpoints, model: &str, mut progress: impl FnMut(&Value)) -> Result<(), String> {
    use futures_util::StreamExt;
    let model = model.trim();
    if model.is_empty() || model.len() > 120 || model.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("nome de modelo inválido".into());
    }
    PULL_CANCEL.store(false, Ordering::SeqCst);
    let c = reqwest::Client::builder().timeout(Duration::from_secs(6 * 3600)).build().unwrap();
    let r = c
        .post(format!("{}/api/pull", ep.ollama))
        .json(&json!({ "model": model, "stream": true }))
        .send()
        .await
        .map_err(|e| format!("Ollama: sem conexão ({}). Confira se ele está aberto (comando: ollama serve).", e.without_url()))?;
    if !r.status().is_success() {
        let t = r.text().await.unwrap_or_default();
        let msg = serde_json::from_str::<Value>(&t).ok().and_then(|v| v["error"].as_str().map(String::from)).unwrap_or_else(|| short(&t));
        return Err(format!("Ollama: {msg}"));
    }
    let mut stream = r.bytes_stream();
    let mut buf = String::new();
    let mut ok = false;
    while let Some(chunk) = stream.next().await {
        if PULL_CANCEL.load(Ordering::SeqCst) {
            return Err("Download cancelado.".into());
        }
        buf.push_str(&String::from_utf8_lossy(&chunk.map_err(|e| e.without_url().to_string())?));
        while let Some(i) = buf.find('\n') {
            let line: String = buf.drain(..=i).collect();
            let Ok(v) = serde_json::from_str::<Value>(line.trim()) else { continue };
            if let Some(e) = v["error"].as_str() {
                return Err(format!("Ollama: {e}"));
            }
            if v["status"] == "success" {
                ok = true;
            }
            progress(&v);
        }
    }
    if ok { Ok(()) } else { Err("O download terminou sem confirmação do Ollama.".into()) }
}

/// Placa de vídeo e memória, para recomendar o tamanho de modelo.
pub fn hw_info() -> Value {
    let gpu = std::process::Command::new("nvidia-smi")
        .args(["--query-gpu=name,memory.total", "--format=csv,noheader,nounits"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).lines().next().unwrap_or("").to_string())
        .and_then(|l| l.split_once(',').map(|(n, m)| (n.trim().to_string(), m.trim().parse::<u64>().unwrap_or(0))));
    let ram_kb = std::fs::read_to_string("/proc/meminfo")
        .ok()
        .and_then(|t| t.lines().find(|l| l.starts_with("MemTotal:")).and_then(|l| l.split_whitespace().nth(1)?.parse::<u64>().ok()))
        .unwrap_or(0);
    json!({ "gpu": gpu.as_ref().map(|g| g.0.clone()), "vramMiB": gpu.as_ref().map(|g| g.1), "ramGiB": ram_kb / 1024 / 1024 })
}

/* ------------------------------ testes ------------------------------ */

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        collections::HashMap,
        io::{Read, Write},
        net::TcpListener,
        sync::{Arc, Mutex},
    };

    #[derive(Clone, Debug)]
    struct Seen {
        path: String,
        headers: HashMap<String, String>,
        body: String,
    }

    /// Servidor HTTP mínimo: devolve `reply(path, body)` e guarda o que recebeu.
    fn mock(reply: impl Fn(&str, &str) -> (u16, String) + Send + 'static) -> (String, Arc<Mutex<Vec<Seen>>>) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = format!("http://{}", l.local_addr().unwrap());
        let seen = Arc::new(Mutex::new(vec![]));
        let s2 = seen.clone();
        std::thread::spawn(move || {
            for stream in l.incoming() {
                let Ok(mut st) = stream else { break };
                let mut buf = Vec::new();
                let mut tmp = [0u8; 4096];
                let (mut head_end, mut clen) = (None, 0usize);
                loop {
                    let n = st.read(&mut tmp).unwrap_or(0);
                    if n == 0 { break; }
                    buf.extend_from_slice(&tmp[..n]);
                    if head_end.is_none() {
                        if let Some(p) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                            head_end = Some(p + 4);
                            let h = String::from_utf8_lossy(&buf[..p]).to_lowercase();
                            clen = h.lines().find_map(|l| l.strip_prefix("content-length:").map(|v| v.trim().parse().unwrap_or(0))).unwrap_or(0);
                        }
                    }
                    if let Some(he) = head_end { if buf.len() >= he + clen { break; } }
                }
                let he = head_end.unwrap_or(buf.len());
                let head = String::from_utf8_lossy(&buf[..he]).to_string();
                let body = String::from_utf8_lossy(&buf[he..]).to_string();
                let mut lines = head.lines();
                let path = lines.next().unwrap_or("").split_whitespace().nth(1).unwrap_or("").to_string();
                let headers = lines.filter_map(|l| l.split_once(':')).map(|(k, v)| (k.trim().to_lowercase(), v.trim().to_string())).collect();
                s2.lock().unwrap().push(Seen { path: path.clone(), headers, body: body.clone() });
                let (code, resp) = reply(&path, &body);
                let _ = write!(st, "HTTP/1.1 {code} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{resp}", resp.len());
            }
        });
        (addr, seen)
    }

    fn ep_all(base: &str) -> Endpoints {
        Endpoints { google: base.into(), deepl_free: base.into(), deepl_pro: base.into(), anthropic: base.into(), openai: base.into(), deepseek: base.into(), gemini: base.into(), ollama: base.into() }
    }

    fn cfg(engine: &str) -> Settings {
        Settings { translate_engine: engine.into(), ..Settings::default() }
    }

    const SRT: &str = "1\n00:00:01,000 --> 00:00:03,000\nHello there.\n\n2\n00:00:04,000 --> 00:00:06,500\n<i>I will see you tomorrow.</i>\n\n3\n00:00:07,000 --> 00:00:09,000\n- Are you ok?\n- Yes.\n\n4\n00:00:10,000 --> 00:00:11,000\n♪\n\n5\n00:00:12,000 --> 00:00:14,000\n{\\an8}Top line\n";

    #[test]
    fn parses_srt_and_vtt() {
        let c = parse(SRT);
        assert_eq!(c.len(), 5);
        assert_eq!(c[1].start, "00:00:04,000");
        assert_eq!(c[2].text, "- Are you ok?\n- Yes.");
        let vtt = "WEBVTT\n\nNOTE x\n\n1\n00:01.500 --> 00:03.000 align:start\nHi\n\n00:00:04.000 --> 00:00:05.000\nBye\n";
        let v = parse(vtt);
        assert_eq!(v.len(), 2);
        assert_eq!((v[0].start.as_str(), v[0].end.as_str()), ("00:00:01,500", "00:00:03,000"));
        assert_eq!(v[1].text, "Bye");
    }

    #[test]
    fn prep_and_post_keep_formatting() {
        let p = prep("<i>I will see you tomorrow.</i>");
        assert!(p.italic && p.text == "I will see you tomorrow.");
        assert_eq!(post("Vejo você amanhã.", &p), "<i>Vejo você amanhã.</i>");
        let d = prep("- Are you ok?\n- Yes.");
        assert!(d.dialog && d.text == "- Are you ok? - Yes.");
        assert_eq!(post("- Você está bem? - Sim.", &d), "- Você está bem?\n- Sim.");
        let a = prep("{\\an8}Top line");
        assert_eq!(a.an, "{\\an8}");
        assert!(post("Linha de cima", &a).starts_with("{\\an8}"));
        let long = post("Esta é uma frase bastante longa que precisa ser quebrada em duas linhas para caber", &Prep::default());
        assert_eq!(long.lines().count(), 2);
        assert!(long.lines().all(|l| l.chars().count() <= 50));
    }

    #[test]
    fn parses_numbered_replies_even_with_noise() {
        let r = parse_numbered("```\n1|Olá\n3 | Três\nruído sem número\n```", 3);
        assert_eq!(r, vec![Some("Olá".into()), None, Some("Três".into())]);
    }

    #[tokio::test]
    async fn deepl_request_shape_and_free_vs_pro_host() {
        let (base, seen) = mock(|_, body| {
            let n = serde_json::from_str::<Value>(body).unwrap()["text"].as_array().unwrap().len();
            (200, json!({ "translations": (0..n).map(|i| json!({ "text": format!("PT{i}") })).collect::<Vec<_>>() }).to_string())
        });
        let mut c = cfg("deepl");
        c.deepl_key = "abc123:fx".into();
        let out = translate_lines(&c, &ep_all(&base), &["Hello".into(), "World".into()], "por", "t", |_, _| {}).await.unwrap();
        assert_eq!(out, vec!["PT0", "PT1"]);
        let s = seen.lock().unwrap()[0].clone();
        assert_eq!(s.path, "/v2/translate");
        assert_eq!(s.headers["authorization"], "DeepL-Auth-Key abc123:fx");
        let b: Value = serde_json::from_str(&s.body).unwrap();
        assert_eq!(b["target_lang"], "PT-BR");
        assert_eq!(b["text"], json!(["Hello", "World"]));
        // hospedagem: chave ":fx" -> free, sem ":fx" -> pro
        let ep = Endpoints::default();
        assert_eq!(deepl_base(&ep, "k:fx"), "https://api-free.deepl.com");
        assert_eq!(deepl_base(&ep, "k"), "https://api.deepl.com");
        // DeepL sem suporte ao idioma
        assert!(translate_lines(&c, &ep_all(&base), &["Hi".into()], "hin", "t", |_, _| {}).await.is_err());
    }

    #[tokio::test]
    async fn deepl_quota_and_bad_key_have_friendly_errors() {
        let (b1, _) = mock(|_, _| (456, "{\"message\":\"Quota Exceeded\"}".into()));
        let mut c = cfg("deepl");
        c.deepl_key = "SEGREDO-1234:fx".into();
        let e = translate_lines(&c, &ep_all(&b1), &["Hi".into()], "por", "t", |_, _| {}).await.unwrap_err();
        assert!(e.contains("cota") && !e.contains("SEGREDO"), "{e}");
        let (b2, _) = mock(|_, _| (403, "{\"message\":\"Forbidden\"}".into()));
        let e = translate_lines(&c, &ep_all(&b2), &["Hi".into()], "por", "t", |_, _| {}).await.unwrap_err();
        assert!(e.contains("chave recusada") && !e.contains("SEGREDO"), "{e}");
    }

    #[tokio::test]
    async fn claude_request_and_parse() {
        let (base, seen) = mock(|_, _| (200, json!({ "content": [{ "type": "text", "text": "1|Olá\n2|Mundo" }] }).to_string()));
        let mut c = cfg("ai");
        c.ai_provider = "claude".into();
        c.ai_key_claude = "sk-ant-X".into();
        c.ai_model_claude = "claude-haiku-5-5".into();
        let out = translate_lines(&c, &ep_all(&base), &["Hello".into(), "World".into()], "por", "Filme", |_, _| {}).await.unwrap();
        assert_eq!(out, vec!["Olá", "Mundo"]);
        let s = seen.lock().unwrap()[0].clone();
        assert_eq!(s.path, "/v1/messages");
        assert_eq!(s.headers["x-api-key"], "sk-ant-X");
        assert_eq!(s.headers["anthropic-version"], "2023-06-01");
        let b: Value = serde_json::from_str(&s.body).unwrap();
        assert_eq!(b["model"], "claude-haiku-5-5");
        assert!(b["system"].as_str().unwrap().contains("Brazilian Portuguese") && b["system"].as_str().unwrap().contains("Filme"));
        assert_eq!(b["messages"][0]["content"], "1|Hello\n2|World");
    }

    #[tokio::test]
    async fn gpt_and_deepseek_use_bearer_and_their_own_paths() {
        for (prov, path, quem_key) in [("gpt", "/v1/chat/completions", "k-gpt"), ("deepseek", "/chat/completions", "k-ds")] {
            let (base, seen) = mock(|_, _| (200, json!({ "choices": [{ "message": { "content": "1|Oi" } }] }).to_string()));
            let mut c = cfg("ai");
            c.ai_provider = prov.into();
            if prov == "gpt" { c.ai_key_gpt = quem_key.into(); c.ai_model_gpt = "m-gpt".into(); } else { c.ai_key_deepseek = quem_key.into(); c.ai_model_deepseek = "m-ds".into(); }
            let out = translate_lines(&c, &ep_all(&base), &["Hi".into()], "por", "t", |_, _| {}).await.unwrap();
            assert_eq!(out, vec!["Oi"]);
            let s = seen.lock().unwrap()[0].clone();
            assert_eq!(s.path, path);
            assert_eq!(s.headers["authorization"], format!("Bearer {quem_key}"));
            let b: Value = serde_json::from_str(&s.body).unwrap();
            assert_eq!(b["model"], if prov == "gpt" { "m-gpt" } else { "m-ds" });
            assert_eq!(b["messages"][0]["role"], "system");
        }
    }

    #[tokio::test]
    async fn ollama_needs_no_key_uses_chat_endpoint_and_small_batches() {
        let (base, seen) = mock(|p, body| {
            if p == "/api/tags" { return (200, json!({ "models": [{ "name": "qwen-x:7b" }, { "name": "gemma-y:12b" }] }).to_string()); }
            let user = serde_json::from_str::<Value>(body).unwrap()["messages"][1]["content"].as_str().unwrap().to_string();
            let out = user.lines().map(|l| { let (n, t) = l.split_once('|').unwrap(); format!("{n}|PT {t}") }).collect::<Vec<_>>().join("\n");
            (200, json!({ "message": { "role": "assistant", "content": out } }).to_string())
        });
        let mut c = cfg("ai");
        c.ai_provider = "ollama".into();
        c.ai_model_ollama = "qwen-x:7b".into(); // sem chave nenhuma
        let lines: Vec<String> = (0..65).map(|i| format!("line {i}")).collect();
        let out = translate_lines(&c, &ep_all(&base), &lines, "por", "Filme", |_, _| {}).await.unwrap();
        assert_eq!(out[0], "PT line 0");
        assert_eq!(out[64], "PT line 64");
        let reqs: Vec<Seen> = seen.lock().unwrap().clone();
        assert_eq!(reqs.len(), 3, "65 linhas em lotes de 30 = 3 pedidos");
        assert_eq!(reqs[0].path, "/api/chat");
        assert!(!reqs[0].headers.contains_key("authorization") && !reqs[0].headers.contains_key("x-api-key"));
        let b: Value = serde_json::from_str(&reqs[0].body).unwrap();
        assert_eq!(b["model"], "qwen-x:7b");
        assert_eq!(b["stream"], false);
        assert_eq!(b["options"]["temperature"], 0.2);
        assert!(b["messages"][0]["content"].as_str().unwrap().contains("Brazilian Portuguese"));
        // lista de modelos vem do /api/tags, sem chave
        assert_eq!(list_models(&ep_all(&base), "ollama", "").await.unwrap(), vec!["gemma-y:12b", "qwen-x:7b"]);
        // sem modelo escolhido -> mensagem que explica o que fazer
        c.ai_model_ollama.clear();
        let e = translate_lines(&c, &ep_all(&base), &["Hi".into()], "por", "t", |_, _| {}).await.unwrap_err();
        assert!(e.contains("ollama pull"), "{e}");
    }

    #[test]
    fn strips_think_blocks() {
        assert_eq!(strip_think("<think>pensando\nmuito</think>\n1|Olá"), "1|Olá");
        assert_eq!(strip_think("1|Sem tags"), "1|Sem tags");
    }

    #[tokio::test]
    async fn ollama_status_and_pull_stream() {
        let (base, seen) = mock(|p, _| {
            match p {
                "/api/version" => (200, json!({ "version": "0.9.9" }).to_string()),
                "/api/tags" => (200, json!({ "models": [{ "name": "gemma3:12b", "size": 8_100_000_000u64 }] }).to_string()),
                "/api/pull" => (200, ["{\"status\":\"pulling manifest\"}", "{\"status\":\"pulling abc\",\"total\":1000,\"completed\":400}", "{\"status\":\"pulling abc\",\"total\":1000,\"completed\":1000}", "{\"status\":\"success\"}"].join("\n") + "\n"),
                _ => (404, "{}".into()),
            }
        });
        let ep = ep_all(&base);
        let st = ollama_status(&ep).await;
        assert_eq!(st["running"], true);
        assert_eq!(st["version"], "0.9.9");
        assert_eq!(st["models"][0]["name"], "gemma3:12b");
        let mut seen_status = vec![];
        ollama_pull(&ep, "gemma3:12b", |v| seen_status.push((v["status"].as_str().unwrap_or("").to_string(), v["completed"].as_u64()))).await.unwrap();
        assert_eq!(seen_status.last().unwrap().0, "success");
        assert!(seen_status.iter().any(|(_, c)| *c == Some(400)));
        let body: Value = serde_json::from_str(&seen.lock().unwrap().iter().find(|s| s.path == "/api/pull").unwrap().body).unwrap();
        assert_eq!(body["model"], "gemma3:12b");
        assert_eq!(body["stream"], true);
        assert!(ollama_pull(&ep, "nome com espaço", |_| {}).await.is_err());
        // desligado -> running=false (não dá erro)
        let off = Endpoints { ollama: "http://127.0.0.1:1".into(), ..Endpoints::default() };
        assert_eq!(ollama_status(&off).await["running"], false);
    }

    #[tokio::test]
    async fn ollama_pull_reports_errors_from_the_server() {
        let (base, _) = mock(|_, _| (200, "{\"error\":\"pull model manifest: file does not exist\"}\n".into()));
        let e = ollama_pull(&ep_all(&base), "nao-existe:1b", |_| {}).await.unwrap_err();
        assert!(e.contains("does not exist"), "{e}");
    }

    #[tokio::test]
    async fn ollama_offline_gives_a_helpful_error() {
        let mut c = cfg("ai");
        c.ai_provider = "ollama".into();
        c.ai_model_ollama = "m".into();
        let ep = Endpoints { ollama: "http://127.0.0.1:1".into(), ..Endpoints::default() }; // porta fechada
        let e = translate_lines(&c, &ep, &["Hi".into()], "por", "t", |_, _| {}).await.unwrap_err();
        assert!(e.contains("ollama serve"), "{e}");
    }

    #[tokio::test]
    async fn gemini_uses_header_key_and_model_in_path() {
        let (base, seen) = mock(|_, _| (200, json!({ "candidates": [{ "content": { "parts": [{ "text": "1|Olá" }] } }] }).to_string()));
        let mut c = cfg("ai");
        c.ai_provider = "gemini".into();
        c.ai_key_gemini = "gk".into();
        c.ai_model_gemini = "models/gemini-x".into();
        let out = translate_lines(&c, &ep_all(&base), &["Hi".into()], "por", "t", |_, _| {}).await.unwrap();
        assert_eq!(out, vec!["Olá"]);
        let s = seen.lock().unwrap()[0].clone();
        assert_eq!(s.path, "/v1beta/models/gemini-x:generateContent");
        assert_eq!(s.headers["x-goog-api-key"], "gk");
        assert!(!s.path.contains("gk"), "a chave não pode ir na URL");
        let b: Value = serde_json::from_str(&s.body).unwrap();
        assert!(b["systemInstruction"]["parts"][0]["text"].as_str().unwrap().contains("Brazilian Portuguese"));
    }

    #[tokio::test]
    async fn ai_retries_only_the_missing_lines() {
        let calls = Arc::new(Mutex::new(0));
        let c2 = calls.clone();
        let (base, seen) = mock(move |_, _| {
            let mut n = c2.lock().unwrap();
            *n += 1;
            if *n == 1 { (200, json!({ "content": [{ "type": "text", "text": "1|Um\n3|Três" }] }).to_string()) } else { (200, json!({ "content": [{ "type": "text", "text": "1|Dois" }] }).to_string()) }
        });
        let mut c = cfg("ai");
        c.ai_provider = "claude".into(); c.ai_key_claude = "k".into(); c.ai_model_claude = "m".into();
        let out = translate_lines(&c, &ep_all(&base), &["One".into(), "Two".into(), "Three".into()], "por", "t", |_, _| {}).await.unwrap();
        assert_eq!(out, vec!["Um", "Dois", "Três"]);
        let second: Value = serde_json::from_str(&seen.lock().unwrap()[1].body).unwrap();
        assert_eq!(second["messages"][0]["content"], "1|Two");
    }

    #[tokio::test]
    async fn google_falls_back_to_line_by_line_when_lines_are_merged() {
        let (base, seen) = mock(|_, body| {
            // 1ª chamada (várias linhas juntas): devolve tudo numa linha só; depois, uma por uma
            let multi = body.contains("%0A");
            let txt = if multi { "tudo junto".to_string() } else { "T".to_string() };
            (200, json!([[[txt, "x", null, null, 1]], null, "en"]).to_string())
        });
        let out = translate_lines(&cfg("google"), &ep_all(&base), &["a b".into(), "c d".into()], "por", "t", |_, _| {}).await.unwrap();
        assert_eq!(out, vec!["T", "T"]);
        assert_eq!(seen.lock().unwrap().len(), 3);
    }

    #[tokio::test]
    async fn skips_lines_without_letters_and_reports_progress() {
        let (base, _) = mock(|_, body| {
            let n = serde_json::from_str::<Value>(body).unwrap()["text"].as_array().unwrap().len();
            (200, json!({ "translations": (0..n).map(|_| json!({ "text": "X" })).collect::<Vec<_>>() }).to_string())
        });
        let mut c = cfg("deepl");
        c.deepl_key = "k:fx".into();
        let mut last = (0, 0);
        let out = translate_lines(&c, &ep_all(&base), &["Hi".into(), "♪".into(), "Yo".into()], "por", "t", |d, t| last = (d, t)).await.unwrap();
        assert_eq!(out, vec!["X", "♪", "X"]);
        assert_eq!(last, (2, 2));
    }

    #[tokio::test]
    async fn lists_models_per_provider() {
        let (b, seen) = mock(|p, _| {
            if p.starts_with("/v1/models?limit") { (200, json!({ "data": [{ "id": "claude-b" }, { "id": "claude-a" }] }).to_string()) }
            else if p.starts_with("/v1beta/models") { (200, json!({ "models": [{ "name": "models/gemini-1", "supportedGenerationMethods": ["generateContent"] }, { "name": "models/emb", "supportedGenerationMethods": ["embedContent"] }] }).to_string()) }
            else if p == "/v1/models" { (200, json!({ "data": [{ "id": "gpt-4o-mini" }, { "id": "gpt-4o-audio" }, { "id": "whisper-1" }, { "id": "gpt-5" }] }).to_string()) }
            else { (200, json!({ "data": [{ "id": "ds-flash" }] }).to_string()) }
        });
        let ep = ep_all(&b);
        assert_eq!(list_models(&ep, "claude", "k").await.unwrap(), vec!["claude-a", "claude-b"]);
        assert_eq!(list_models(&ep, "gemini", "k").await.unwrap(), vec!["gemini-1"]);
        assert_eq!(list_models(&ep, "gpt", "k").await.unwrap(), vec!["gpt-4o-mini", "gpt-5"]);
        assert_eq!(list_models(&ep, "deepseek", "k").await.unwrap(), vec!["ds-flash"]);
        let s = seen.lock().unwrap();
        assert!(s.iter().all(|x| !x.path.contains("key=")), "chave na URL");
    }

    #[tokio::test]
    async fn translate_url_end_to_end_with_cache() {
        let (base, seen) = mock(|p, body| {
            if p == "/sub.srt" { return (200, SRT.to_string()); }
            let n = serde_json::from_str::<Value>(body).unwrap()["text"].as_array().unwrap().len();
            (200, json!({ "translations": (0..n).map(|i| json!({ "text": format!("traduzido {i}") })).collect::<Vec<_>>() }).to_string())
        });
        let dir = std::env::temp_dir().join(format!("fx-cache-{}", std::process::id()));
        std::env::set_var("XDG_CACHE_HOME", &dir);
        let mut c = cfg("deepl");
        c.deepl_key = "k:fx".into();
        let url = format!("{base}/sub.srt");
        let r = translate_url(&c, &ep_all(&base), &url, "por", "Filme", false, |_, _| {}).await.unwrap();
        assert!(!r.cached && r.lines == 5);
        let saved = std::fs::read_to_string(&r.path).unwrap();
        assert!(saved.contains("00:00:04,000 --> 00:00:06,500"), "tempos preservados");
        assert!(saved.contains("<i>traduzido 1</i>"), "itálico preservado");
        assert!(saved.contains("♪"), "nota musical intacta");
        assert!(saved.contains("{\\an8}traduzido"), "posição preservada");
        let n_before = seen.lock().unwrap().len();
        let r2 = translate_url(&c, &ep_all(&base), &url, "por", "Filme", false, |_, _| {}).await.unwrap();
        assert!(r2.cached, "segunda vez vem do cache");
        assert_eq!(seen.lock().unwrap().len(), n_before, "o cache não chama a rede");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Teste ao vivo (rede de verdade): `cargo test live_google -- --ignored --nocapture`
    #[tokio::test]
    #[ignore]
    async fn live_google_with_real_subtitle() {
        let lista: Value = serde_json::from_str(&client().get("https://opensubtitles-v3.strem.io/subtitles/movie/tt0111161.json").send().await.unwrap().text().await.unwrap()).unwrap();
        let url = lista["subtitles"].as_array().unwrap().iter().find(|s| s["lang"] == "eng").unwrap()["url"].as_str().unwrap().to_string();
        let raw = download(&url).await.unwrap();
        let cues = parse(&raw);
        println!("legenda real: {} falas, primeira: {:?}", cues.len(), cues[0]);
        let preps: Vec<Prep> = cues.iter().skip(40).take(60).map(|c| prep(&c.text)).collect();
        let lines: Vec<String> = preps.iter().map(|p| p.text.clone()).collect();
        let t0 = std::time::Instant::now();
        let out = translate_lines(&cfg("google"), &Endpoints::default(), &lines, "por", "Um Sonho de Liberdade", |d, t| println!("  progresso {d}/{t}")).await.unwrap();
        println!("60 falas em {:.1}s", t0.elapsed().as_secs_f32());
        for i in 0..6 { println!("  EN: {}\n  PT: {}\n", lines[i], post(&out[i], &preps[i]).replace('\n', " / ")); }
        assert_eq!(out.len(), lines.len());
        assert!(out.iter().zip(&lines).filter(|(a, b)| a != b).count() > 40, "a maioria das falas deveria ter mudado");
    }
}
