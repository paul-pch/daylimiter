use std::path::PathBuf;

use anyhow::Context;

pub const DEFAULT_PORT: u16 = 7420;

/// Configuration lue dans l'environnement. L'adresse d'écoute est toujours
/// `127.0.0.1` (pas d'authentification en V0).
#[derive(Debug, Clone)]
pub struct Config {
    pub port: u16,
    pub file: PathBuf,
}

impl Config {
    pub fn from_env() -> anyhow::Result<Self> {
        let port = match std::env::var("DAYLIMITER_PORT") {
            Ok(v) if !v.is_empty() => v
                .parse()
                .with_context(|| format!("DAYLIMITER_PORT invalide : `{v}`"))?,
            _ => DEFAULT_PORT,
        };
        let file = match std::env::var_os("DAYLIMITER_FILE").filter(|v| !v.is_empty()) {
            Some(path) => PathBuf::from(path),
            None => daylimiter_core::default_data_path()?,
        };
        Ok(Self { port, file })
    }
}
