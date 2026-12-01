//! Cliente do Trakt (API v2). As chaves e os tokens ficam só no backend; a UI chama `trakt_request`.
//! Login pelo fluxo de código de dispositivo (https://trakt.tv/activate): nenhuma senha passa pelo app.
use std::{
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

const API: &str = "https://api.trakt.tv";
const AUTH: &str = "https://auth.trakt.tv";

/// PKCE (S256): o verifier fica em memória entre "pedir código" e "esperar autorização".
static VERIFIER: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

fn pkce_pair() -> (String, String) {
    use base64::{engine::general_purpose::URL_SAFE_NO_PAD as B64, Engine};
    use sha2::{Digest, Sha256};
    use std::io::Read;
    let mut raw = [0u8; 48];
    let _ = std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut raw));
    let verifier = B64.encode(raw); // 64 caracteres
    let challenge = B64.encode(Sha256::digest(verifier.as_bytes()));
    (verifier, challenge)
}

/// Rotas /oauth: o Trakt novo documenta auth.trakt.tv; se esse host falhar, tenta o antigo api.trakt.tv.
async fn post_oauth(path: &str, body: &Value) -> Result<reqwest::Response, String> {
    let c = client();
    match c.post(format!("{AUTH}{path}")).json(body).send().await {
        Ok(r) if ![404, 405, 502, 503].contains(&r.status().as_u16()) => Ok(r),
        _ => c.post(format!("{API}{path}")).json(body).send().await.map_err(|e| e.to_string()),
    }
}

#[derive(Serialize, Deserialize, Default, Clone)]
struct Tokens {
    access_token: String,
    refresh_token: String,
    expires_at: i64,
}

fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

fn tokens_path() -> PathBuf {
    crate::settings::Settings::path().with_file_name("trakt.json")
}

fn load() -> Option<Tokens> {
    serde_json::from_str(&std::fs::read_to_string(tokens_path()).ok()?).ok().filter(|t: &Tokens| !t.access_token.is_empty())
}

fn save(t: &Tokens) -> Result<(), String> {
    let p = tokens_path();
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    std::fs::write(&p, serde_json::to_string(t).unwrap()).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

pub fn logout() {
    let _ = std::fs::remove_file(tokens_path());
}

pub fn connected() -> bool {
    load().is_some()
}

fn client() -> reqwest::Client {
    reqwest::Client::builder().user_agent("FluxDeck/0.1").timeout(std::time::Duration::from_secs(20)).build().unwrap()
}

fn store_token_response(v: &Value) -> Result<Tokens, String> {
    let t = Tokens {
        access_token: v["access_token"].as_str().ok_or("resposta sem access_token")?.to_string(),
        refresh_token: v["refresh_token"].as_str().unwrap_or("").to_string(),
        expires_at: v["created_at"].as_i64().unwrap_or_else(now) + v["expires_in"].as_i64().unwrap_or(7_776_000),
    };
    save(&t)?;
    Ok(t)
}

/// Passo 1: pede o código que o usuário digita em trakt.tv/activate.
pub async fn device_start(client_id: &str) -> Result<Value, String> {
    if client_id.trim().is_empty() {
        return Err("Informe o Client ID do Trakt nas configurações.".into());
    }
    let (verifier, challenge) = pkce_pair();
    *VERIFIER.lock().unwrap() = Some(verifier);
    let r = post_oauth("/oauth/device/code", &json!({ "client_id": client_id, "code_challenge": challenge, "code_challenge_method": "S256" })).await?;
    if !r.status().is_success() {
        let code = r.status();
        let body = r.text().await.unwrap_or_default();
        return Err(format!("Trakt recusou o pedido de código (HTTP {code}). Confira o Client ID. {}", body.chars().take(160).collect::<String>()));
    }
    r.json().await.map_err(|e| e.to_string())
}

/// Passo 2 (repetido): "pending" enquanto o usuário não autorizou.
pub async fn device_poll(client_id: &str, client_secret: &str, device_code: &str) -> Result<Value, String> {
    let mut body = json!({ "code": device_code, "client_id": client_id });
    if !client_secret.is_empty() {
        body["client_secret"] = json!(client_secret); // descontinuado: só se você tiver um
    }
    if let Some(v) = VERIFIER.lock().unwrap().clone() {
        body["code_verifier"] = json!(v);
    }
    let r = post_oauth("/oauth/device/token", &body).await?;
    let status = match r.status().as_u16() {
        200 => {
            let v: Value = r.json().await.map_err(|e| e.to_string())?;
            store_token_response(&v)?;
            *VERIFIER.lock().unwrap() = None;
            "ok"
        }
        400 => "pending",
        429 => "slow",
        404 => return Err("Código inválido.".into()),
        409 => return Err("Código já usado.".into()),
        410 => "expired",
        418 => "denied",
        401 | 403 => return Err("O Trakt recusou as credenciais. Confira o Client ID (e o Client Secret, se o seu app tiver um).".into()),
        c => return Err(format!("Trakt respondeu HTTP {c}")),
    };
    Ok(json!({ "status": status }))
}

async fn refresh(client_id: &str, client_secret: &str, t: &Tokens) -> Result<Tokens, String> {
    let mut body = json!({
        "refresh_token": t.refresh_token, "client_id": client_id,
        "redirect_uri": "urn:ietf:wg:oauth:2.0:oob", "grant_type": "refresh_token"
    });
    if !client_secret.is_empty() {
        body["client_secret"] = json!(client_secret);
    }
    let r = post_oauth("/oauth/token", &body).await?;
    if !r.status().is_success() {
        logout();
        return Err("Sessão do Trakt expirou. Conecte de novo.".into());
    }
    store_token_response(&r.json().await.map_err(|e| e.to_string())?)
}

/// Chamada autenticada. Renova o token sozinho quando preciso.
pub async fn request(client_id: &str, client_secret: &str, method: &str, path: &str, body: Option<Value>) -> Result<Value, String> {
    if !path.starts_with('/') || path.contains("..") {
        return Err("caminho inválido".into());
    }
    let mut t = load().ok_or("Trakt não conectado")?;
    if t.expires_at - now() < 300 {
        t = refresh(client_id, client_secret, &t).await?;
    }
    for attempt in 0..2 {
        let m = reqwest::Method::from_bytes(method.as_bytes()).map_err(|e| e.to_string())?;
        let mut req = client()
            .request(m, format!("{API}{path}"))
            .header("trakt-api-version", "2")
            .header("trakt-api-key", client_id)
            .bearer_auth(&t.access_token);
        if let Some(b) = &body {
            req = req.json(b);
        }
        let r = req.send().await.map_err(|e| e.to_string())?;
        let code = r.status().as_u16();
        if code == 401 && attempt == 0 {
            t = refresh(client_id, client_secret, &t).await?;
            continue;
        }
        if code == 204 {
            return Ok(Value::Null);
        }
        let text = r.text().await.map_err(|e| e.to_string())?;
        if !(200..300).contains(&code) {
            return Err(format!("Trakt HTTP {code}: {}", text.chars().take(200).collect::<String>()));
        }
        return serde_json::from_str(&text).map_err(|e| e.to_string());
    }
    Err("falha ao autenticar no Trakt".into())
}
