use zlf_prolog::PrologParser;
use zlf_query::ZlfDatabase;

fn fact(db: &ZlfDatabase, source: &str) {
    db.apply_fact(&PrologParser::parse_fact(source).unwrap().head)
        .unwrap();
}

#[test]
fn impart_persists_queries_and_survives_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let db = ZlfDatabase::open(dir.path()).unwrap();
    fact(&db, "impart(zlf, katurupi, tongtong).");

    let rows = db.query_prolog("? impart(zlf, From, To).").unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["From"], "katurupi");
    assert_eq!(rows[0]["To"], "tongtong");
    assert_eq!(
        db.query_prolog("? impart(zlf, katurupi, tongtong).")
            .unwrap()
            .len(),
        1
    );
    assert_eq!(db.query_prolog("? impart(other, X, Y).").unwrap().len(), 0);

    drop(db);
    let db = ZlfDatabase::open_existing(dir.path()).unwrap();
    let rows = db.query_prolog("? impart(zlf, X, Y).").unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["X"], "katurupi");
    assert_eq!(rows[0]["Y"], "tongtong");
}

#[test]
fn distinct_facts_stay_distinct_and_duplicates_give_one_answer() {
    let dir = tempfile::tempdir().unwrap();
    let db = ZlfDatabase::open(dir.path()).unwrap();
    fact(&db, "a(b, b, d).");
    fact(&db, "a(b, d, b).");
    fact(&db, "a(b, b, d)."); // duplicate write

    assert_eq!(db.query_prolog("? a(b, b, d).").unwrap().len(), 1);
    assert_eq!(db.query_prolog("? a(X, Y, Z).").unwrap().len(), 2);
}

#[test]
fn nested_terms_round_trip_through_json() {
    let dir = tempfile::tempdir().unwrap();
    let db = ZlfDatabase::open(dir.path()).unwrap();
    fact(&db, "holds(a, [b, c], f(g(1)), { k: v }).");

    let rows = db.query_prolog("? holds(a, L, N, O).").unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["L"], serde_json::json!(["b", "c"]));
    assert_eq!(
        rows[0]["N"],
        serde_json::json!({"name": "f", "args": [{"name": "g", "args": [1]}]})
    );
    assert_eq!(rows[0]["O"], serde_json::json!({"k": "v"}));
}

#[test]
fn retract_removes_fact_and_stays_absent_after_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let db = ZlfDatabase::open(dir.path()).unwrap();
    fact(&db, "impart(zlf, katurupi, tongtong).");

    assert_eq!(
        db.query_prolog("? retract(impart(zlf, katurupi, tongtong)).")
            .unwrap()
            .len(),
        1
    );
    assert_eq!(db.query_prolog("? impart(zlf, X, Y).").unwrap().len(), 0);

    drop(db);
    let db = ZlfDatabase::open_existing(dir.path()).unwrap();
    assert_eq!(db.query_prolog("? impart(zlf, X, Y).").unwrap().len(), 0);
}

#[test]
fn graph_shortcuts_keep_node_and_edge_semantics() {
    let dir = tempfile::tempdir().unwrap();
    let db = ZlfDatabase::open(dir.path()).unwrap();
    fact(&db, "node(zlf).");
    fact(&db, "knows(zlf, tongtong).");

    let rows = db.query_prolog("? knows(zlf, Who).").unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["Who"], "tongtong");
    assert!(db.get_edge("zlf:knows:tongtong").unwrap().is_some());
    assert_eq!(db.query_prolog("? node(zlf).").unwrap().len(), 1);
}

#[test]
fn edge4_creates_property_edge_but_shortcut_with_props_does_not() {
    let dir = tempfile::tempdir().unwrap();
    let db = ZlfDatabase::open(dir.path()).unwrap();
    fact(&db, "edge(alice, knows, bob, { since: 2024 }).");
    fact(&db, "knows(carol, dave, { since: 2024 }).");

    let edge = db.get_edge("alice:knows:bob").unwrap().unwrap();
    assert_eq!(
        edge.get_property("since"),
        Some(&zlf_core::Value::Number(2024.0))
    );
    assert!(db.get_edge("carol:knows:dave").unwrap().is_none());

    // The former shortcut form lives in the FactStore instead.
    let rows = db.query_prolog("? knows(carol, dave, P).").unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["P"], serde_json::json!({"since": 2024}));
}

#[test]
fn json_mode_bare_logical_fact_lands_in_fact_store() {
    let dir = tempfile::tempdir().unwrap();
    let db = ZlfDatabase::open(dir.path()).unwrap();

    // The JSON/HTTP seam: a bare fact statement goes through query_prolog.
    assert!(db
        .query_prolog("impart(zlf, katurupi, tongtong).")
        .unwrap()
        .is_empty());
    assert_eq!(db.query_prolog("? impart(zlf, X, Y).").unwrap().len(), 1);
    // No rule artifact was created for the ground P/3+ head.
    assert!(db.get_rules().unwrap().is_empty());

    // retract/1 removes it (identity semantics, not rule semantics).
    assert_eq!(
        db.query_prolog("? retract(impart(zlf, katurupi, tongtong)).")
            .unwrap()
            .len(),
        1
    );
    assert_eq!(db.query_prolog("? impart(zlf, X, Y).").unwrap().len(), 0);

    // Non-ground heads keep rule semantics on the JSON seam.
    assert!(db.query_prolog("impart(X, y, z).").unwrap().is_empty());
    assert_eq!(db.get_rules().unwrap().len(), 1);
}

#[test]
fn current_predicate_knows_logical_facts() {
    let dir = tempfile::tempdir().unwrap();
    let db = ZlfDatabase::open(dir.path()).unwrap();
    fact(&db, "impart(zlf, katurupi, tongtong).");

    let rows = db.query_prolog("? current_predicate(impart/3).").unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(
        db.query_prolog("? current_predicate(absent/3).")
            .unwrap()
            .len(),
        0
    );
}
