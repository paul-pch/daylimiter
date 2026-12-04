//! Binaire de test séparé : `set_var` n'interfère avec aucun autre test.

use daylimiter_core::{ENV_FILE, Store};

#[test]
fn env_var_overrides_path() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("custom.json");
    // SAFETY : seul test de ce binaire, aucun autre thread ne lit l'environnement.
    unsafe { std::env::set_var(ENV_FILE, &path) };
    assert_eq!(Store::from_env().unwrap().path(), path);
}
