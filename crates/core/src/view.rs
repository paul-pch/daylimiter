use chrono::NaiveDate;
use serde::Serialize;

use crate::model::Task;
use crate::rules::Trend;

/// Un jour tel qu'exposé aux clients (REST `GET /api/days/{date}`, MCP `list_tasks`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DayView {
    pub date: NaiveDate,
    /// `true` pour tout jour autre que `today`.
    pub readonly: bool,
    pub score: u32,
    pub planned: u32,
    pub tasks: Vec<Task>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct DaySummary {
    pub date: NaiveDate,
    pub score: u32,
    pub planned: u32,
}

/// Vue d'ensemble (REST `GET /api/days`, MCP `list_days`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Overview {
    pub today: NaiveDate,
    pub days: Vec<DaySummary>,
    pub trend: Trend,
    /// Nombre de tâches reportées « plus tard ».
    pub later: usize,
}

/// File « plus tard » (REST `GET /api/later`, MCP `list_later`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LaterView {
    pub planned: u32,
    pub tasks: Vec<Task>,
}
