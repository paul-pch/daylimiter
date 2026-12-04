use std::ffi::OsString;
use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use chrono::NaiveDate;
use serde::Deserialize;

use crate::error::{Error, Result};
use crate::id;
use crate::model::{Data, FORMAT_VERSION, Status, Task};
use crate::rules::{normalize_title, purge, rollover};

/// Variable d'environnement qui surcharge l'emplacement du fichier.
pub const ENV_FILE: &str = "DAYLIMITER_FILE";

const APP_DIR: &str = "daylimiter";
const FILE_NAME: &str = "tasks.json";
const LOCK_TIMEOUT: Duration = Duration::from_secs(2);
const LOCK_RETRY: Duration = Duration::from_millis(50);
const RENAME_ATTEMPTS: u32 = 10;
const RENAME_RETRY: Duration = Duration::from_millis(20);

/// Modification partielle d'une tâche.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TaskPatch {
    pub title: Option<String>,
    pub points: Option<u32>,
    pub status: Option<Status>,
}

/// Accès au fichier de données. Toute écriture passe par [`Store::mutate`] :
/// lock → relecture → rollover → modification → purge → écriture atomique.
#[derive(Debug, Clone)]
pub struct Store {
    path: PathBuf,
    lock_timeout: Duration,
}

impl Store {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            lock_timeout: LOCK_TIMEOUT,
        }
    }

    /// `$DAYLIMITER_FILE` si définie, sinon `<config_dir>/daylimiter/tasks.json`.
    pub fn from_env() -> Result<Self> {
        match std::env::var_os(ENV_FILE).filter(|v| !v.is_empty()) {
            Some(path) => Ok(Self::new(path)),
            None => Self::default_path().map(Self::new),
        }
    }

    pub fn default_path() -> Result<PathBuf> {
        dirs::config_dir()
            .map(|d| d.join(APP_DIR).join(FILE_NAME))
            .ok_or(Error::NoConfigDir)
    }

    pub fn with_lock_timeout(mut self, timeout: Duration) -> Self {
        self.lock_timeout = timeout;
        self
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn lock_path(&self) -> PathBuf {
        sibling(&self.path, ".lock")
    }

    fn tmp_path(&self) -> PathBuf {
        sibling(&self.path, ".tmp")
    }

    /// Lecture seule, sans lock (le rename garantit un fichier complet).
    /// Fichier absent → données vides.
    pub fn load(&self) -> Result<Data> {
        let bytes = match fs::read(&self.path) {
            Ok(b) => b,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Data::default()),
            Err(e) => return Err(Error::io(&self.path)(e)),
        };
        self.parse(&bytes)
    }

    fn parse(&self, bytes: &[u8]) -> Result<Data> {
        let invalid = |reason: String| Error::InvalidFile {
            path: self.path.clone(),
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

    /// Applique `f` sous lock, sur l'état relu depuis le disque. Si `f` échoue,
    /// rien n'est écrit.
    pub fn mutate<T>(&self, today: NaiveDate, f: impl FnOnce(&mut Data) -> Result<T>) -> Result<T> {
        if let Some(dir) = self.path.parent().filter(|d| !d.as_os_str().is_empty()) {
            fs::create_dir_all(dir).map_err(Error::io(dir))?;
        }
        let _lock = self.lock()?;
        let mut data = self.load()?;
        rollover(&mut data, today);
        let out = f(&mut data)?;
        purge(&mut data, today);
        self.write_atomic(&data)?;
        Ok(out)
    }

    /// Garantit l'existence du bloc `today` (rollover + purge). N'écrit que si
    /// le bloc manque : appelable à chaque rechargement sans boucle d'écriture.
    pub fn ensure_today(&self, today: NaiveDate) -> Result<Data> {
        let data = self.load()?;
        if data.days.contains_key(&today) {
            return Ok(data);
        }
        self.mutate(today, |data| Ok(data.clone()))
    }

    pub fn add_task(
        &self,
        today: NaiveDate,
        title: &str,
        points: u32,
        status: Status,
    ) -> Result<Task> {
        let title = normalize_title(title)?;
        let points = check_points(points)?;
        self.mutate(today, |data| {
            let mut taken = data.all_ids();
            let task = Task {
                id: id::generate(&mut taken),
                title,
                points,
                status,
            };
            data.days.entry(today).or_default().tasks.push(task.clone());
            Ok(task)
        })
    }

    pub fn update_task(&self, today: NaiveDate, id: &str, patch: TaskPatch) -> Result<Task> {
        let title = patch.title.as_deref().map(normalize_title).transpose()?;
        let points = patch.points.map(check_points).transpose()?;
        self.mutate(today, |data| {
            let idx = today_index(data, today, id)?;
            let task = &mut data.days.get_mut(&today).expect("rollover").tasks[idx];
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

    pub fn delete_task(&self, today: NaiveDate, id: &str) -> Result<Task> {
        self.mutate(today, |data| {
            let idx = today_index(data, today, id)?;
            Ok(data
                .days
                .get_mut(&today)
                .expect("rollover")
                .tasks
                .remove(idx))
        })
    }

    fn lock(&self) -> Result<LockGuard> {
        let path = self.lock_path();
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(&path)
            .map_err(Error::io(&path))?;

        let start = Instant::now();
        loop {
            match file.try_lock() {
                Ok(()) => return Ok(LockGuard(file)),
                Err(TryLockError::WouldBlock) if start.elapsed() < self.lock_timeout => {
                    thread::sleep(LOCK_RETRY);
                }
                Err(TryLockError::WouldBlock) => {
                    return Err(Error::LockTimeout {
                        path,
                        timeout_ms: self.lock_timeout.as_millis(),
                    });
                }
                Err(TryLockError::Error(e)) => return Err(Error::io(&path)(e)),
            }
        }
    }

    fn write_atomic(&self, data: &Data) -> Result<()> {
        let tmp = self.tmp_path();
        let mut json = serde_json::to_vec_pretty(data).expect("Data est toujours sérialisable");
        json.push(b'\n');

        let mut file = File::create(&tmp).map_err(Error::io(&tmp))?;
        file.write_all(&json).map_err(Error::io(&tmp))?;
        file.sync_all().map_err(Error::io(&tmp))?;
        drop(file);

        // Sous Windows, le rename peut échouer brièvement si un autre process
        // (antivirus, indexeur, lecteur) tient le fichier cible ouvert.
        let mut attempt = 1;
        loop {
            match fs::rename(&tmp, &self.path) {
                Ok(()) => return Ok(()),
                Err(e)
                    if attempt < RENAME_ATTEMPTS && e.kind() == io::ErrorKind::PermissionDenied =>
                {
                    attempt += 1;
                    thread::sleep(RENAME_RETRY);
                }
                Err(e) => return Err(Error::io(&self.path)(e)),
            }
        }
    }
}

/// Lock exclusif relâché à la fermeture du fichier.
struct LockGuard(File);

impl Drop for LockGuard {
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}

fn sibling(path: &Path, suffix: &str) -> PathBuf {
    let mut name: OsString = path.file_name().unwrap_or_default().to_owned();
    name.push(suffix);
    path.with_file_name(name)
}

fn check_points(points: u32) -> Result<u32> {
    if points == 0 {
        Err(Error::InvalidPoints(0))
    } else {
        Ok(points)
    }
}

/// Index de la tâche `id` dans `today`, ou erreur explicite.
fn today_index(data: &Data, today: NaiveDate, id: &str) -> Result<usize> {
    if let Some(idx) = data
        .days
        .get(&today)
        .and_then(|d| d.tasks.iter().position(|t| t.id == id))
    {
        return Ok(idx);
    }
    match data.find_task(id) {
        Some((date, _)) => Err(Error::NotEditable {
            id: id.to_owned(),
            date,
            today,
        }),
        None => Err(Error::TaskNotFound(id.to_owned())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sibling_paths() {
        let store = Store::new("/x/tasks.json");
        assert_eq!(store.lock_path(), PathBuf::from("/x/tasks.json.lock"));
        assert_eq!(store.tmp_path(), PathBuf::from("/x/tasks.json.tmp"));
    }

    #[test]
    fn lock_timeout_is_reported() {
        let dir = tempfile::tempdir().unwrap();
        let store =
            Store::new(dir.path().join("tasks.json")).with_lock_timeout(Duration::from_millis(150));
        let held = store.lock().unwrap();

        let start = Instant::now();
        let err = store.lock().err().expect("le lock doit être refusé");
        assert!(matches!(err, Error::LockTimeout { .. }), "{err}");
        assert!(start.elapsed() >= Duration::from_millis(150));

        drop(held);
        assert!(store.lock().is_ok());
    }
}
