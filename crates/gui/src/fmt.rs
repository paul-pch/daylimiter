//! French text formatting for the UI.

use chrono::{Datelike, NaiveDate};

const WEEKDAYS: [&str; 7] = [
    "Lundi", "Mardi", "Mercredi", "Jeudi", "Vendredi", "Samedi", "Dimanche",
];
const MONTHS: [&str; 12] = [
    "janvier",
    "février",
    "mars",
    "avril",
    "mai",
    "juin",
    "juillet",
    "août",
    "septembre",
    "octobre",
    "novembre",
    "décembre",
];

/// "Vendredi 4 décembre".
pub fn long_date_fr(date: NaiveDate) -> String {
    format!(
        "{} {} {}",
        WEEKDAYS[date.weekday().num_days_from_monday() as usize],
        date.day(),
        MONTHS[date.month0() as usize]
    )
}

/// First letter of the French weekday, for the history chart.
pub fn weekday_initial(date: NaiveDate) -> &'static str {
    &WEEKDAYS[date.weekday().num_days_from_monday() as usize][..1]
}

/// Verdict line under the score bar.
pub fn verdict(score: u64) -> String {
    match score.cmp(&100) {
        std::cmp::Ordering::Less => format!("Reste {} pts", 100 - score),
        std::cmp::Ordering::Equal => "Pile 100 · chiffrage juste".to_string(),
        std::cmp::Ordering::Greater => format!("+{} · vu trop court", score - 100),
    }
}

/// Footer message for a core error.
pub fn error_fr(e: &daypoints_core::Error) -> String {
    use daypoints_core::Error as E;
    match e {
        E::LockTimeout => "tasks.json verrouillé depuis plus de 2 s, réessayer".to_string(),
        E::InvalidFile(msg) => format!("tasks.json invalide, non modifié : {msg}"),
        E::UnsupportedVersion(v) => {
            format!("tasks.json en version {v} non prise en charge, non modifié")
        }
        E::Io(err) => format!("Erreur disque : {err}"),
        E::UnknownTask(id) => format!("Tâche {id} introuvable"),
        E::PastDay { date, .. } => format!("Le {date} est en lecture seule"),
        E::InvalidTitle => "Titre vide".to_string(),
        E::InvalidPoints => "Points invalides : entier supérieur à 0".to_string(),
        E::NoHomeDir => "Dossier de configuration introuvable : définir DAYPOINTS_FILE".to_string(),
    }
}

/// Footer text when everything is fine.
pub fn reloaded_ago(file_name: &str, secs: u64) -> String {
    format!("{file_name} · rechargé il y a {secs}s")
}

#[cfg(test)]
mod tests {
    use super::*;
    use daypoints_core::Error;

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    #[test]
    fn long_dates() {
        assert_eq!(long_date_fr(d(2026, 12, 4)), "Vendredi 4 décembre");
        assert_eq!(long_date_fr(d(2026, 8, 1)), "Samedi 1 août");
        assert_eq!(long_date_fr(d(2026, 12, 7)), "Lundi 7 décembre");
    }

    #[test]
    fn verdicts() {
        assert_eq!(verdict(80), "Reste 20 pts");
        assert_eq!(verdict(0), "Reste 100 pts");
        assert_eq!(verdict(100), "Pile 100 · chiffrage juste");
        assert_eq!(verdict(112), "+12 · vu trop court");
    }

    #[test]
    fn reloaded() {
        assert_eq!(
            reloaded_ago("tasks.json", 12),
            "tasks.json · rechargé il y a 12s"
        );
    }

    #[test]
    fn errors_in_french() {
        assert_eq!(
            error_fr(&Error::LockTimeout),
            "tasks.json verrouillé depuis plus de 2 s, réessayer"
        );
        assert_eq!(
            error_fr(&Error::InvalidPoints),
            "Points invalides : entier supérieur à 0"
        );
        assert!(error_fr(&Error::UnsupportedVersion(3)).contains("version 3"));
    }

    #[test]
    fn weekday_initials() {
        assert_eq!(weekday_initial(d(2026, 12, 7)), "L");
        assert_eq!(weekday_initial(d(2026, 12, 9)), "M");
        assert_eq!(weekday_initial(d(2026, 12, 13)), "D");
    }
}
