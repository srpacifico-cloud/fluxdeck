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
    let out = translate_lines(&c, &ep_all(&base), &["Hello".into(), "World".into()], "por", "t", &AtomicBool::new(false), |_, _| {}).await.unwrap();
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
    assert!(translate_lines(&c, &ep_all(&base), &["Hi".into()], "hin", "t", &AtomicBool::new(false), |_, _| {}).await.is_err());
}

#[tokio::test]
async fn deepl_quota_and_bad_key_have_friendly_errors() {
    let (b1, _) = mock(|_, _| (456, "{\"message\":\"Quota Exceeded\"}".into()));
    let mut c = cfg("deepl");
    c.deepl_key = "SEGREDO-1234:fx".into();
    let e = translate_lines(&c, &ep_all(&b1), &["Hi".into()], "por", "t", &AtomicBool::new(false), |_, _| {}).await.unwrap_err();
    assert!(e.contains("cota") && !e.contains("SEGREDO"), "{e}");
    let (b2, _) = mock(|_, _| (403, "{\"message\":\"Forbidden\"}".into()));
    let e = translate_lines(&c, &ep_all(&b2), &["Hi".into()], "por", "t", &AtomicBool::new(false), |_, _| {}).await.unwrap_err();
    assert!(e.contains("chave recusada") && !e.contains("SEGREDO"), "{e}");
}

#[tokio::test]
async fn claude_request_and_parse() {
    let (base, seen) = mock(|_, _| (200, json!({ "content": [{ "type": "text", "text": "1|Olá\n2|Mundo" }] }).to_string()));
    let mut c = cfg("ai");
    c.ai_provider = "claude".into();
    c.ai_key_claude = "sk-ant-X".into();
    c.ai_model_claude = "claude-haiku-5-5".into();
    let out = translate_lines(&c, &ep_all(&base), &["Hello".into(), "World".into()], "por", "Filme", &AtomicBool::new(false), |_, _| {}).await.unwrap();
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
        let out = translate_lines(&c, &ep_all(&base), &["Hi".into()], "por", "t", &AtomicBool::new(false), |_, _| {}).await.unwrap();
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
    let out = translate_lines(&c, &ep_all(&base), &lines, "por", "Filme", &AtomicBool::new(false), |_, _| {}).await.unwrap();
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
    let e = translate_lines(&c, &ep_all(&base), &["Hi".into()], "por", "t", &AtomicBool::new(false), |_, _| {}).await.unwrap_err();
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
    ollama_pull(&ep, "gemma3:12b", &AtomicBool::new(false), |v| seen_status.push((v["status"].as_str().unwrap_or("").to_string(), v["completed"].as_u64()))).await.unwrap();
    assert_eq!(seen_status.last().unwrap().0, "success");
    assert!(seen_status.iter().any(|(_, c)| *c == Some(400)));
    let body: Value = serde_json::from_str(&seen.lock().unwrap().iter().find(|s| s.path == "/api/pull").unwrap().body).unwrap();
    assert_eq!(body["model"], "gemma3:12b");
    assert_eq!(body["stream"], true);
    assert!(ollama_pull(&ep, "nome com espaço", &AtomicBool::new(false), |_| {}).await.is_err());
    // desligado -> running=false (não dá erro)
    let off = Endpoints { ollama: "http://127.0.0.1:1".into(), ..Endpoints::default() };
    assert_eq!(ollama_status(&off).await["running"], false);
}

#[tokio::test]
async fn ollama_pull_reports_errors_from_the_server() {
    let (base, _) = mock(|_, _| (200, "{\"error\":\"pull model manifest: file does not exist\"}\n".into()));
    let e = ollama_pull(&ep_all(&base), "nao-existe:1b", &AtomicBool::new(false), |_| {}).await.unwrap_err();
    assert!(e.contains("does not exist"), "{e}");
}

#[tokio::test]
async fn ollama_offline_gives_a_helpful_error() {
    let mut c = cfg("ai");
    c.ai_provider = "ollama".into();
    c.ai_model_ollama = "m".into();
    let ep = Endpoints { ollama: "http://127.0.0.1:1".into(), ..Endpoints::default() }; // porta fechada
    let e = translate_lines(&c, &ep, &["Hi".into()], "por", "t", &AtomicBool::new(false), |_, _| {}).await.unwrap_err();
    assert!(e.contains("ollama serve"), "{e}");
}

