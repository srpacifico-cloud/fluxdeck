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
mod engines;
mod file;
mod http;
mod langs;
mod ollama;
mod srt;
#[cfg(test)]
mod tests;
mod tools;

pub(crate) use engines::*;
pub(crate) use file::*;
pub(crate) use http::*;
pub(crate) use langs::*;
pub(crate) use ollama::*;
pub(crate) use srt::*;
pub(crate) use tools::*;
