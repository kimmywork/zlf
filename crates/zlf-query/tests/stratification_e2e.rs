use zlf_query::ZlfDatabase;

#[test]
fn stratified_program_executes_naf_over_lower_stratum() {
    let dir = tempfile::tempdir().unwrap();
    let db = ZlfDatabase::open(dir.path()).unwrap();

    db.query_prolog("p(X) :- \\+ q(X).").unwrap();
    db.query_prolog("q(a).").unwrap();

    assert_eq!(db.query_prolog("? p(a).").unwrap().len(), 0);
    let rows = db.query_prolog("? p(b).").unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0], serde_json::json!({}));
    // NAF over an unbound variable fails when the negated predicate has any
    // answer (q(a) exists), so p(X) has no solutions.
    assert_eq!(db.query_prolog("? p(X).").unwrap().len(), 0);

    let report = db.analyze_rules().unwrap();
    assert!(report.is_stratified());
    assert_eq!(report.strata.len(), 2);
}

#[test]
fn direct_negative_recursion_is_rejected_atomically() {
    let dir = tempfile::tempdir().unwrap();
    let db = ZlfDatabase::open(dir.path()).unwrap();

    let error = db.query_prolog("p :- \\+ p.").unwrap_err();
    let message = error.to_string();
    assert!(
        message.contains("non-stratified"),
        "unexpected error: {message}"
    );
    assert!(
        message.contains("p/0"),
        "diagnostic must name the cycle: {message}"
    );

    // Nothing persisted: the predicate is unknown afterwards.
    assert!(db.get_rules().unwrap().is_empty());
    assert!(db.analyze_rules().unwrap().is_stratified());
    assert_eq!(
        db.query_prolog("? current_predicate(p/0).").unwrap().len(),
        0
    );
}

#[test]
fn mutual_negative_cycle_is_rejected_and_recovers_after_removal() {
    let dir = tempfile::tempdir().unwrap();
    let db = ZlfDatabase::open(dir.path()).unwrap();

    db.query_prolog("p :- \\+ q.").unwrap();
    let error = db.query_prolog("q :- p.").unwrap_err();
    assert!(error.to_string().contains("non-stratified"));

    // Remove the existing rule that formed the cycle, then re-add succeeds.
    db.query_prolog("? retract((p :- \\+ q)).").unwrap();
    db.query_prolog("q :- p.").unwrap();
    let report = db.analyze_rules().unwrap();
    assert!(report.is_stratified());
}

#[test]
fn metadata_survives_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let db = ZlfDatabase::open(dir.path()).unwrap();
    db.query_prolog("p(X) :- \\+ q(X).").unwrap();
    db.query_prolog("q(a).").unwrap();
    drop(db);

    let db = ZlfDatabase::open_existing(dir.path()).unwrap();
    let report = db.analyze_rules().unwrap();
    assert!(report.is_stratified());
    assert_eq!(db.query_prolog("? p(a).").unwrap().len(), 0);
    assert_eq!(db.query_prolog("? p(b).").unwrap().len(), 1);
}

#[test]
fn non_ground_meta_call_in_stored_rule_is_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let db = ZlfDatabase::open(dir.path()).unwrap();

    let error = db.query_prolog("p(X) :- call(Y).").unwrap_err();
    assert!(
        error.to_string().contains("meta-call"),
        "unexpected: {error}"
    );
    assert!(db.get_rules().unwrap().is_empty());

    // Query-time call/N stays unaffected.
    db.query_prolog("q(a).").unwrap();
    assert_eq!(db.query_prolog("? call(q, X).").unwrap().len(), 1);
}
