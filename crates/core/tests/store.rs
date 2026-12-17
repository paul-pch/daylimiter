use std::fs;

use chrono::NaiveDate;
use daylimiter_core::{Error, ErrorKind, NewTask, Status, Store, TaskPatch};

fn date(d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 12, d).unwrap()
}

fn new(title: &str, points: i64, status: Status) -> NewTask {
    NewTask {
        title: title.into(),
        points,
        status,
    }
}

fn temp_store() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path().join("sub").join("tasks.json")).unwrap();
    (dir, store)
}

#[test]
fn missing_file_opens_empty_and_is_created_on_write() {
    let (_dir, mut store) = temp_store();
    assert!(store.data().days.is_empty());
    assert!(store.path().parent().unwrap().is_dir());
    assert!(!store.path().exists());

    store
        .add_task(date(9), new("Doc", 15, Status::Todo))
        .unwrap();
    assert!(store.path().exists());
    assert!(!store.path().with_file_name("tasks.json.tmp").exists());
}

#[test]
fn crud_on_today() {
    let (_dir, mut store) = temp_store();
    let today = date(9);
    let t = store
        .add_task(today, new("  Revue PR terraform ", 20, Status::Todo))
        .unwrap();
    assert_eq!(t.title, "Revue PR terraform");

    let patch = TaskPatch {
        status: Some(Status::Done),
        points: Some(25),
        ..Default::default()
    };
    let t = store.update_task(today, &t.id, patch).unwrap();
    assert_eq!((t.points, t.status), (25, Status::Done));
    assert_eq!(store.day(today, today).unwrap().score, 25);

    store.delete_task(today, &t.id).unwrap();
    assert!(store.day(today, today).unwrap().tasks.is_empty());
}

#[test]
fn invalid_input_is_rejected_without_write() {
    let (_dir, mut store) = temp_store();
    let today = date(9);
    let err = store
        .add_task(today, new("x", 0, Status::Todo))
        .unwrap_err();
    assert!(matches!(err, Error::InvalidPoints(0)));
    assert_eq!(err.kind(), ErrorKind::InvalidInput);
    assert!(matches!(
        store.add_task(today, new("  ", 10, Status::Todo)),
        Err(Error::EmptyTitle)
    ));
    assert!(matches!(
        store.update_task(today, "nope00", TaskPatch::default()),
        Err(Error::TaskNotFound(_))
    ));
    assert!(!store.path().exists());
}

#[test]
fn persistence_roundtrip() {
    let (_dir, mut store) = temp_store();
    store
        .add_task(date(9), new("A", 30, Status::Doing))
        .unwrap();
    store.add_task(date(9), new("B", 10, Status::Done)).unwrap();
    let reopened = Store::open(store.path()).unwrap();
    assert_eq!(reopened.data(), store.data());
}

#[test]
fn write_failure_leaves_memory_untouched() {
    let (_dir, mut store) = temp_store();
    store.add_task(date(9), new("A", 30, Status::Todo)).unwrap();
    let before = store.data().clone();

    // Un dossier à la place du fichier temporaire fait échouer l'écriture.
    fs::create_dir(store.path().with_file_name("tasks.json.tmp")).unwrap();
    let err = store
        .add_task(date(9), new("B", 10, Status::Todo))
        .unwrap_err();
    assert_eq!(err.kind(), ErrorKind::Storage);
    assert_eq!(store.data(), &before);
}

#[test]
fn past_days_are_read_only_and_rollover_happens_on_ensure() {
    let (_dir, mut store) = temp_store();
    let friday = date(4);
    let monday = date(7);
    let open = store
        .add_task(friday, new("Migration CI", 40, Status::Doing))
        .unwrap();
    let done = store
        .add_task(friday, new("Revue PR", 20, Status::Done))
        .unwrap();

    let err = store
        .update_task(monday, &open.id, TaskPatch::default())
        .unwrap_err();
    assert_eq!(err.kind(), ErrorKind::ReadOnly);
    match err {
        Error::NotEditable { date, today, .. } => assert_eq!((date, today), (friday, monday)),
        other => panic!("{other}"),
    }
    assert!(matches!(
        store.delete_task(monday, &done.id),
        Err(Error::NotEditable { .. })
    ));
    // L'erreur n'a rien modifié : lundi n'existe pas encore.
    assert!(!store.data().days.contains_key(&monday));

    assert!(store.ensure_today(monday).unwrap());
    assert!(!store.ensure_today(monday).unwrap());

    let view = store.day(monday, monday).unwrap();
    assert_eq!(view.tasks.len(), 1);
    assert_eq!(view.tasks[0].title, "Migration CI");
    assert_ne!(view.tasks[0].id, open.id);
    assert!(store.day(monday, friday).unwrap().readonly);
    assert_eq!(store.day(monday, friday).unwrap().tasks.len(), 2);
}

