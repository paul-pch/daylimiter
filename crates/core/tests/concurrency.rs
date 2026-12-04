use chrono::NaiveDate;
use daypoints_core::{Status, Store, Task};
use std::thread;

#[test]
fn parallel_writers_lose_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("tasks.json");
    let today = NaiveDate::from_ymd_opt(2026, 12, 4).unwrap();
    let handles: Vec<_> = (0..8)
        .map(|t| {
            let path = path.clone();
            thread::spawn(move || {
                let store = Store::new(path);
                for i in 0..25 {
                    store
                        .update(today, |data| {
                            data.days.entry(today).or_default().tasks.push(Task {
                                id: format!("t{t}i{i:02}"),
                                title: format!("{t}-{i}"),
                                points: 1,
                                status: Status::Todo,
                            });
                            Ok(())
                        })
                        .unwrap();
                }
            })
        })
        .collect();
    for h in handles {
        h.join().unwrap();
    }
    let data = Store::new(path).load().unwrap();
    assert_eq!(data.days[&today].tasks.len(), 200);
}
