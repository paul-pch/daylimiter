//! Cœur de Daylimiter : modèle, règles métier et stockage.
//!
//! C'est la seule couche qui lit ou écrit le fichier de données. La GUI et le
//! serveur MCP passent exclusivement par [`Store`].

mod error;
mod id;
mod model;
mod rules;
mod store;

pub use error::{Error, Result};
pub use model::{DAILY_BUDGET, Data, Day, FORMAT_VERSION, Status, Task};
pub use rules::{
    ACCURACY_TOLERANCE, RETENTION_DAYS, Trend, Verdict, normalize_title, purge, rollover, trend,
    validate_points, verdict,
};
pub use store::{ENV_FILE, Store, TaskPatch};

/// Date locale du jour. Point d'entrée unique vers l'horloge système : toute
/// l'API prend `today` en paramètre pour rester testable.
pub fn today_local() -> chrono::NaiveDate {
    chrono::Local::now().date_naive()
}
