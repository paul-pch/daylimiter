use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use chrono::NaiveDate;
use serde::Deserialize;

use crate::error::{Error, Result};
use crate::id;
use crate::model::{Data, FORMAT_VERSION, Status, Task};
use crate::rules::{normalize_title, purge, rollover, trend, validate_points};
use crate::view::{DaySummary, DayView, LaterView, Overview};

const APP_DIR: &str = "daylimiter";
const FILE_NAME: &str = "tasks.json";

/// `$XDG_DATA_HOME/daylimiter/tasks.json`, à défaut `~/.local/share/daylimiter/tasks.json`.
pub fn default_data_path() -> Result<PathBuf> {
    let non_empty = |k: &str| {
        std::env::var_os(k)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    non_empty("XDG_DATA_HOME")
        .filter(|p| p.is_absolute())
        .or_else(|| non_empty("HOME").map(|h| h.join(".local").join("share")))
        .map(|d| d.join(APP_DIR).join(FILE_NAME))
        .ok_or(Error::NoDataDir)
}

/// Création d'une tâche, telle que reçue d'un client (non validée).
#[derive(Debug, Clone)]
pub struct NewTask {
    pub title: String,
    pub points: i64,
    pub status: Status,
}

/// Modification partielle d'une tâche (non validée).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TaskPatch {
    pub title: Option<String>,
    pub points: Option<i64>,
    pub status: Option<Status>,
}

/// État en mémoire + fichier de persistance. Le processus qui détient le
/// `Store` est le seul écrivain du fichier.
///
/// Toute mutation : rollover → modification → purge → écriture atomique ;
/// l'état mémoire n'est remplacé que si l'écriture réussit.
#[derive(Debug)]
pub struct Store {
    path: PathBuf,
    data: Data,
}

impl Store {
    /// Charge le fichier. Absent → état vide (créé à la première écriture).
    /// Invalide ou de version inconnue → erreur, le fichier n'est pas touché.
    pub fn open(path: impl Into<PathBuf>) -> Result<Self> {
        let path = path.into();
        if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
            fs::create_dir_all(dir).map_err(Error::io(dir))?;
        }
        let data = match fs::read(&path) {
            Ok(bytes) => parse(&path, &bytes)?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => Data::default(),
            Err(e) => return Err(Error::io(&path)(e)),
        };
        Ok(Self { path, data })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn data(&self) -> &Data {
        &self.data
    }

    /// Crée le bloc `today` s'il manque (rollover + purge + écriture).
    /// Retourne `true` si un rollover a eu lieu.
    pub fn ensure_today(&mut self, today: NaiveDate) -> Result<bool> {
        if self.data.days.contains_key(&today) {
            return Ok(false);
        }
        self.mutate(today, |_| Ok(()))?;
        Ok(true)
    }

    pub fn add_task(&mut self, today: NaiveDate, new: NewTask) -> Result<Task> {
        let title = normalize_title(&new.title)?;
        let points = validate_points(new.points)?;
        self.mutate(today, |data| {
            let task = Task {
                id: id::generate(&mut data.all_ids()),
                title,
                points,
                status: new.status,
            };
            data.days.entry(today).or_default().tasks.push(task.clone());
            Ok(task)
        })
    }

    pub fn update_task(&mut self, today: NaiveDate, id: &str, patch: TaskPatch) -> Result<Task> {
        let title = patch.title.as_deref().map(normalize_title).transpose()?;
        let points = patch.points.map(validate_points).transpose()?;
        self.mutate(today, |data| {
            let task = today_task(data, today, id)?;
            if let Some(title) = title {
                task.title = title;
            }
            if let Some(points) = points {
                task.points = points;
            }
            if let Some(status) = patch.status {
                task.status = status;
            }
            Ok(task.clone())
        })
    }

    /// Reporte une tâche du jour « à plus tard » (statut remis à `todo`).
    pub fn defer_task(&mut self, today: NaiveDate, id: &str) -> Result<Task> {
        self.mutate(today, |data| {
            let mut task = take_today_task(data, today, id)?;
            task.status = Status::Todo;
            data.later.push(task.clone());
            Ok(task)
        })
    }

    /// Remet une tâche « plus tard » sur le jour courant.
    pub fn restore_task(&mut self, today: NaiveDate, id: &str) -> Result<Task> {
        self.mutate(today, |data| {
            let i = data
                .later
                .iter()
                .position(|t| t.id == id)
                .ok_or_else(|| Error::LaterTaskNotFound(id.to_owned()))?;
            let task = data.later.remove(i);
            data.days.entry(today).or_default().tasks.push(task.clone());
            Ok(task)
        })
    }

    /// File « plus tard ».
    pub fn later(&self) -> LaterView {
        LaterView {
            planned: self.data.later.iter().map(|t| t.points).sum(),
            tasks: self.data.later.clone(),
        }
    }

