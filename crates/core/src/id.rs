//! Short task identifiers.

use std::collections::HashSet;

use rand::{Rng, RngExt};

use crate::model::Data;

const ID_LEN: usize = 6;
const ALPHABET: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789";

/// Generates a 6-character `[a-z0-9]` id not used anywhere in `data`.
pub fn new_id(data: &Data, rng: &mut impl Rng) -> String {
    let used: HashSet<&str> = data
        .days
        .values()
        .flat_map(|d| d.tasks.iter().map(|t| t.id.as_str()))
        .collect();
    loop {
        let id: String = (0..ID_LEN)
            .map(|_| ALPHABET[rng.random_range(0..ALPHABET.len())] as char)
            .collect();
        if !used.contains(id.as_str()) {
            return id;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Data, Day, Status, Task};
    use chrono::NaiveDate;
    use rand::{SeedableRng, rngs::StdRng};

    #[test]
    fn new_id_is_unique_and_well_formed() {
        let mut rng = StdRng::seed_from_u64(42);
        let mut data = Data::default();
        let day = NaiveDate::from_ymd_opt(2026, 12, 4).unwrap();
        for _ in 0..1000 {
            let id = new_id(&data, &mut rng);
            assert_eq!(id.len(), 6);
            assert!(
                id.chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
            );
            data.days
                .entry(day)
                .or_insert_with(Day::default)
                .tasks
                .push(Task {
                    id,
                    title: "t".into(),
                    points: 1,
                    status: Status::Todo,
                });
        }
        let mut ids: Vec<_> = data.days[&day].tasks.iter().map(|t| t.id.clone()).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), 1000);
    }
}
