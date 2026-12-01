//! Motores de tradução (Google, DeepL, IA) e o laço que divide o texto em lotes.
use super::*;

pub(crate) async fn google_batch(ep: &Endpoints, batch: &[String], target: &str) -> Result<Vec<String>, String> {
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

pub(crate) fn deepl_base<'a>(ep: &'a Endpoints, key: &str) -> &'a str {
    if key.trim().ends_with(":fx") { &ep.deepl_free } else { &ep.deepl_pro }
}

pub(crate) async fn deepl_batch(ep: &Endpoints, key: &str, batch: &[String], target: &str) -> Result<Vec<String>, String> {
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

pub(crate) fn system_prompt(title: &str, target: &str) -> String {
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
pub(crate) async fn ask_ai(ep: &Endpoints, provider: &str, key: &str, model: &str, system: &str, user: &str) -> Result<String, String> {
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

pub(crate) fn ai_cfg(cfg: &Settings) -> (String, String, String) {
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

pub(crate) async fn ai_batch(ep: &Endpoints, cfg: &Settings, batch: &[String], target: &str, title: &str) -> Result<Vec<String>, String> {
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
    cancel: &AtomicBool,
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
        if cancel.load(Ordering::SeqCst) {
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
