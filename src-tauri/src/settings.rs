use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// Configurações persistentes (equivalente ao `server-settings.json` + `profile.settings` do Stremio).
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    // servidor de streaming
    pub peer_limit: usize,
    pub download_dir: String,
    pub delete_after_play: bool,
    pub cache_size_gb: u32,
    // player
    pub player_mode: String,
    pub hwdec: String,
    pub audio_lang: String,
    pub subtitle_lang: String,
    /// idioma da interface: "auto" (segue o sistema) ou pt/en/es/fr/de/it
    pub ui_lang: String,
    pub subtitle_size: u32,
    pub subtitle_color: String,
    pub subtitle_bold: bool,
    pub fullscreen: bool,
    pub binge_watching: bool,
    pub next_episode_secs: u32,
    pub mpv_extra_args: String,
    pub hide_spoilers: bool,
    pub notify_episodes: bool,
    pub theme: String,
    // tradução de legendas (as chaves ficam só neste arquivo, com permissão 0600)
    pub translate_engine: String, // "off" | "google" | "deepl" | "ai"
    pub translate_auto: bool,
    pub deepl_key: String,
    pub ai_provider: String, // "claude" | "gemini" | "gpt" | "deepseek"
    pub ai_key_claude: String,
    pub ai_key_gemini: String,
    pub ai_key_gpt: String,
    pub ai_key_deepseek: String,
    pub ai_model_claude: String,
    pub ai_model_gemini: String,
    pub ai_model_gpt: String,
    pub ai_model_deepseek: String,
    pub ai_url_ollama: String,
    pub ai_model_ollama: String,
    // sincronização por pasta
    pub sync_dir: String,
    // Trakt
    pub trakt_client_id: String,
    pub trakt_client_secret: String,
    pub trakt_scrobble: bool,
    pub trakt_auto_sync: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            peer_limit: 500,
            download_dir: String::new(),
            delete_after_play: true,
            cache_size_gb: 10,
            player_mode: "embedded".into(),
            hwdec: "auto-safe".into(),
            audio_lang: String::new(),
            subtitle_lang: "por".into(),
            ui_lang: "auto".into(),
            subtitle_size: 100,
            subtitle_color: "#FFFFFF".into(),
            subtitle_bold: false,
            fullscreen: false,
            binge_watching: true,
            next_episode_secs: 35,
            mpv_extra_args: String::new(),
            hide_spoilers: false,
            notify_episodes: true,
            theme: "dark".into(),
            translate_engine: "google".into(),
            translate_auto: false,
            deepl_key: String::new(),
            ai_provider: "claude".into(),
            ai_key_claude: String::new(),
            ai_key_gemini: String::new(),
            ai_key_gpt: String::new(),
            ai_key_deepseek: String::new(),
            ai_model_claude: "claude-haiku-5-5".into(),
            ai_model_gemini: String::new(),
            ai_model_gpt: String::new(),
            ai_model_deepseek: String::new(),
            ai_url_ollama: "http://localhost:11434".into(),
            ai_model_ollama: String::new(),
            sync_dir: String::new(),
            trakt_client_id: String::new(),
            trakt_client_secret: String::new(),
            trakt_scrobble: true,
            trakt_auto_sync: true,
        }
    }
}

/// Grava um arquivo com segredos já com permissão 0600 (arquivo temporário + rename: nunca existe com permissão aberta).
pub fn write_private(path: &std::path::Path, content: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let tmp = path.with_extension("tmp");
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut f = opts.open(&tmp)?;
    f.write_all(content)?;
    f.sync_all()?;
    drop(f);
    std::fs::rename(&tmp, path)
}

impl Settings {
    pub fn path() -> PathBuf {
        // Windows: %APPDATA%; Linux: $XDG_CONFIG_HOME ou ~/.config
        let base = std::env::var_os("APPDATA")
            .filter(|_| cfg!(windows))
            .or_else(|| std::env::var_os("XDG_CONFIG_HOME"))
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
            .unwrap_or_else(std::env::temp_dir);
        base.join("fluxdeck").join("settings.json")
    }

    /// Renomeia a pasta de configuração antiga (settings.json, login do Trakt) para o nome novo, uma única vez.
    pub fn migrate_legacy() {
        let new = Self::path();
        let Some(new_dir) = new.parent() else { return };
        let old_dir = new_dir.with_file_name("torrent-player");
        if !new_dir.exists() && old_dir.exists() {
            let _ = std::fs::rename(&old_dir, new_dir);
        }
    }

    pub fn load() -> Self {
        std::fs::read_to_string(Self::path())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) -> anyhow::Result<()> {
        let p = Self::path();
        if let Some(dir) = p.parent() {
            std::fs::create_dir_all(dir)?;
        }
        write_private(&p, serde_json::to_string_pretty(self)?.as_bytes())?;
        Ok(())
    }

    pub fn download_path(&self) -> PathBuf {
        if self.download_dir.trim().is_empty() {
            std::env::temp_dir().join("fluxdeck")
        } else {
            PathBuf::from(&self.download_dir)
        }
    }
}
