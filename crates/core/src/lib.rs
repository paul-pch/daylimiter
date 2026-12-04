//! Core of daypoints: data model, business rules and storage.

pub mod error;
pub mod id;
pub mod model;
pub mod ops;
pub mod rules;
pub mod store;

pub use error::{Error, Result};
pub use model::{CURRENT_VERSION, Data, Day, Status, Task};
pub use ops::{TaskPatch, add_task, delete_task, update_task};
pub use rules::{Trend, planned, score, trend};
pub use store::Store;
