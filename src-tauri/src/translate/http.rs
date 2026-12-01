//! HTTP com tentativas e mensagens de erro sem vazar chaves.
use super::*;

pub(crate) fn client() -> reqwest::Client {
    reqwest::Client::builder().user_agent(concat!("FluxDeck/", env!("CARGO_PKG_VERSION"))).timeout(Duration::from_secs(120)).build().unwrap()
}

/// Modelos locais podem demorar bem mais para responder (principalmente sem GPU).
pub(crate) fn client_local() -> reqwest::Client {
    reqwest::Client::builder().user_agent(concat!("FluxDeck/", env!("CARGO_PKG_VERSION"))).timeout(Duration::from_secs(900)).build().unwrap()
}

pub(crate) fn short(s: &str) -> String {
    s.chars().take(220).collect()
}

/// Envia a requisição, tentando de novo em erros temporários. As mensagens nunca incluem a chave.
pub(crate) async fn call(req: reqwest::RequestBuilder, quem: &str) -> Result<Value, String> {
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
