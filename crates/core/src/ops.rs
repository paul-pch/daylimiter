//! Task operations shared by the GUI and the MCP server. Run them inside `Store::update`.

use chrono::NaiveDate;
use rand::Rng;

use crate::id::new_id;
use crate::model::{Data, Status, Task};
use crate::rules::{validate_points, validate_title};
use crate::{Error, Result};

/// Fields to change on a task; `None` keeps the current value.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TaskPatch {
    pub title: Option<String>,
    pub points: Option<i64>,
    pub status: Option<Status>,
}

/// Appends a task to today's block (created if missing).
pub fn add_task(
    data: &mut Data,
    today: NaiveDate,
    title: &str,
    points: i64,
    status: Status,
    rng: &mut impl Rng,
) -> Result<Task> {
    let title = validate_title(title)?;
    let points = validate_points(points)?;
    let task = Task {
        id: new_id(data, rng),
        title,
        points,
        status,
    };
    data.days.entry(today).or_default().tasks.push(task.clone());
    Ok(task)
}

/// Applies `patch` to the today task `id`.
pub fn update_task(data: &mut Data, today: NaiveDate, id: &str, patch: TaskPatch) -> Result<Task> {
    let title = patch.title.as_deref().map(validate_title).transpose()?;
    let points = patch.points.map(validate_points).transpose()?;
    let index = find_today(data, today, id)?;
    let task = &mut data.days.get_mut(&today).expect("found above").tasks[index];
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
}

/// Removes the today task `id`.
pub fn delete_task(data: &mut Data, today: NaiveDate, id: &str) -> Result<()> {
    let index = find_today(data, today, id)?;
    data.days
        .get_mut(&today)
        .expect("found above")
        .tasks
        .remove(index);
    Ok(())
}

/// Index of `id` in today's tasks; `PastDay` if it lives in another day.
fn find_today(data: &Data, today: NaiveDate, id: &str) -> Result<usize> {
    for (date, day) in &data.days {
        if let Some(index) = day.tasks.iter().position(|t| t.id == id) {
            return if *date == today {
                Ok(index)
            } else {
                Err(Error::PastDay {
                    id: id.to_string(),
                    date: *date,
                })
            };
        }
    }
    Err(Error::UnknownTask(id.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Error;
    use crate::model::Day;
    use rand::{SeedableRng, rngs::StdRng};

    fn d(day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, day).unwrap()
    }

    fn rng() -> StdRng {
        StdRng::seed_from_u64(7)
    }

    fn with_past_task() -> Data {
        let mut data = Data::default();
        data.days.insert(
            d(3),
            Day {
                tasks: vec![Task {
                    id: "past00".into(),
                    title: "old".into(),
                    points: 10,
                    status: Status::Todo,
                }],
            },
        );
        data.days.insert(d(4), Day::default());
        data
    }

    #[test]
    fn add_appends_in_order() {
        let mut data = Data::default();
        let a = add_task(&mut data, d(4), " A ", 10, Status::Todo, &mut rng()).unwrap();
        let b = add_task(&mut data, d(4), "B", 20, Status::Doing, &mut rng()).unwrap();
        assert_eq!(a.title, "A");
        assert_eq!(data.days[&d(4)].tasks, vec![a, b]);
    }

    #[test]
    fn add_rejects_blank_title_and_zero_points() {
        let mut data = Data::default();
        let before = data.clone();
        assert!(matches!(
            add_task(&mut data, d(4), "   ", 10, Status::Todo, &mut rng()),
            Err(Error::InvalidTitle)
        ));
        assert!(matches!(
            add_task(&mut data, d(4), "x", 0, Status::Todo, &mut rng()),
            Err(Error::InvalidPoints)
        ));
        assert_eq!(data, before);
    }

    #[test]
    fn update_partial_patch() {
        let mut data = Data::default();
        let t = add_task(&mut data, d(4), "A", 10, Status::Todo, &mut rng()).unwrap();
        let patch = TaskPatch {
            status: Some(Status::Done),
            ..Default::default()
        };
        let u = update_task(&mut data, d(4), &t.id, patch).unwrap();
        assert_eq!(
            (u.title.as_str(), u.points, u.status),
            ("A", 10, Status::Done)
        );
        assert_eq!(data.days[&d(4)].tasks[0], u);
    }

    #[test]
    fn update_validates_before_mutating() {
        let mut data = Data::default();
        let t = add_task(&mut data, d(4), "A", 10, Status::Todo, &mut rng()).unwrap();
        let patch = TaskPatch {
            title: Some("B".into()),
            points: Some(-1),
            status: None,
        };
        assert!(matches!(
            update_task(&mut data, d(4), &t.id, patch),
            Err(Error::InvalidPoints)
        ));
        assert_eq!(data.days[&d(4)].tasks[0].title, "A");
    }

    #[test]
    fn update_past_day_task_is_refused() {
        let mut data = with_past_task();
        let err = update_task(&mut data, d(4), "past00", TaskPatch::default()).unwrap_err();
        assert!(
            matches!(err, Error::PastDay { ref id, date } if id == "past00" && date == d(3)),
            "{err:?}"
        );
    }

    #[test]
    fn delete_unknown_id() {
        let mut data = with_past_task();
        assert!(
            matches!(delete_task(&mut data, d(4), "nope00"), Err(Error::UnknownTask(id)) if id == "nope00")
        );
    }

    #[test]
    fn delete_past_day_refused() {
        let mut data = with_past_task();
        assert!(matches!(
            delete_task(&mut data, d(4), "past00"),
            Err(Error::PastDay { .. })
        ));
        assert_eq!(data.days[&d(3)].tasks.len(), 1);
    }

    #[test]
    fn delete_removes_today_task() {
        let mut data = Data::default();
        let t = add_task(&mut data, d(4), "A", 10, Status::Todo, &mut rng()).unwrap();
        delete_task(&mut data, d(4), &t.id).unwrap();
        assert!(data.days[&d(4)].tasks.is_empty());
    }
}
