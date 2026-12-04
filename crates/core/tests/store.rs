use std::fs;
use std::sync::{Arc, Barrier};
use std::thread;

use chrono::NaiveDate;
use daylimiter_core::{Error, Status, Store, TaskPatch};

fn date(d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 12, d).unwrap()
}

fn temp_store() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::new(dir.path().join("sub").join("tasks.json"));
    (dir, store)
}

#[test]
fn missing_file_reads_empty_and_is_created_on_write() {
    let (_dir, store) = temp_store();
    assert!(store.load().unwrap().days.is_empty());
    assert!(!store.path().exists());

    store.add_task(date(4), "Doc", 15, Status::Todo).unwrap();
    assert!(store.path().exists());
    assert!(!store.path().with_file_name("tasks.json.tmp").exists());
}

#[test]
fn crud_on_today() {
    let (_dir, store) = temp_store();
    let today = date(4);
    let t = store
        .add_task(today, "  Revue PR terraform ", 20, Status::Todo)
        .unwrap();
    assert_eq!(t.title, "Revue PR terraform");

    let patch = TaskPatch {
        status: Some(Status::Done),
        points: Some(25),
        ..Default::default()
    };
    let t = store.update_task(today, &t.id, patch).unwrap();
    assert_eq!((t.points, t.status), (25, Status::Done));

    let data = store.load().unwrap();
    assert_eq!(data.days[&today].score(), 25);

    store.delete_task(today, &t.id).unwrap();
    assert!(store.load().unwrap().days[&today].tasks.is_empty());
}

#[test]
fn invalid_input_is_rejected_without_write() {
    let (_dir, store) = temp_store();
    assert!(matches!(
        store.add_task(date(4), "x", 0, Status::Todo),
        Err(Error::InvalidPoints(0))
    ));
    assert!(matches!(
        store.add_task(date(4), "  ", 10, Status::Todo),
        Err(Error::EmptyTitle)
    ));
    assert!(matches!(
        store.update_task(date(4), "nope00", TaskPatch::default()),
        Err(Error::TaskNotFound(_))
    ));
    assert!(!store.path().exists());
}

#[test]
fn past_days_are_read_only_and_rollover_happens_on_write() {
    let (_dir, store) = temp_store();
    let friday = date(4);
    let monday = date(7);
    let open = store
        .add_task(friday, "Migration CI", 40, Status::Doing)
        .unwrap();
    let done = store
        .add_task(friday, "Revue PR", 20, Status::Done)
        .unwrap();

    let err = store
        .update_task(monday, &open.id, TaskPatch::default())
        .unwrap_err();
    match err {
        Error::NotEditable { date, today, .. } => assert_eq!((date, today), (friday, monday)),
        other => panic!("{other}"),
    }
    assert!(matches!(
        store.delete_task(monday, &done.id),
        Err(Error::NotEditable { .. })
    ));

    // L'erreur n'a rien écrit : lundi n'existe pas encore.
    assert!(!store.load().unwrap().days.contains_key(&monday));

    let data = store.ensure_today(monday).unwrap();
    let carried = &data.days[&monday].tasks;
    assert_eq!(carried.len(), 1);
    assert_eq!(carried[0].title, "Migration CI");
    assert_ne!(carried[0].id, open.id);
    assert_eq!(data.days[&friday].tasks.len(), 2);
}

#[test]
fn ensure_today_does_not_rewrite_existing_day() {
    let (_dir, store) = temp_store();
    store.ensure_today(date(4)).unwrap();
    let before = fs::metadata(store.path()).unwrap().modified().unwrap();
    store.ensure_today(date(4)).unwrap();
    let after = fs::metadata(store.path()).unwrap().modified().unwrap();
    assert_eq!(before, after);
}

#[test]
fn purge_runs_on_write() {
    let (_dir, store) = temp_store();
    store.add_task(date(1), "vieux", 10, Status::Done).unwrap();
    store.add_task(date(20), "neuf", 10, Status::Todo).unwrap();
    let days: Vec<_> = store.load().unwrap().days.into_keys().collect();
    assert_eq!(days, vec![date(20)]);
}

#[test]
fn invalid_file_is_never_overwritten() {
    let (_dir, store) = temp_store();
    fs::create_dir_all(store.path().parent().unwrap()).unwrap();
    fs::write(store.path(), b"{ pas du json").unwrap();

    assert!(matches!(store.load(), Err(Error::InvalidFile { .. })));
    assert!(matches!(
        store.add_task(date(4), "x", 10, Status::Todo),
        Err(Error::InvalidFile { .. })
    ));
    assert_eq!(fs::read(store.path()).unwrap(), b"{ pas du json");
}

#[test]
fn unknown_version_is_refused() {
    let (_dir, store) = temp_store();
    fs::create_dir_all(store.path().parent().unwrap()).unwrap();
    fs::write(store.path(), br#"{"version": 2, "days": {}}"#).unwrap();
    assert!(matches!(
        store.load(),
        Err(Error::UnsupportedVersion {
            found: 2,
            expected: 1
        })
    ));
}

#[test]
fn concurrent_writers_lose_nothing() {
    const THREADS: usize = 8;
    const PER_THREAD: usize = 25;

    let (_dir, store) = temp_store();
    let today = date(4);
    let barrier = Arc::new(Barrier::new(THREADS));

    let handles: Vec<_> = (0..THREADS)
        .map(|n| {
            // Un Store (donc un handle de lock) par thread, comme deux binaires.
            let store = Store::new(store.path());
            let barrier = Arc::clone(&barrier);
            thread::spawn(move || {
                barrier.wait();
                for i in 0..PER_THREAD {
                    store
                        .add_task(today, &format!("t{n}-{i}"), 1, Status::Done)
                        .unwrap();
                    // Lecture concurrente : le fichier doit toujours être valide.
                    store.load().unwrap();
                }
            })
        })
        .collect();
    for h in handles {
        h.join().unwrap();
    }

    let day = &store.load().unwrap().days[&today];
    assert_eq!(day.tasks.len(), THREADS * PER_THREAD);
    assert_eq!(day.score() as usize, THREADS * PER_THREAD);
}
