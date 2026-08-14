use zlf_prolog::PrologParser;
use zlf_query::ZlfDatabase;

fn fact(db: &ZlfDatabase, source: &str) {
    db.apply_fact(&PrologParser::parse_fact(source).unwrap().head)
        .unwrap();
}

#[test]
fn bound_compound_and_object_arguments_match() {
    let dir = tempfile::tempdir().unwrap();
    let db = ZlfDatabase::open(dir.path()).unwrap();
    fact(&db, "holds(a, [b, c], f(g(1)), { k: v }).");

    let rows = db
        .query_prolog("? holds(a, [b, c], f(g(1)), { k: v }).")
        .unwrap();
    assert_eq!(rows.len(), 1);
}

#[test]
fn atom_and_string_facts_both_survive_dedup() {
    let dir = tempfile::tempdir().unwrap();
    let db = ZlfDatabase::open(dir.path()).unwrap();
    fact(&db, "a(x, y, z).");
    fact(&db, "a(\"x\", y, z).");

    // Atom x and String "x" are distinct terms and must both answer.
    let rows = db.query_prolog("? a(X, y, z).").unwrap();
    assert_eq!(rows.len(), 2);
}

#[test]
fn integer_and_float_bindings_are_type_strict() {
    let dir = tempfile::tempdir().unwrap();
    let db = ZlfDatabase::open(dir.path()).unwrap();
    fact(&db, "a(1, y, z).");
    fact(&db, "a(1.0, y, z).");

    assert_eq!(db.query_prolog("? a(1, y, z).").unwrap().len(), 1);
    assert_eq!(db.query_prolog("? a(1.0, y, z).").unwrap().len(), 1);
    let rows = db.query_prolog("? a(X, y, z).").unwrap();
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().any(|row| row["X"] == serde_json::json!(1)));
    assert!(rows.iter().any(|row| row["X"] == serde_json::json!(1.0)));
}

#[test]
fn negative_zero_round_trips_with_exact_literal_query() {
    let dir = tempfile::tempdir().unwrap();
    let db = ZlfDatabase::open(dir.path()).unwrap();
    fact(&db, "a(-0.0, b, c).");

    // Bit-exact storage: the exact source literal matches, 0.0 does not.
    assert_eq!(db.query_prolog("? a(-0.0, b, c).").unwrap().len(), 1);
    assert_eq!(db.query_prolog("? a(0.0, b, c).").unwrap().len(), 0);
    let rows = db.query_prolog("? a(X, b, c).").unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["X"], serde_json::json!(-0.0));
}

#[test]
fn object_key_order_is_positional() {
    let dir = tempfile::tempdir().unwrap();
    let db = ZlfDatabase::open(dir.path()).unwrap();
    fact(&db, "o({ a: 1, b: 2 }, x, y).");

    assert_eq!(
        db.query_prolog("? o({ a: 1, b: 2 }, x, y).").unwrap().len(),
        1
    );
    assert_eq!(
        db.query_prolog("? o({ b: 2, a: 1 }, x, y).").unwrap().len(),
        0
    );
}
