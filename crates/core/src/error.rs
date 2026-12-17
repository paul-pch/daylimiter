use std::path::PathBuf;

use chrono::NaiveDate;

pub type Result<T, E = Error> = std::result::Result<T, E>;

/// Catégorie d'erreur, commune à REST (code HTTP) et MCP.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorKind {
    InvalidInput,
    NotFound,
    ReadOnly,
    Storage,
}

impl ErrorKind {
    /// Code stable exposé aux clients (`{"error": "<code>"}`).
    pub fn code(self) -> &'static str {
        match self {
            ErrorKind::InvalidInput => "invalid_input",
            ErrorKind::NotFound => "not_found",
            ErrorKind::ReadOnly => "read_only",
            ErrorKind::Storage => "storage",
        }
    }
}

/// Erreurs de `core`. Les messages s'adressent à un humain comme à un LLM :
/// ils disent ce qui ne va pas et, si possible, quoi faire.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("tâche `{0}` introuvable (list_tasks donne les ids du jour)")]
    TaskNotFound(String),

    #[error("tâche `{0}` introuvable dans « plus tard » (list_later donne les ids)")]
    LaterTaskNotFound(String),

    #[error("aucune donnée pour le {0}")]
    DayNotFound(NaiveDate),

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

    #[error("{0}")]
    InvalidInput(String),

    #[error("fichier {} invalide : {reason}", path.display())]
    InvalidFile { path: PathBuf, reason: String },

    #[error("version de fichier {found} non supportée (attendue : {expected})")]
    UnsupportedVersion { found: u32, expected: u32 },

    #[error("dossier de données introuvable (HOME non défini) : définir DAYLIMITER_FILE")]
    NoDataDir,

    #[error("E/S sur {} : {source}", path.display())]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
}

impl Error {
    pub fn kind(&self) -> ErrorKind {
        match self {
            Error::TaskNotFound(_) | Error::LaterTaskNotFound(_) | Error::DayNotFound(_) => {
                ErrorKind::NotFound
            }
            Error::NotEditable { .. } => ErrorKind::ReadOnly,
            Error::InvalidPoints(_) | Error::EmptyTitle | Error::InvalidInput(_) => {
                ErrorKind::InvalidInput
            }
            Error::InvalidFile { .. }
            | Error::UnsupportedVersion { .. }
            | Error::NoDataDir
            | Error::Io { .. } => ErrorKind::Storage,
        }
    }

    pub(crate) fn io(path: impl Into<PathBuf>) -> impl FnOnce(std::io::Error) -> Self {
        let path = path.into();
        move |source| Error::Io { path, source }
    }
}
