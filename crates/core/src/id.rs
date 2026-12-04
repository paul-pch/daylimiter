use std::collections::HashSet;

const ID_LEN: usize = 6;
const ALPHABET: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789";

/// Génère un id de 6 caractères `[a-z0-9]` absent de `taken`, et l'y ajoute.
pub(crate) fn generate(taken: &mut HashSet<String>) -> String {
    loop {
        let id: String = (0..ID_LEN)
            .map(|_| ALPHABET[fastrand::usize(..ALPHABET.len())] as char)
            .collect();
        if taken.insert(id.clone()) {
            return id;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_and_uniqueness() {
        let mut taken = HashSet::new();
        for _ in 0..5_000 {
            let id = generate(&mut taken);
            assert_eq!(id.len(), ID_LEN);
            assert!(id.bytes().all(|b| ALPHABET.contains(&b)));
        }
        assert_eq!(taken.len(), 5_000);
    }

    #[test]
    fn skips_taken_ids() {
        fastrand::seed(42);
        let mut probe = HashSet::new();
        let first = generate(&mut probe);

        fastrand::seed(42);
        let mut taken = HashSet::from([first.clone()]);
        let second = generate(&mut taken);
        assert_ne!(first, second);
    }
}
