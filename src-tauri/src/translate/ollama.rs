//! Ollama: status, download de modelos e hardware.
use super::*;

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
pub async fn ollama_pull(ep: &Endpoints, model: &str, cancel: &AtomicBool, mut progress: impl FnMut(&Value)) -> Result<(), String> {
    use futures_util::StreamExt;
    let model = model.trim();
    if model.is_empty() || model.len() > 120 || model.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("nome de modelo inválido".into());
    }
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
        if cancel.load(Ordering::SeqCst) {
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
    let mut smi = std::process::Command::new("nvidia-smi");
    smi.args(["--query-gpu=name,memory.total", "--format=csv,noheader,nounits"]);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut smi, 0x0800_0000);
    let gpu = smi
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).lines().next().unwrap_or("").to_string())
        .and_then(|l| l.split_once(',').map(|(n, m)| (n.trim().to_string(), m.trim().parse::<u64>().unwrap_or(0))));
    json!({ "gpu": gpu.as_ref().map(|g| g.0.clone()), "vramMiB": gpu.as_ref().map(|g| g.1), "ramGiB": ram_gib() })
}

#[cfg(not(windows))]
fn ram_gib() -> u64 {
    let kb = std::fs::read_to_string("/proc/meminfo")
        .ok()
        .and_then(|t| t.lines().find(|l| l.starts_with("MemTotal:")).and_then(|l| l.split_whitespace().nth(1)?.parse::<u64>().ok()))
        .unwrap_or(0);
    kb / 1024 / 1024
}

#[cfg(windows)]
fn ram_gib() -> u64 {
    #[repr(C)]
    struct MemoryStatusEx {
        length: u32,
        load: u32,
        total_phys: u64,
        avail_phys: u64,
        total_page: u64,
        avail_page: u64,
        total_virtual: u64,
        avail_virtual: u64,
        avail_ext: u64,
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GlobalMemoryStatusEx(buf: *mut MemoryStatusEx) -> i32;
    }
    let mut m = MemoryStatusEx { length: std::mem::size_of::<MemoryStatusEx>() as u32, load: 0, total_phys: 0, avail_phys: 0, total_page: 0, avail_page: 0, total_virtual: 0, avail_virtual: 0, avail_ext: 0 };
    if unsafe { GlobalMemoryStatusEx(&mut m) } != 0 { m.total_phys / 1024 / 1024 / 1024 } else { 0 }
}