    /// Supprime une tâche du jour ou de la file « plus tard ».
    pub fn delete_task(&mut self, today: NaiveDate, id: &str) -> Result<Task> {
        self.mutate(today, |data| {
            if let Some(i) = data.later.iter().position(|t| t.id == id) {
                return Ok(data.later.remove(i));
            }
            let removed = today_task(data, today, id)?.clone();
            data.days
                .get_mut(&today)
                .expect("today_task garantit le bloc")
                .tasks
                .retain(|t| t.id != id);
            Ok(removed)
        })
    }

    /// Vue d'un jour existant.
    pub fn day(&self, today: NaiveDate, date: NaiveDate) -> Result<DayView> {
        let day = self.data.days.get(&date).ok_or(Error::DayNotFound(date))?;
        Ok(DayView {
            date,
            readonly: date != today,
            score: day.score(),
            planned: day.planned(),
            tasks: day.tasks.clone(),
        })
    }

    /// Liste des jours conservés + tendance.
    pub fn overview(&self, today: NaiveDate) -> Overview {
        Overview {
            today,
            days: self
                .data
                .days
                .iter()
                .map(|(date, day)| DaySummary {
                    date: *date,
                    score: day.score(),
                    planned: day.planned(),
                })
                .collect(),
            trend: trend(&self.data, today),
            later: self.data.later.len(),
        }
    }

    /// Applique `f` sur une copie ; ne remplace l'état que si l'écriture réussit.
    fn mutate<T>(&mut self, today: NaiveDate, f: impl FnOnce(&mut Data) -> Result<T>) -> Result<T> {
        let mut next = self.data.clone();
        rollover(&mut next, today);
        let out = f(&mut next)?;
        purge(&mut next, today);
        write_atomic(&self.path, &next)?;
        self.data = next;
        Ok(out)
    }
}

fn parse(path: &Path, bytes: &[u8]) -> Result<Data> {
    let invalid = |reason: String| Error::InvalidFile {
        path: path.to_owned(),
        reason,
    };

    #[derive(Deserialize)]
    struct Probe {
        version: u32,
    }
    let probe: Probe = serde_json::from_slice(bytes).map_err(|e| invalid(e.to_string()))?;
    if probe.version != FORMAT_VERSION {
        return Err(Error::UnsupportedVersion {
            found: probe.version,
            expected: FORMAT_VERSION,
        });
    }

    let data: Data = serde_json::from_slice(bytes).map_err(|e| invalid(e.to_string()))?;
    data.validate().map_err(invalid)?;
    Ok(data)
}

/// `tasks.json.tmp` → fsync → rename → fsync du dossier.
fn write_atomic(path: &Path, data: &Data) -> Result<()> {
    let tmp = sibling(path, ".tmp");
    let mut json = serde_json::to_vec_pretty(data).expect("Data est toujours sérialisable");
    json.push(b'\n');

    let mut file = File::create(&tmp).map_err(Error::io(&tmp))?;
    file.write_all(&json).map_err(Error::io(&tmp))?;
    file.sync_all().map_err(Error::io(&tmp))?;
    drop(file);

    fs::rename(&tmp, path).map_err(Error::io(path))?;

    // Durabilité du rename : fsync du dossier parent (best effort).
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty())
        && let Ok(dir) = File::open(dir)
    {
        let _ = dir.sync_all();
    }
    Ok(())
}

fn sibling(path: &Path, suffix: &str) -> PathBuf {
    let mut name: OsString = path.file_name().unwrap_or_default().to_owned();
    name.push(suffix);
    path.with_file_name(name)
}

/// Retire la tâche `id` de `today` et la renvoie.
fn take_today_task(data: &mut Data, today: NaiveDate, id: &str) -> Result<Task> {
    today_task(data, today, id)?;
    let tasks = &mut data
        .days
        .get_mut(&today)
        .expect("today_task garantit le bloc")
        .tasks;
    let i = tasks.iter().position(|t| t.id == id).expect("présente");
    Ok(tasks.remove(i))
}

/// Tâche `id` de `today`, ou erreur explicite (inconnue / jour passé).
fn today_task<'a>(data: &'a mut Data, today: NaiveDate, id: &str) -> Result<&'a mut Task> {
    if let Some((date, _)) = data.find_task(id)
        && date != today
    {
        return Err(Error::NotEditable {
            id: id.to_owned(),
            date,
            today,
        });
    }
    data.days
        .get_mut(&today)
        .and_then(|d| d.tasks.iter_mut().find(|t| t.id == id))
        .ok_or_else(|| Error::TaskNotFound(id.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tmp_path_is_a_sibling() {
        assert_eq!(
            sibling(Path::new("/x/tasks.json"), ".tmp"),
            PathBuf::from("/x/tasks.json.tmp")
        );
    }
}