#[tokio::test]
async fn gemini_uses_header_key_and_model_in_path() {
    let (base, seen) = mock(|_, _| (200, json!({ "candidates": [{ "content": { "parts": [{ "text": "1|Olá" }] } }] }).to_string()));
    let mut c = cfg("ai");
    c.ai_provider = "gemini".into();
    c.ai_key_gemini = "gk".into();
    c.ai_model_gemini = "models/gemini-x".into();
    let out = translate_lines(&c, &ep_all(&base), &["Hi".into()], "por", "t", &AtomicBool::new(false), |_, _| {}).await.unwrap();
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
    let out = translate_lines(&c, &ep_all(&base), &["One".into(), "Two".into(), "Three".into()], "por", "t", &AtomicBool::new(false), |_, _| {}).await.unwrap();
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
    let out = translate_lines(&cfg("google"), &ep_all(&base), &["a b".into(), "c d".into()], "por", "t", &AtomicBool::new(false), |_, _| {}).await.unwrap();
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
    let out = translate_lines(&c, &ep_all(&base), &["Hi".into(), "♪".into(), "Yo".into()], "por", "t", &AtomicBool::new(false), |d, t| last = (d, t)).await.unwrap();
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
    let r = translate_url(&c, &ep_all(&base), &url, "por", "Filme", false, &AtomicBool::new(false), |_, _| {}).await.unwrap();
    assert!(!r.cached && r.lines == 5);
    let saved = std::fs::read_to_string(&r.path).unwrap();
    assert!(saved.contains("00:00:04,000 --> 00:00:06,500"), "tempos preservados");
    assert!(saved.contains("<i>traduzido 1</i>"), "itálico preservado");
    assert!(saved.contains("♪"), "nota musical intacta");
    assert!(saved.contains("{\\an8}traduzido"), "posição preservada");
    let n_before = seen.lock().unwrap().len();
    let r2 = translate_url(&c, &ep_all(&base), &url, "por", "Filme", false, &AtomicBool::new(false), |_, _| {}).await.unwrap();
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
    let out = translate_lines(&cfg("google"), &Endpoints::default(), &lines, "por", "Um Sonho de Liberdade", &AtomicBool::new(false), |d, t| println!("  progresso {d}/{t}")).await.unwrap();
    println!("60 falas em {:.1}s", t0.elapsed().as_secs_f32());
    for i in 0..6 { println!("  EN: {}\n  PT: {}\n", lines[i], post(&out[i], &preps[i]).replace('\n', " / ")); }
    assert_eq!(out.len(), lines.len());
    assert!(out.iter().zip(&lines).filter(|(a, b)| a != b).count() > 40, "a maioria das falas deveria ter mudado");
}

/// Um .mkv de verdade com legenda embutida: o ffmpeg extrai o .srt e a tradução consegue ler o resultado (sem ffmpeg o teste é pulado).
#[tokio::test]
async fn extracts_embedded_subtitle_from_a_real_video() {
    let dir = std::env::temp_dir().join(format!("fluxdeck-emb-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (srt, mkv) = (dir.join("in.srt"), dir.join("v.mkv"));
    std::fs::write(&srt, "1\n00:00:00,000 --> 00:00:01,000\nHello there\n\n2\n00:00:01,000 --> 00:00:02,000\nGeneral Kenobi\n").unwrap();
    let made = std::process::Command::new("ffmpeg")
        .args(["-loglevel", "error", "-y", "-f", "lavfi", "-i", "color=c=black:s=64x64:d=2", "-i"])
        .arg(&srt)
        .args(["-c:v", "mpeg4", "-c:s", "srt"])
        .arg(&mkv)
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if !made {
        eprintln!("ffmpeg indisponível: teste pulado");
        return;
    }
    let cancel = AtomicBool::new(false);
    let out = extract_embedded(&mkv.display().to_string(), 0, &[], &cancel).await.unwrap();
    let text = download(&out).await.unwrap(); // lê pela pasta de legendas embutidas
    assert!(text.contains("Hello there") && text.contains("General Kenobi"), "{text}");
    // faixa que não existe -> erro; origem inventada -> erro; arquivo fora da pasta de legendas não é lido
    assert!(extract_embedded(&mkv.display().to_string(), 5, &[], &cancel).await.is_err());
    assert!(extract_embedded("/nao/existe.mkv", 0, &[], &cancel).await.is_err());
    assert!(download(&srt.display().to_string()).await.is_err());
    let _ = std::fs::remove_dir_all(dir);
}
