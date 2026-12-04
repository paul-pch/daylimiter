//! Pure business rules: rollover, retention, score, trend, validation.

use chrono::NaiveDate;
use rand::Rng;

use crate::id::new_id;
use crate::model::{Data, Day, Status, Task};
use crate::{Error, Result};

/// Number of day blocks kept, today included.
pub const RETENTION_DAYS: usize = 14;

/// Gap from 100 under which a day counts as accurately estimated.
pub const ON_TARGET_TOLERANCE: u64 = 5;

/// Creates today's block if missing, carrying over the unfinished tasks of the
/// most recent earlier day with new ids. The source day is left unchanged.
pub fn rollover(data: &mut Data, today: NaiveDate, rng: &mut impl Rng) {
    if data.days.contains_key(&today) {
        return;
    }
    let carried: Vec<(String, u32, Status)> = data
        .days
        .range(..today)
        .next_back()
        .map(|(_, day)| {
            day.tasks
                .iter()
                .filter(|t| t.status != Status::Done)
                .map(|t| (t.title.clone(), t.points, t.status))
                .collect()
        })
        .unwrap_or_default();
    data.days.insert(today, Day::default());
    for (title, points, status) in carried {
        let id = new_id(data, rng);
        if let Some(day) = data.days.get_mut(&today) {
            day.tasks.push(Task {
                id,
                title,
                points,
                status,
            });
        }
    }
}

/// Removes every day block older than the 14 most recent ones.
pub fn purge(data: &mut Data) {
    while data.days.len() > RETENTION_DAYS {
        data.days.pop_first();
    }
}

/// Sum of the points of done tasks.
pub fn score(day: &Day) -> u64 {
    day.tasks
        .iter()
        .filter(|t| t.status == Status::Done)
        .map(|t| u64::from(t.points))
        .sum()
}

/// Sum of the points of all tasks.
pub fn planned(day: &Day) -> u64 {
    day.tasks.iter().map(|t| u64::from(t.points)).sum()
}

/// Estimation accuracy over finished days.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Trend {
    /// Mean of |score - 100|, rounded.
    pub mean_gap: u64,
    /// Days with |score - 100| <= 5.
    pub on_target: usize,
    /// Finished days considered.
    pub total: usize,
}

/// Trend over every stored day strictly before `today`.
pub fn trend(data: &Data, today: NaiveDate) -> Trend {
    let gaps: Vec<u64> = data
        .days
        .range(..today)
        .map(|(_, day)| score(day).abs_diff(100))
        .collect();
    if gaps.is_empty() {
        return Trend {
            mean_gap: 0,
            on_target: 0,
            total: 0,
        };
    }
    let sum: u64 = gaps.iter().sum();
    Trend {
        mean_gap: (sum as f64 / gaps.len() as f64).round() as u64,
        on_target: gaps.iter().filter(|g| **g <= ON_TARGET_TOLERANCE).count(),
        total: gaps.len(),
    }
}

/// Trims the title and rejects an empty result.
pub fn validate_title(title: &str) -> Result<String> {
    let trimmed = title.trim();
    if trimmed.is_empty() {
        return Err(Error::InvalidTitle);
    }
    Ok(trimmed.to_string())
}

