use zlf_query::{Capability, ZlfDatabase};

#[test]
fn capabilities_default_to_disabled() {
    let dir = tempfile::tempdir().unwrap();
    let db = ZlfDatabase::open(dir.path()).unwrap();

    assert!(db.capabilities().unwrap().is_empty());
    let rows = db.query_prolog("? capability(Name).").unwrap();
    assert!(rows.is_empty());
}

#[test]
fn capabilities_enable_disable_and_persist_across_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let db = ZlfDatabase::open(dir.path()).unwrap();

    db.enable_capability(Capability::Probability).unwrap();
    let enabled = db.capabilities().unwrap();
    assert_eq!(enabled, vec![Capability::Probability]);

    let rows = db.query_prolog("? capability(Name).").unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["Name"], "probability");

    // Persists across reopen.
    drop(db);
    let db = ZlfDatabase::open_existing(dir.path()).unwrap();
    assert_eq!(db.capabilities().unwrap(), vec![Capability::Probability]);
    let rows = db.query_prolog("? capability(Name).").unwrap();
    assert_eq!(rows.len(), 1);

    // Disable removes it everywhere.
    db.disable_capability(Capability::Probability).unwrap();
    assert!(db.capabilities().unwrap().is_empty());
    assert!(db.query_prolog("? capability(Name).").unwrap().is_empty());
}

#[test]
fn capabilities_are_independent() {
    let dir = tempfile::tempdir().unwrap();
    let db = ZlfDatabase::open(dir.path()).unwrap();

    db.enable_capability(Capability::ConstraintB).unwrap();
    db.enable_capability(Capability::Mil).unwrap();
    let enabled = db.capabilities().unwrap();
    assert!(enabled.contains(&Capability::ConstraintB));
    assert!(enabled.contains(&Capability::Mil));
    assert!(!enabled.contains(&Capability::Probability));

    db.disable_capability(Capability::ConstraintB).unwrap();
    assert_eq!(db.capabilities().unwrap(), vec![Capability::Mil]);
}
