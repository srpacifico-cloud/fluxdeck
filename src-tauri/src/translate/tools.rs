//! Utilidades das Configurações: testar o motor, uso do DeepL, listar modelos.
use super::*;

/// Traduz duas frases de exemplo (para o botão "Testar").
pub async fn test(cfg: &Settings, ep: &Endpoints, target: &str) -> Result<Vec<String>, String> {
    let lines = vec!["Hello, how are you? I haven't seen you in ages.".to_string(), "We need to leave before it gets dark.".to_string()];
    translate_lines(cfg, ep, &lines, target, "teste", &AtomicBool::new(false), |_, _| {}).await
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