/// Accepts points strictly greater than 0 that fit in a `u32`.
pub fn validate_points(points: i64) -> Result<u32> {
    u32::try_from(points)
        .ok()
        .filter(|p| *p > 0)
        .ok_or(Error::InvalidPoints)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Error;
    use crate::model::{Data, Day, Status, Task};
    use chrono::NaiveDate;
    use rand::{SeedableRng, rngs::StdRng};

    fn d(m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, m, day).unwrap()
    }

    fn task(id: &str, points: u32, status: Status) -> Task {
        Task {
            id: id.into(),
            title: format!("task {id}"),
            points,
            status,
        }
    }

    fn day_with_score(score: u32) -> Day {
        Day {
            tasks: vec![task(&format!("s{score:05}"), score, Status::Done)],
        }
    }

    #[test]
    fn rollover_copies_unfinished_from_latest_day_with_gap() {
        let mut data = Data::default();
        data.days.insert(
            d(12, 1),
            Day {
                tasks: vec![task("aaaaaa", 5, Status::Todo)],
            },
        );
        let origin = Day {
            tasks: vec![
                task("bbbbbb", 10, Status::Todo),
                task("cccccc", 20, Status::Doing),
                task("dddddd", 5, Status::Done),
            ],
        };
        data.days.insert(d(12, 3), origin.clone());
        rollover(&mut data, d(12, 7), &mut StdRng::seed_from_u64(1));

        let today = &data.days[&d(12, 7)].tasks;
        assert_eq!(today.len(), 2);
        assert_eq!(
            (today[0].title.as_str(), today[0].points, today[0].status),
            ("task bbbbbb", 10, Status::Todo)
        );
        assert_eq!(
            (today[1].title.as_str(), today[1].points, today[1].status),
            ("task cccccc", 20, Status::Doing)
        );
        assert_ne!(today[0].id, "bbbbbb");
        assert_ne!(today[1].id, "cccccc");
        assert_eq!(data.days[&d(12, 3)], origin);
    }

    #[test]
    fn rollover_noop_when_today_exists() {
        let mut data = Data::default();
        data.days.insert(
            d(12, 3),
            Day {
                tasks: vec![task("bbbbbb", 10, Status::Todo)],
            },
        );
        data.days.insert(d(12, 4), Day::default());
        let before = data.clone();
        rollover(&mut data, d(12, 4), &mut StdRng::seed_from_u64(1));
        assert_eq!(data, before);
    }

    #[test]
    fn rollover_on_empty_data_creates_empty_today() {
        let mut data = Data::default();
        rollover(&mut data, d(12, 4), &mut StdRng::seed_from_u64(1));
        assert_eq!(data.days.len(), 1);
        assert!(data.days[&d(12, 4)].tasks.is_empty());
    }

    #[test]
    fn rollover_ignores_days_after_today() {
        // A block dated in the future (clock moved back) must not be the source.
        let mut data = Data::default();
        data.days.insert(
            d(12, 2),
            Day {
                tasks: vec![task("past00", 10, Status::Todo)],
            },
        );
        data.days.insert(
            d(12, 9),
            Day {
                tasks: vec![task("futur0", 10, Status::Todo)],
            },
        );
        rollover(&mut data, d(12, 4), &mut StdRng::seed_from_u64(1));
        assert_eq!(data.days[&d(12, 4)].tasks[0].title, "task past00");
    }

    #[test]
    fn purge_keeps_14_most_recent() {
        let mut data = Data::default();
        for day in 1..=20 {
            data.days.insert(d(11, day), Day::default());
        }
        purge(&mut data);
        assert_eq!(data.days.len(), RETENTION_DAYS);
        assert_eq!(*data.days.keys().next().unwrap(), d(11, 7));
        assert_eq!(*data.days.keys().last().unwrap(), d(11, 20));
    }

    #[test]
    fn score_and_planned() {
        let day = Day {
            tasks: vec![
                task("a00000", 20, Status::Done),
                task("b00000", 40, Status::Doing),
                task("c00000", 15, Status::Todo),
            ],
        };
        assert_eq!(score(&day), 20);
        assert_eq!(planned(&day), 75);
    }

    #[test]
    fn score_does_not_overflow() {
        let day = Day {
            tasks: vec![
                task("a00000", u32::MAX, Status::Done),
                task("b00000", u32::MAX, Status::Done),
            ],
        };
        assert_eq!(score(&day), 2 * u64::from(u32::MAX));
    }

    #[test]
    fn trend_excludes_today() {
        let mut data = Data::default();
        data.days.insert(d(12, 1), day_with_score(100));
        data.days.insert(d(12, 2), day_with_score(104));
        data.days.insert(d(12, 3), day_with_score(80));
        data.days.insert(d(12, 4), day_with_score(130));
        data.days.insert(d(12, 5), day_with_score(50));
        let t = trend(&data, d(12, 5));
        assert_eq!(
            t,
            Trend {
                mean_gap: 14,
                on_target: 2,
                total: 4
            }
        );
    }

    #[test]
    fn trend_without_finished_days_is_zero() {
        let mut data = Data::default();
        data.days.insert(d(12, 5), day_with_score(50));
        assert_eq!(
            trend(&data, d(12, 5)),
            Trend {
                mean_gap: 0,
                on_target: 0,
                total: 0
            }
        );
    }

    #[test]
    fn validate_title_trims_and_rejects_blank() {
        assert_eq!(validate_title("  x ").unwrap(), "x");
        assert!(matches!(validate_title("   "), Err(Error::InvalidTitle)));
        assert!(matches!(validate_title(""), Err(Error::InvalidTitle)));
    }

    #[test]
    fn validate_points_rejects_zero_and_negative() {
        assert!(matches!(validate_points(0), Err(Error::InvalidPoints)));
        assert!(matches!(validate_points(-3), Err(Error::InvalidPoints)));
        assert!(matches!(
            validate_points(i64::from(u32::MAX) + 1),
            Err(Error::InvalidPoints)
        ));
        assert_eq!(validate_points(10_000).unwrap(), 10_000);
    }
}
