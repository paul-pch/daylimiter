use std::collections::{BTreeMap, HashSet};
use std::fmt;
use std::str::FromStr;

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

/// Version courante du format de fichier.
pub const FORMAT_VERSION: u32 = 1;

/// Capacité d'une journée, en points.
pub const DAILY_BUDGET: u32 = 100;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Todo,
    Doing,
    Done,
}

impl Status {
    /// Cycle `todo → doing → done → todo` (clic sur l'icône de statut).
    pub fn next(self) -> Self {
        match self {
            Status::Todo => Status::Doing,
            Status::Doing => Status::Done,
            Status::Done => Status::Todo,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Status::Todo => "todo",
            Status::Doing => "doing",
            Status::Done => "done",
        }
    }

    pub fn is_open(self) -> bool {
        self != Status::Done
    }
}

impl fmt::Display for Status {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Status {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "todo" => Ok(Status::Todo),
            "doing" => Ok(Status::Doing),
            "done" => Ok(Status::Done),
            other => Err(format!(
                "statut `{other}` invalide (attendu : todo, doing ou done)"
            )),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Task {
    pub id: String,
    pub title: String,
    pub points: u32,
    pub status: Status,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Day {
    #[serde(default)]
    pub tasks: Vec<Task>,
}

impl Day {
    /// Somme des points des tâches `done`.
    pub fn score(&self) -> u32 {
        sum(self.tasks.iter().filter(|t| t.status == Status::Done))
    }

    /// Somme des points de toutes les tâches.
    pub fn planned(&self) -> u32 {
        sum(self.tasks.iter())
    }

    pub fn done_count(&self) -> usize {
        self.tasks
            .iter()
            .filter(|t| t.status == Status::Done)
            .count()
    }
}

fn sum<'a>(tasks: impl Iterator<Item = &'a Task>) -> u32 {
    tasks.fold(0u32, |acc, t| acc.saturating_add(t.points))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Data {
    pub version: u32,
    #[serde(default)]
    pub days: BTreeMap<NaiveDate, Day>,
    /// Tâches reportées « à plus tard », sans date : elles reviennent toutes
    /// sur le jour courant au prochain rollover.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub later: Vec<Task>,
}

impl Default for Data {
    fn default() -> Self {
        Self {
            version: FORMAT_VERSION,
            days: BTreeMap::new(),
            later: Vec::new(),
        }
    }
}

impl Data {
    /// Cherche une tâche par id dans tout le fichier.
    pub fn find_task(&self, id: &str) -> Option<(NaiveDate, &Task)> {
        self.days
            .iter()
            .find_map(|(date, day)| day.tasks.iter().find(|t| t.id == id).map(|t| (*date, t)))
    }

    pub(crate) fn all_ids(&self) -> HashSet<String> {
        self.days
            .values()
            .flat_map(|d| d.tasks.iter())
            .chain(&self.later)
            .map(|t| t.id.clone())
            .collect()
    }

    /// Vérifie les invariants d'un fichier chargé (hors version).
    pub(crate) fn validate(&self) -> Result<(), String> {
        let mut seen = HashSet::new();
        for (date, day) in &self.days {
            for task in &day.tasks {
                if !seen.insert(task.id.as_str()) {
                    return Err(format!("id `{}` dupliqué ({date})", task.id));
                }
                if task.points == 0 {
                    return Err(format!("tâche `{}` ({date}) : points à 0", task.id));
                }
                if task.title.trim().is_empty() {
                    return Err(format!("tâche `{}` ({date}) : titre vide", task.id));
                }
            }
        }
        for task in &self.later {
            if !seen.insert(task.id.as_str()) {
                return Err(format!("id `{}` dupliqué (plus tard)", task.id));
            }
            if task.points == 0 {
                return Err(format!("tâche `{}` (plus tard) : points à 0", task.id));
            }
            if task.title.trim().is_empty() {
                return Err(format!("tâche `{}` (plus tard) : titre vide", task.id));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn task(id: &str, points: u32, status: Status) -> Task {
        Task {
            id: id.into(),
            title: format!("t-{id}"),
            points,
            status,
        }
    }

    #[test]
    fn score_and_planned() {
        let day = Day {
            tasks: vec![
                task("a", 20, Status::Done),
                task("b", 40, Status::Doing),
                task("c", 15, Status::Todo),
                task("d", 30, Status::Done),
            ],
        };
        assert_eq!(day.score(), 50);
        assert_eq!(day.planned(), 105);
        assert_eq!(day.done_count(), 2);
        assert_eq!(Day::default().score(), 0);
    }

    #[test]
    fn status_cycle() {
        assert_eq!(Status::Todo.next(), Status::Doing);
        assert_eq!(Status::Doing.next(), Status::Done);
        assert_eq!(Status::Done.next(), Status::Todo);
    }

    #[test]
    fn json_format_matches_spec() {
        let json = r#"{
          "version": 1,
          "days": {
            "2026-12-04": {
              "tasks": [
                { "id": "p81xq0", "title": "Migration pipeline CI", "points": 40, "status": "doing" }
              ]
            }
          }
        }"#;
        let data: Data = serde_json::from_str(json).unwrap();
        let date = NaiveDate::from_ymd_opt(2026, 12, 4).unwrap();
        assert_eq!(data.days[&date].tasks[0].status, Status::Doing);

        let back = serde_json::to_value(&data).unwrap();
        assert_eq!(back["days"]["2026-12-04"]["tasks"][0]["status"], "doing");
    }

    #[test]
    fn validate_rejects_duplicates_and_zero_points() {
        let d1 = NaiveDate::from_ymd_opt(2026, 12, 3).unwrap();
        let d2 = NaiveDate::from_ymd_opt(2026, 12, 4).unwrap();
        let mut data = Data::default();
        data.days.insert(
            d1,
            Day {
                tasks: vec![task("a", 1, Status::Done)],
            },
        );
        data.days.insert(
            d2,
            Day {
                tasks: vec![task("a", 1, Status::Todo)],
            },
        );
        assert!(data.validate().unwrap_err().contains("dupliqué"));

        data.days.get_mut(&d2).unwrap().tasks[0].id = "b".into();
        assert!(data.validate().is_ok());

        data.days.get_mut(&d2).unwrap().tasks[0].points = 0;
        assert!(data.validate().unwrap_err().contains("points"));
    }
}
