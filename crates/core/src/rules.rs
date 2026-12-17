use chrono::{Days, NaiveDate};
use serde::Serialize;

use crate::error::{Error, Result};
use crate::id;
use crate::model::{DAILY_BUDGET, Data, Day, Status, Task};

/// Nombre de jours calendaires conservés, `today` inclus.
pub const RETENTION_DAYS: u64 = 14;

/// Écart toléré autour de 100 pour qu'un chiffrage soit considéré juste.
pub const ACCURACY_TOLERANCE: u32 = 5;

/// Crée le bloc `today` s'il n'existe pas, en y copiant (avec un nouvel id)
/// les tâches non terminées du jour existant le plus récent avant `today`,
/// puis en y déplaçant toutes les tâches « plus tard » (file vidée).
/// Le bloc d'origine n'est pas modifié. Retourne `true` si `today` a été créé.
pub fn rollover(data: &mut Data, today: NaiveDate) -> bool {
    if data.days.contains_key(&today) {
        return false;
    }

    let carried: Vec<Task> = data
        .days
        .range(..today)
        .next_back()
        .map(|(_, day)| {
            day.tasks
                .iter()
                .filter(|t| t.status.is_open())
                .cloned()
                .collect()
        })
        .unwrap_or_default();

    let mut taken = data.all_ids();
    let mut tasks: Vec<Task> = carried
        .into_iter()
        .map(|t| Task {
            id: id::generate(&mut taken),
            ..t
        })
        .collect();
    // Déplacées (pas copiées) : elles gardent leur id.
    tasks.append(&mut data.later);

    data.days.insert(today, Day { tasks });
    true
}

/// Supprime les blocs antérieurs à la fenêtre de rétention
/// (`RETENTION_DAYS` jours calendaires, `today` inclus).
pub fn purge(data: &mut Data, today: NaiveDate) {
    let Some(oldest_kept) = today.checked_sub_days(Days::new(RETENTION_DAYS - 1)) else {
        return;
    };
    data.days.retain(|date, _| *date >= oldest_kept);
}

/// Lecture du score du jour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// Score sous la tolérance : `n` points restants pour atteindre 100.
    Remaining(u32),
    /// Exactement 100.
    Exact,
    /// Dans la tolérance (±5) sans être pile 100 : écart signé.
    Accurate(i64),
    /// Au-dessus de la tolérance : `n` points au-delà de 100.
    Over(u32),
}

pub fn verdict(score: u32) -> Verdict {
    let diff = i64::from(score) - i64::from(DAILY_BUDGET);
    match diff {
        0 => Verdict::Exact,
        d if d.unsigned_abs() <= u64::from(ACCURACY_TOLERANCE) => Verdict::Accurate(d),
        d if d < 0 => Verdict::Remaining(d.unsigned_abs() as u32),
        d => Verdict::Over(u32::try_from(d).unwrap_or(u32::MAX)),
    }
}

/// Tendance sur les jours terminés (tous sauf `today` et au-delà).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Trend {
    /// Moyenne de `|score - 100|`, arrondie. `None` s'il n'y a aucun jour terminé.
    pub avg_gap: Option<u32>,
    /// Jours avec `|score - 100| <= ACCURACY_TOLERANCE`.
    pub on_target: usize,
    /// Nombre de jours terminés.
    pub total: usize,
}

pub fn trend(data: &Data, today: NaiveDate) -> Trend {
    let deviations: Vec<u32> = data
        .days
        .range(..today)
        .map(|(_, day)| day.score().abs_diff(DAILY_BUDGET))
        .collect();

    let total = deviations.len();
    let avg_gap = (total > 0).then(|| {
        let sum: u64 = deviations.iter().map(|&d| u64::from(d)).sum();
        (sum as f64 / total as f64).round() as u32
    });
    let on_target = deviations
        .iter()
        .filter(|&&d| d <= ACCURACY_TOLERANCE)
        .count();

    Trend {
        avg_gap,
        on_target,
        total,
    }
}

/// Valide des points saisis (> 0, tient dans un `u32`).
pub fn validate_points(points: i64) -> Result<u32> {
    match u32::try_from(points) {
        Ok(p) if p > 0 => Ok(p),
        _ => Err(Error::InvalidPoints(points)),
    }
}

/// Parse une date `YYYY-MM-DD`.
pub fn parse_date(s: &str) -> Result<NaiveDate> {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").map_err(|_| {
        Error::InvalidInput(format!("date `{s}` invalide (format attendu : YYYY-MM-DD)"))
    })
}

/// Parse un statut (`todo`, `doing`, `done`).
pub fn parse_status(s: &str) -> Result<Status> {
    s.parse().map_err(Error::InvalidInput)
}

