use std::path::PathBuf;

use chrono::NaiveDate;

pub type Result<T, E = Error> = std::result::Result<T, E>;

/// Erreurs de `core`. Les messages sont destinés à un humain comme à un LLM :
/// ils disent ce qui ne va pas et, si possible, quoi faire.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("tâche `{0}` introuvable")]
    TaskNotFound(String),

    #[error(
        "la tâche `{id}` appartient au {date} (lecture seule) : seules les tâches du jour ({today}) sont modifiables"
    )]
    NotEditable {
        id: String,
        date: NaiveDate,
        today: NaiveDate,
    },

    #[error("points invalides ({0}) : un entier strictement positif est requis")]
    InvalidPoints(i64),

    #[error("titre vide")]
    EmptyTitle,

    #[error("verrou {} non obtenu après {timeout_ms} ms (autre écriture en cours ?)", path.display())]
    LockTimeout { path: PathBuf, timeout_ms: u128 },

    #[error("fichier {} invalide : {reason}", path.display())]
    InvalidFile { path: PathBuf, reason: String },

    #[error("version de fichier {found} non supportée (attendue : {expected})")]
    UnsupportedVersion { found: u32, expected: u32 },

    #[error("dossier de configuration introuvable : définir la variable DAYLIMITER_FILE")]
    NoConfigDir,

    #[error("E/S sur {} : {source}", path.display())]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
}

impl Error {
    pub(crate) fn io(path: impl Into<PathBuf>) -> impl FnOnce(std::io::Error) -> Self {
        let path = path.into();
        move |source| Error::Io { path, source }
    }
}
