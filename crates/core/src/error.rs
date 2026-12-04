//! Errors of the core crate. Messages are written to be actionable by a human or an AI client.

use chrono::NaiveDate;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(
        "lock timeout: tasks.json is busy (another writer held the lock for more than 2 s); retry shortly"
    )]
    LockTimeout,
    #[error("tasks.json is not valid JSON and was left untouched: {0}")]
    InvalidFile(String),
    #[error("tasks.json has unsupported version {0} (expected 1) and was left untouched")]
    UnsupportedVersion(u32),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("unknown task id {0}: list today's tasks to get valid ids")]
    UnknownTask(String),
    #[error("task {id} belongs to {date}, which is read-only; only today's tasks can be modified")]
    PastDay { id: String, date: NaiveDate },
    #[error("invalid title: it must not be empty")]
    InvalidTitle,
    #[error(
        "invalid points: must be an integer greater than 0 (100 points = one full day of work)"
    )]
    InvalidPoints,
    #[error("cannot find the user configuration directory; set DAYPOINTS_FILE")]
    NoHomeDir,
}

pub type Result<T> = std::result::Result<T, Error>;
