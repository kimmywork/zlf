use zlf_prolog::PrologParser;
use zlf_query::ZlfDatabase;

#[test]
fn declared_mode_persists_and_reports_origin_declared() {
    let dir = tempfile::tempdir().unwrap();
    let db = ZlfDatabase::open(dir.path()).unwrap();
    db.query_prolog(":- mode(p(in, out, unknown)).").unwrap();

    let rows = db.query_prolog("? mode('p/3', Args, Origin).").unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["Args"], serde_json::json!(["in", "out", "unknown"]));
    assert_eq!(rows[0]["Origin"], "declared");

    drop(db);
    let db = ZlfDatabase::open_existing(dir.path()).unwrap();
    let rows = db.query_prolog("? mode('p/3', Args, Origin).").unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["Origin"], "declared");
}

#[test]
fn inference_reports_origin_inferred() {
    let dir = tempfile::tempdir().unwrap();
    let db = ZlfDatabase::open(dir.path()).unwrap();
    db.query_prolog("p(X, c).").unwrap();
    db.query_prolog("p(Y, c).").unwrap();

    let rows = db.query_prolog("? mode('p/2', Args, Origin).").unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["Args"], serde_json::json!(["unknown", "in"]));
    assert_eq!(rows[0]["Origin"], "inferred");
}

#[test]
fn mode_declaration_arity_mismatch_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let db = ZlfDatabase::open(dir.path()).unwrap();
    db.query_prolog("p(a).").unwrap();

    let error = db.query_prolog(":- mode(p(in, out)).").unwrap_err();
    assert!(
        error.to_string().contains("contradicts stored rule"),
        "{error}"
    );
}

#[test]
fn mode_as_logical_fact_is_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let db = ZlfDatabase::open(dir.path()).unwrap();

    // REPL-style fact write routes through the storage writer: reserved name.
    let error = db
        .apply_fact(&PrologParser::parse_fact("mode(a, b, c).").unwrap().head)
        .unwrap_err();
    assert!(error.to_string().contains("reserved"), "{error}");
}

#[test]
fn explain_reports_three_state_modes_with_origins() {
    let dir = tempfile::tempdir().unwrap();
    let db = ZlfDatabase::open(dir.path()).unwrap();
    db.query_prolog("p(X, c).").unwrap();
    db.query_prolog(":- mode(p(in, out)).").unwrap();

    let plan = db.explain_prolog("? p(a, b).").unwrap();
    assert_eq!(plan.goals.len(), 1);
    // Call-site: both arguments ground -> In.
    assert_eq!(
        plan.goals[0].modes,
        vec![
            zlf_prolog::wam::ArgumentMode::In,
            zlf_prolog::wam::ArgumentMode::In
        ]
    );
    assert_eq!(
        plan.goals[0].origins,
        vec![
            zlf_prolog::wam::ModeOrigin::Declared,
            zlf_prolog::wam::ModeOrigin::Declared
        ]
    );

    // Undeclared predicate: origins are inferred.
    db.query_prolog("q(X, c).").unwrap();
    let plan = db.explain_prolog("? q(a, b).").unwrap();
    assert_eq!(
        plan.goals[0].origins,
        vec![
            zlf_prolog::wam::ModeOrigin::Inferred,
            zlf_prolog::wam::ModeOrigin::Inferred
        ]
    );
}

#[test]
fn explain_never_reports_bound_index_for_free_arguments() {
    let dir = tempfile::tempdir().unwrap();
    let db = ZlfDatabase::open(dir.path()).unwrap();
    db.apply_fact(&PrologParser::parse_fact("edge(a, next, b).").unwrap().head)
        .unwrap();

    let plan = db.explain_prolog("? next(X, Y).").unwrap();
    assert_eq!(plan.goals[0].access, zlf_query::AccessPath::EdgeTypeScan);
    assert_eq!(
        plan.goals[0].modes,
        vec![
            zlf_prolog::wam::ArgumentMode::Unknown,
            zlf_prolog::wam::ArgumentMode::Unknown
        ]
    );
}
