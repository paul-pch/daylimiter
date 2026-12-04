//! Data model persisted in `tasks.json`.

use std::collections::BTreeMap;

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

/// Format version written in the file. Any other version is refused.
pub const CURRENT_VERSION: u32 = 1;

/// Progress of a task.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Todo,
    Doing,
    Done,
}

impl Status {
    /// Cycle used by the status icon: todo, doing, done, then todo again.
    pub fn next(self) -> Status {
        match self {
            Status::Todo => Status::Doing,
            Status::Doing => Status::Done,
            Status::Done => Status::Todo,
        }
    }
}

/// One task, weighted in points (100 points = one full day of work).
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Task {
    pub id: String,
    pub title: String,
    pub points: u32,
    pub status: Status,
}

/// Tasks of one day, in display order.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct Day {
    pub tasks: Vec<Task>,
}

/// Whole content of `tasks.json`.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Data {
    pub version: u32,
    pub days: BTreeMap<NaiveDate, Day>,
}

impl Default for Data {
    fn default() -> Self {
        Data {
            version: CURRENT_VERSION,
            days: BTreeMap::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SPEC_EXAMPLE: &str = r#"{
      "version": 1,
      "days": {
        "2026-12-03": {
          "tasks": [
            { "id": "k3f9a2", "title": "Revue PR terraform", "points": 20, "status": "done" }
          ]
        },
        "2026-12-04": {
          "tasks": [
            { "id": "p81xq0", "title": "Migration pipeline CI", "points": 40, "status": "doing" },
            { "id": "a7mm3c", "title": "Doc runbook", "points": 15, "status": "todo" }
          ]
        }
      }
    }"#;

    #[test]
    fn serde_roundtrip_matches_spec_example() {
        let data: Data = serde_json::from_str(SPEC_EXAMPLE).unwrap();
        assert_eq!(data.version, 1);
        assert_eq!(data.days.len(), 2);
        let back = serde_json::to_value(&data).unwrap();
        let expected: serde_json::Value = serde_json::from_str(SPEC_EXAMPLE).unwrap();
        assert_eq!(back, expected);
    }

    #[test]
    fn status_cycle() {
        assert_eq!(Status::Todo.next(), Status::Doing);
        assert_eq!(Status::Doing.next(), Status::Done);
        assert_eq!(Status::Done.next(), Status::Todo);
    }

    #[test]
    fn default_data_is_current_version_and_empty() {
        let d = Data::default();
        assert_eq!(d.version, CURRENT_VERSION);
        assert!(d.days.is_empty());
    }
}
