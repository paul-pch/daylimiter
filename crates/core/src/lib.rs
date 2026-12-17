//! Cœur de Daylimiter : modèle, règles métier et stockage. Aucune dépendance web.
//!
//! L'API REST et le serveur MCP appellent les mêmes fonctions : mêmes règles et
//! mêmes erreurs des deux côtés.

mod clock;
mod error;
mod id;
mod model;
mod rules;
mod store;
mod view;

pub use clock::{Clock, FixedClock, SystemClock};
pub use error::{Error, ErrorKind, Result};
pub use model::{DAILY_BUDGET, Data, Day, FORMAT_VERSION, Status, Task};
pub use rules::{
    ACCURACY_TOLERANCE, RETENTION_DAYS, Trend, Verdict, normalize_title, parse_date, parse_status,
    purge, rollover, trend, validate_points, verdict,
};
pub use store::{NewTask, Store, TaskPatch, default_data_path};
pub use view::{DaySummary, DayView, LaterView, Overview};
