use std::{
    collections::HashMap,
    sync::{atomic::AtomicBool, Arc, Mutex},
};

use torrent_core::Engine;

use crate::settings::Settings;

/// Estado compartilhado do app (injetado nos comandos do Tauri com `State<AppState>`).
pub struct AppState {
    pub engine: Arc<Engine>,
    pub settings: Mutex<Settings>,
    pub launch_magnet: Mutex<Option<String>>,
    /// Tarefas longas que o usuário pode cancelar (tradução por chave da legenda, download de modelo por nome).
    pub jobs: Jobs,
    pub cast: crate::cast::CastState,
    /// PKCE do login do Trakt: guardado entre "pedir código" e "esperar autorização".
    pub trakt_verifier: Mutex<Option<String>>,
}

#[derive(Default)]
pub struct Jobs(Mutex<HashMap<String, Arc<AtomicBool>>>);

impl Jobs {
    /// Registra uma tarefa nova (substitui uma antiga de mesmo nome) e devolve a bandeira de cancelamento dela.
    pub fn start(&self, name: &str) -> Arc<AtomicBool> {
        let flag = Arc::new(AtomicBool::new(false));
        self.0.lock().unwrap().insert(name.to_string(), flag.clone());
        flag
    }

    pub fn finish(&self, name: &str, flag: &Arc<AtomicBool>) {
        let mut m = self.0.lock().unwrap();
        if m.get(name).map(|f| Arc::ptr_eq(f, flag)).unwrap_or(false) {
            m.remove(name);
        }
    }

    /// Cancela a tarefa `name`; sem nome, cancela todas as que começam com `prefix`.
    pub fn cancel(&self, name: Option<&str>, prefix: &str) {
        for (k, f) in self.0.lock().unwrap().iter() {
            if name.map(|n| k == n).unwrap_or_else(|| k.starts_with(prefix)) {
                f.store(true, std::sync::atomic::Ordering::SeqCst);
            }
        }
    }
}
