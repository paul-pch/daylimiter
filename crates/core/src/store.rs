//! Storage of `tasks.json`: lock-free reads, locked atomic writes (SPEC §5).

use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use chrono::NaiveDate;

use crate::model::{CURRENT_VERSION, Data};
use crate::rules::{purge, rollover};
use crate::{Error, Result};

/// Environment variable overriding the location of `tasks.json`.
pub const FILE_ENV: &str = "DAYPOINTS_FILE";

const LOCK_RETRY: Duration = Duration::from_millis(50);
const LOCK_TIMEOUT: Duration = Duration::from_secs(2);

/// Handle on one `tasks.json` file. Cheap to create, holds no open file.
#[derive(Clone, Debug)]
pub struct Store {
    path: PathBuf,
}

impl Store {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Store { path: path.into() }
    }

    /// `DAYPOINTS_FILE` if set, else `<config_dir>/daypoints/tasks.json`.
    pub fn from_env() -> Result<Self> {
        if let Some(path) = std::env::var_os(FILE_ENV).filter(|p| !p.is_empty()) {
            return Ok(Store::new(path));
        }
        let dir = dirs::config_dir().ok_or(Error::NoHomeDir)?;
        Ok(Store::new(dir.join("daypoints").join("tasks.json")))
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn sibling(&self, suffix: &str) -> PathBuf {
        let mut name = self.path.file_name().unwrap_or_default().to_os_string();
        name.push(suffix);
        self.path.with_file_name(name)
    }

    /// Reads the file without locking (writes are atomic renames).
    /// A missing file is an empty data set.
    pub fn load(&self) -> Result<Data> {
        let bytes = match fs::read(&self.path) {
            Ok(b) => b,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Data::default()),
            Err(e) => return Err(e.into()),
        };
        let value: serde_json::Value =
            serde_json::from_slice(&bytes).map_err(|e| Error::InvalidFile(e.to_string()))?;
        if let Some(v) = value.get("version").and_then(|v| v.as_u64())
            && v != u64::from(CURRENT_VERSION)
        {
            return Err(Error::UnsupportedVersion(
                u32::try_from(v).unwrap_or(u32::MAX),
            ));
        }
        serde_json::from_value(value).map_err(|e| Error::InvalidFile(e.to_string()))
    }

    /// Runs one write: lock, reread, rollover, `f`, purge, atomic write, unlock.
    /// Nothing is written if any step (including `f`) fails.
    pub fn update<T>(&self, today: NaiveDate, f: impl FnOnce(&mut Data) -> Result<T>) -> Result<T> {
        if let Some(dir) = self.path.parent().filter(|d| !d.as_os_str().is_empty()) {
            fs::create_dir_all(dir)?;
        }
        let lock = self.acquire_lock()?;
        let mut data = self.load()?;
        rollover(&mut data, today, &mut rand::rng());
        let out = f(&mut data)?;
        purge(&mut data);
        self.write_atomic(&data)?;
        drop(lock);
        Ok(out)
    }

    fn acquire_lock(&self) -> Result<File> {
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(self.sibling(".lock"))?;
        let start = Instant::now();
        loop {
            match file.try_lock() {
                Ok(()) => return Ok(file),
                Err(TryLockError::WouldBlock) if start.elapsed() < LOCK_TIMEOUT => {
                    thread::sleep(LOCK_RETRY)
                }
                Err(TryLockError::WouldBlock) => return Err(Error::LockTimeout),
                Err(TryLockError::Error(e)) => return Err(e.into()),
            }
        }
    }

    fn write_atomic(&self, data: &Data) -> Result<()> {
        let tmp = self.sibling(".tmp");
        let json = serde_json::to_vec_pretty(data).map_err(std::io::Error::other)?;
        let mut file = File::create(&tmp)?;
        file.write_all(&json)?;
        file.write_all(b"\n")?;
        file.sync_all()?;
        drop(file);
        fs::rename(&tmp, &self.path)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Error;
    use crate::model::{Day, Status, Task};
    use crate::rules::RETENTION_DAYS;
    use chrono::NaiveDate;
    use std::fs::{self, File};
    use std::time::{Duration, Instant};

    fn d(day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, day).unwrap()
    }

    fn temp_store() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path().join("sub").join("tasks.json"));
        (dir, store)
    }

    fn push(data: &mut Data, day: NaiveDate, id: &str) {
        data.days.entry(day).or_default().tasks.push(Task {
            id: id.into(),
            title: id.into(),
            points: 10,
            status: Status::Todo,
        });
    }

    #[test]
    fn load_missing_file_returns_empty() {
        let (_dir, store) = temp_store();
        assert_eq!(store.load().unwrap(), Data::default());
    }

    #[test]
    fn update_creates_file_and_dirs() {
        let (_dir, store) = temp_store();
        store
            .update(d(4), |data| {
                push(data, d(4), "aaaaaa");
                Ok(())
            })
            .unwrap();
        assert!(store.path().exists());
        assert_eq!(store.load().unwrap().days[&d(4)].tasks.len(), 1);
    }

    #[test]
    fn update_rejects_invalid_json_and_leaves_file() {
        let (_dir, store) = temp_store();
        fs::create_dir_all(store.path().parent().unwrap()).unwrap();
        fs::write(store.path(), "{oops").unwrap();
        let err = store.update(d(4), |_| Ok(())).unwrap_err();
        assert!(matches!(err, Error::InvalidFile(_)), "{err:?}");
        assert!(matches!(store.load(), Err(Error::InvalidFile(_))));
        assert_eq!(fs::read_to_string(store.path()).unwrap(), "{oops");
    }

    #[test]
    fn update_rejects_unknown_version() {
        let (_dir, store) = temp_store();
        fs::create_dir_all(store.path().parent().unwrap()).unwrap();
        let content = r#"{"version":2,"days":{}}"#;
        fs::write(store.path(), content).unwrap();
        let err = store.update(d(4), |_| Ok(())).unwrap_err();
        assert!(matches!(err, Error::UnsupportedVersion(2)), "{err:?}");
        assert_eq!(fs::read_to_string(store.path()).unwrap(), content);
    }

    #[test]
    fn closure_error_writes_nothing() {
        let (_dir, store) = temp_store();
        let r: Result<()> = store.update(d(4), |data| {
            push(data, d(4), "aaaaaa");
            Err(Error::InvalidTitle)
        });
        assert!(r.is_err());
        assert!(!store.path().exists());
    }

    #[test]
    fn lock_timeout_when_held() {
        let (_dir, store) = temp_store();
        fs::create_dir_all(store.path().parent().unwrap()).unwrap();
        let holder = File::create(store.path().with_extension("json.lock")).unwrap();
        holder.lock().unwrap();
        let start = Instant::now();
        let err = store.update(d(4), |_| Ok(())).unwrap_err();
        let elapsed = start.elapsed();
        assert!(matches!(err, Error::LockTimeout), "{err:?}");
        assert!(
            elapsed >= Duration::from_millis(1900) && elapsed < Duration::from_secs(3),
            "{elapsed:?}"
        );
    }

    #[test]
    fn stale_lock_file_does_not_block() {
        let (_dir, store) = temp_store();
        fs::create_dir_all(store.path().parent().unwrap()).unwrap();
        fs::write(store.path().with_extension("json.lock"), "").unwrap();
        store.update(d(4), |_| Ok(())).unwrap();
    }

    #[test]
    fn update_runs_rollover_and_purge() {
        let (_dir, store) = temp_store();
        let mut seed = Data::default();
        for day in 1..=20 {
            let date = NaiveDate::from_ymd_opt(2026, 11, day).unwrap();
            seed.days.insert(date, Day::default());
        }
        push(
            &mut seed,
            NaiveDate::from_ymd_opt(2026, 11, 20).unwrap(),
            "carry0",
        );
        fs::create_dir_all(store.path().parent().unwrap()).unwrap();
        fs::write(store.path(), serde_json::to_string(&seed).unwrap()).unwrap();

        store.update(d(4), |_| Ok(())).unwrap();
        let data = store.load().unwrap();
        assert_eq!(data.days.len(), RETENTION_DAYS);
        assert_eq!(data.days[&d(4)].tasks[0].title, "carry0");
    }

    #[test]
    fn update_returns_closure_value() {
        let (_dir, store) = temp_store();
        assert_eq!(store.update(d(4), |_| Ok(7)).unwrap(), 7);
    }

    #[test]
    fn from_env_uses_daypoints_file() {
        // SAFETY: only this test touches DAYPOINTS_FILE in this binary.
        unsafe { std::env::set_var("DAYPOINTS_FILE", "/x/y/tasks.json") };
        assert_eq!(
            Store::from_env().unwrap().path(),
            Path::new("/x/y/tasks.json")
        );
        unsafe { std::env::remove_var("DAYPOINTS_FILE") };
    }
}