/// Trime un titre et refuse un titre vide.
pub fn normalize_title(title: &str) -> Result<String> {
    let trimmed = title.trim();
    if trimmed.is_empty() {
        Err(Error::EmptyTitle)
    } else {
        Ok(trimmed.to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, d).unwrap()
    }

    fn task(id: &str, points: u32, status: Status) -> Task {
        Task {
            id: id.into(),
            title: format!("t-{id}"),
            points,
            status,
        }
    }

    fn day_with_score(score: u32) -> Day {
        Day {
            tasks: if score == 0 {
                vec![]
            } else {
                vec![task(&format!("s{score}"), score, Status::Done)]
            },
        }
    }

    #[test]
    fn rollover_on_empty_file_creates_empty_today() {
        let mut data = Data::default();
        assert!(rollover(&mut data, date(4)));
        assert!(data.days[&date(4)].tasks.is_empty());
    }

    #[test]
    fn rollover_copies_open_tasks_across_gap() {
        let mut data = Data::default();
        data.days.insert(
            date(1),
            Day {
                tasks: vec![task("old111", 10, Status::Todo)],
            },
        );
        // Vendredi 4 → lundi 7 : trou de plusieurs jours.
        let friday = Day {
            tasks: vec![
                task("done01", 20, Status::Done),
                task("doing1", 40, Status::Doing),
                task("todo01", 15, Status::Todo),
            ],
        };
        data.days.insert(date(4), friday.clone());

        assert!(rollover(&mut data, date(7)));

        let monday = &data.days[&date(7)];
        let summary: Vec<_> = monday
            .tasks
            .iter()
            .map(|t| (t.title.as_str(), t.points, t.status))
            .collect();
        assert_eq!(
            summary,
            vec![
                ("t-doing1", 40, Status::Doing),
                ("t-todo01", 15, Status::Todo)
            ]
        );
        // Nouveaux ids, uniques dans le fichier.
        for t in &monday.tasks {
            assert_eq!(t.id.len(), 6);
            assert_eq!(data.find_task(&t.id).unwrap().0, date(7));
        }
        // Bloc d'origine intact.
        assert_eq!(data.days[&date(4)], friday);
        assert!(data.validate().is_ok());
    }

    #[test]
    fn rollover_brings_back_all_later_tasks() {
        let mut data = Data::default();
        data.days.insert(
            date(3),
            Day {
                tasks: vec![task("open01", 10, Status::Doing)],
            },
        );
        data.later = vec![
            task("late01", 20, Status::Todo),
            task("late02", 5, Status::Todo),
        ];

        assert!(rollover(&mut data, date(4)));

        let ids: Vec<_> = data.days[&date(4)]
            .tasks
            .iter()
            .map(|t| t.title.as_str())
            .collect();
        assert_eq!(ids, vec!["t-open01", "t-late01", "t-late02"]);
        assert!(data.later.is_empty());
        assert_eq!(data.find_task("late01").unwrap().0, date(4));
        assert!(data.validate().is_ok());
    }

    #[test]
    fn rollover_only_once_per_day() {
        let mut data = Data::default();
        data.days.insert(
            date(3),
            Day {
                tasks: vec![task("a", 10, Status::Todo)],
            },
        );
        assert!(rollover(&mut data, date(4)));
        let snapshot = data.clone();
        assert!(!rollover(&mut data, date(4)));
        assert_eq!(data, snapshot);
    }

    #[test]
    fn purge_keeps_fourteen_calendar_days() {
        let mut data = Data::default();
        let today = date(20);
        for d in 1..=20 {
            data.days.insert(date(d), Day::default());
        }
        purge(&mut data, today);
        let kept: Vec<_> = data.days.keys().copied().collect();
        assert_eq!(kept.len(), 14);
        assert_eq!(kept.first(), Some(&date(7)));
        assert_eq!(kept.last(), Some(&today));
    }

    #[test]
    fn verdict_thresholds() {
        assert_eq!(verdict(0), Verdict::Remaining(100));
        assert_eq!(verdict(94), Verdict::Remaining(6));
        assert_eq!(verdict(95), Verdict::Accurate(-5));
        assert_eq!(verdict(100), Verdict::Exact);
        assert_eq!(verdict(105), Verdict::Accurate(5));
        assert_eq!(verdict(106), Verdict::Over(6));
    }

    #[test]
    fn trend_ignores_today() {
        let mut data = Data::default();
        data.days.insert(date(1), day_with_score(100)); // écart 0, juste
        data.days.insert(date(2), day_with_score(80)); // écart 20
        data.days.insert(date(3), day_with_score(104)); // écart 4, juste
        data.days.insert(date(4), day_with_score(0)); // today, ignoré
        let t = trend(&data, date(4));
        assert_eq!(
            t,
            Trend {
                avg_gap: Some(8),
                on_target: 2,
                total: 3
            }
        );
    }

    #[test]
    fn trend_rounds_and_handles_empty() {
        let mut data = Data::default();
        assert_eq!(trend(&data, date(4)).avg_gap, None);
        data.days.insert(date(1), day_with_score(99)); // 1
        data.days.insert(date(2), day_with_score(102)); // 2 → moyenne 1.5 → 2
        assert_eq!(trend(&data, date(4)).avg_gap, Some(2));
    }

    #[test]
    fn points_and_title_validation() {
        assert_eq!(validate_points(1).unwrap(), 1);
        assert!(matches!(validate_points(0), Err(Error::InvalidPoints(0))));
        assert!(matches!(validate_points(-3), Err(Error::InvalidPoints(-3))));
        assert!(validate_points(i64::from(u32::MAX) + 1).is_err());
        assert_eq!(normalize_title("  Doc runbook \n").unwrap(), "Doc runbook");
        assert!(matches!(normalize_title("   "), Err(Error::EmptyTitle)));
    }

    #[test]
    fn date_and_status_parsing() {
        assert_eq!(parse_date("2026-12-04").unwrap(), date(4));
        assert!(matches!(
            parse_date("04/12/2026"),
            Err(Error::InvalidInput(_))
        ));
        assert_eq!(parse_status("doing").unwrap(), Status::Doing);
        assert!(matches!(parse_status("wip"), Err(Error::InvalidInput(_))));
    }
}