#[test]
fn purge_runs_on_write() {
    let (_dir, mut store) = temp_store();
    store
        .add_task(date(1), new("vieux", 10, Status::Done))
        .unwrap();
    store
        .add_task(date(20), new("neuf", 10, Status::Todo))
        .unwrap();
    let days: Vec<_> = store.data().days.keys().copied().collect();
    assert_eq!(days, vec![date(20)]);
}

#[test]
fn overview_and_unknown_day() {
    let (_dir, mut store) = temp_store();
    store
        .add_task(date(8), new("A", 100, Status::Done))
        .unwrap();
    store.add_task(date(9), new("B", 40, Status::Done)).unwrap();
    let o = store.overview(date(9));
    assert_eq!(o.days.len(), 2);
    assert_eq!(
        (o.trend.avg_gap, o.trend.on_target, o.trend.total),
        (Some(0), 1, 1)
    );
    assert!(matches!(
        store.day(date(9), date(1)),
        Err(Error::DayNotFound(_))
    ));
}

#[test]
fn invalid_file_refuses_to_open_and_is_kept() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("tasks.json");
    fs::write(&path, b"{ pas du json").unwrap();
    assert!(matches!(Store::open(&path), Err(Error::InvalidFile { .. })));
    assert_eq!(fs::read(&path).unwrap(), b"{ pas du json");
}

#[test]
fn unknown_version_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("tasks.json");
    fs::write(&path, br#"{"version": 2, "days": {}}"#).unwrap();
    assert!(matches!(
        Store::open(&path),
        Err(Error::UnsupportedVersion {
            found: 2,
            expected: 1
        })
    ));
}

#[test]
fn defer_restore_and_next_day_rollover() {
    let (_dir, mut store) = temp_store();
    let a = store
        .add_task(date(9), new("A", 30, Status::Doing))
        .unwrap();
    let b = store.add_task(date(9), new("B", 10, Status::Todo)).unwrap();
    let c = store.add_task(date(9), new("C", 5, Status::Todo)).unwrap();

    // Reporter : sort du jour, statut remis à todo, même id.
    let deferred = store.defer_task(date(9), &a.id).unwrap();
    assert_eq!(
        (deferred.id.as_str(), deferred.status),
        (a.id.as_str(), Status::Todo)
    );
    store.defer_task(date(9), &b.id).unwrap();
    assert_eq!(store.day(date(9), date(9)).unwrap().planned, 5);
    assert_eq!(store.later().planned, 40);
    assert_eq!(store.overview(date(9)).later, 2);

    // Remettre sur aujourd'hui.
    store.restore_task(date(9), &b.id).unwrap();
    assert_eq!(store.later().tasks.len(), 1);
    assert!(matches!(
        store.restore_task(date(9), &b.id),
        Err(Error::LaterTaskNotFound(_))
    ));

    // Jour passé : non reportable.
    store.ensure_today(date(10)).unwrap();
    assert!(matches!(
        store.defer_task(date(10), &c.id),
        Err(Error::NotEditable { .. })
    ));

    // Le 10 : tâches ouvertes du 9 (C, B) + toute la file plus tard (A).
    let titles: Vec<_> = store
        .day(date(10), date(10))
        .unwrap()
        .tasks
        .into_iter()
        .map(|t| t.title)
        .collect();
    assert_eq!(titles, vec!["C", "B", "A"]);
    assert!(store.later().tasks.is_empty());
}

#[test]
fn delete_from_later_and_persistence() {
    let (dir, mut store) = temp_store();
    let a = store.add_task(date(9), new("A", 30, Status::Todo)).unwrap();
    let b = store.add_task(date(9), new("B", 10, Status::Todo)).unwrap();
    store.defer_task(date(9), &a.id).unwrap();
    store.defer_task(date(9), &b.id).unwrap();
    store.delete_task(date(9), &b.id).unwrap();

    let reopened = Store::open(dir.path().join("sub").join("tasks.json")).unwrap();
    let later = reopened.later();
    assert_eq!(later.tasks.len(), 1);
    assert_eq!(later.tasks[0].id, a.id);
}
