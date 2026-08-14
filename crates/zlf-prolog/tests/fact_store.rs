use zlf_prolog::wam::{is_reserved, predicate_key, StorageFactStore, WamError};
use zlf_prolog::{PrologParser, Term};
use zlf_storage::Storage;

fn term(source: &str) -> Term {
    PrologParser::parse_fact(source).unwrap().head
}

fn fact(name: &str, args: Vec<Term>) -> Term {
    Term::Compound {
        name: name.to_string(),
        args,
    }
}

#[test]
fn put_and_read_exact_fact() {
    let dir = tempfile::tempdir().unwrap();
    let storage = Storage::open(dir.path().join("db")).unwrap();
    let store = StorageFactStore::new(&storage);

    assert!(store
        .put_fact(&term("impart(zlf, katurupi, tongtong)."))
        .unwrap());
    let facts = store
        .facts_for(&predicate_key(&term("impart(a, b, c).")).unwrap())
        .unwrap();
    assert_eq!(facts.len(), 1);
    assert_eq!(facts[0], term("impart(zlf, katurupi, tongtong)."));
}

#[test]
fn duplicate_put_is_idempotent_with_single_record() {
    let dir = tempfile::tempdir().unwrap();
    let storage = Storage::open(dir.path().join("db")).unwrap();
    let store = StorageFactStore::new(&storage);

    let fact = term("impart(zlf, katurupi, tongtong).");
    assert!(store.put_fact(&fact).unwrap());
    assert!(!store.put_fact(&fact).unwrap());
    assert_eq!(storage.scan_prefix("fact:v1:").unwrap().len(), 1);
}

#[test]
fn distinct_identities_do_not_collide() {
    let dir = tempfile::tempdir().unwrap();
    let storage = Storage::open(dir.path().join("db")).unwrap();
    let store = StorageFactStore::new(&storage);

    // Argument order and repeated arguments.
    store.put_fact(&term("a(b, b, d).")).unwrap();
    store.put_fact(&term("a(b, d, b).")).unwrap();
    // Atom vs string.
    store.put_fact(&term("a(x, y, z).")).unwrap();
    store.put_fact(&term("a(\"x\", y, z).")).unwrap();
    // Integer vs float.
    store.put_fact(&term("a(1, y, z).")).unwrap();
    store.put_fact(&term("a(1.0, y, z).")).unwrap();
    // Structurally different nested terms.
    store.put_fact(&term("n(f(a), g, h).")).unwrap();
    store.put_fact(&term("n(f(a, b), g, h).")).unwrap();

    assert_eq!(storage.scan_prefix("fact:v1:").unwrap().len(), 8);
}

#[test]
fn nested_terms_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let storage = Storage::open(dir.path().join("db")).unwrap();
    let store = StorageFactStore::new(&storage);

    let stored = term("holds(a, [b, c], f(g(h(1))), { k: v, n: 2.5 }).");
    store.put_fact(&stored).unwrap();
    let facts = store
        .facts_for(
            &predicate_key(&fact(
                "holds",
                vec![
                    Term::Atom("x".into()),
                    Term::Atom("y".into()),
                    Term::Atom("z".into()),
                    Term::Atom("w".into()),
                ],
            ))
            .unwrap(),
        )
        .unwrap();
    assert_eq!(facts, vec![stored]);
}

#[test]
fn negative_zero_round_trips_bit_exactly() {
    let dir = tempfile::tempdir().unwrap();
    let storage = Storage::open(dir.path().join("db")).unwrap();
    let store = StorageFactStore::new(&storage);

    // No normalization: -0.0 and 0.0 are distinct terms and distinct facts,
    // so an exact literal query always matches what was written.
    assert!(store.put_fact(&term("a(-0.0, b, c).")).unwrap());
    assert!(store.put_fact(&term("a(0.0, b, c).")).unwrap());
    assert_eq!(storage.scan_prefix("fact:v1:").unwrap().len(), 2);
    let facts = store
        .facts_for(&predicate_key(&term("a(0, b, c).")).unwrap())
        .unwrap();
    assert_eq!(facts.len(), 2);
    assert!(facts.contains(&term("a(-0.0, b, c).")));
    assert!(facts.contains(&term("a(0.0, b, c).")));
}

#[test]
fn non_finite_float_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let storage = Storage::open(dir.path().join("db")).unwrap();
    let store = StorageFactStore::new(&storage);

    let nan = Term::Compound {
        name: "a".to_string(),
        args: vec![
            Term::Float(f64::NAN),
            Term::Atom("b".into()),
            Term::Atom("c".into()),
        ],
    };
    assert!(store.put_fact(&nan).is_err());
    assert!(storage.scan_prefix("fact:v1:").unwrap().is_empty());
}

#[test]
fn non_ground_fact_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let storage = Storage::open(dir.path().join("db")).unwrap();
    let store = StorageFactStore::new(&storage);

    let error = store
        .put_fact(&term("impart(zlf, X, tongtong)."))
        .unwrap_err();
    assert!(matches!(error, WamError::NonGroundFact));
    assert!(storage.scan_prefix("fact:v1:").unwrap().is_empty());
}

#[test]
fn reserved_predicate_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let storage = Storage::open(dir.path().join("db")).unwrap();
    let store = StorageFactStore::new(&storage);

    let error = store.put_fact(&term("bm25(a, b, c).")).unwrap_err();
    assert!(matches!(
        error,
        WamError::ReservedPredicate { name, arity } if name == "bm25" && arity == 3
    ));
    assert!(is_reserved(
        &predicate_key(&term("edge_id(a, b, c, d).")).unwrap()
    ));
    assert!(is_reserved(
        &predicate_key(&term("node(a, b, c, d).")).unwrap()
    ));
    assert!(!is_reserved(
        &predicate_key(&term("impart(a, b, c).")).unwrap()
    ));
    assert!(storage.scan_prefix("fact:v1:").unwrap().is_empty());
}

#[test]
fn arity_below_three_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let storage = Storage::open(dir.path().join("db")).unwrap();
    let store = StorageFactStore::new(&storage);

    assert!(store.put_fact(&term("knows(a, b).")).is_err());
    assert!(store.put_fact(&term("person(a).")).is_err());
    assert!(storage.scan_prefix("fact:v1:").unwrap().is_empty());
}

#[test]
fn facts_survive_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("db");
    {
        let storage = Storage::open(&path).unwrap();
        let store = StorageFactStore::new(&storage);
        store
            .put_fact(&term("impart(zlf, katurupi, tongtong)."))
            .unwrap();
    }
    let storage = Storage::open_existing(&path).unwrap();
    let store = StorageFactStore::new(&storage);
    let facts = store
        .facts_for(&predicate_key(&term("impart(a, b, c).")).unwrap())
        .unwrap();
    assert_eq!(facts, vec![term("impart(zlf, katurupi, tongtong).")]);
}

#[test]
fn delete_exact_wildcard_and_remove_all() {
    let dir = tempfile::tempdir().unwrap();
    let storage = Storage::open(dir.path().join("db")).unwrap();
    let store = StorageFactStore::new(&storage);
    store
        .put_fact(&term("impart(zlf, katurupi, tongtong)."))
        .unwrap();
    store
        .put_fact(&term("impart(zlf, tongtong, katurupi)."))
        .unwrap();

    // Exact match removes one.
    let deleted = store
        .delete_fact(&term("impart(zlf, katurupi, tongtong)."), false)
        .unwrap();
    assert_eq!(deleted.len(), 1);
    assert_eq!(store.predicate_keys().unwrap().len(), 1);

    // Wildcard with variable consistency: a(X, X) does not match a(b, c).
    assert!(store
        .delete_fact(&term("impart(X, X, X)."), false)
        .unwrap()
        .is_empty());

    // Wildcard matches and removes the rest.
    let deleted = store
        .delete_fact(&term("impart(zlf, _, _)."), false)
        .unwrap();
    assert_eq!(deleted.len(), 1);

    // remove_all deletes every match.
    store.put_fact(&term("impart(a, b, c).")).unwrap();
    store.put_fact(&term("impart(a, d, e).")).unwrap();
    let deleted = store.delete_fact(&term("impart(a, _, _)."), true).unwrap();
    assert_eq!(deleted.len(), 2);
    assert!(store.predicate_keys().unwrap().is_empty());
}

#[test]
fn delete_no_match_returns_empty() {
    let dir = tempfile::tempdir().unwrap();
    let storage = Storage::open(dir.path().join("db")).unwrap();
    let store = StorageFactStore::new(&storage);
    store
        .put_fact(&term("impart(zlf, katurupi, tongtong)."))
        .unwrap();
    assert!(store
        .delete_fact(&term("impart(other, _, _)."), false)
        .unwrap()
        .is_empty());
}

#[test]
fn predicate_keys_are_distinct_and_sorted() {
    let dir = tempfile::tempdir().unwrap();
    let storage = Storage::open(dir.path().join("db")).unwrap();
    let store = StorageFactStore::new(&storage);
    store.put_fact(&term("impart(a, b, c).")).unwrap();
    store.put_fact(&term("impart(a, b, d).")).unwrap();
    store.put_fact(&term("later(x, y, z).")).unwrap();

    let keys = store.predicate_keys().unwrap();
    assert_eq!(keys.len(), 2);
    assert_eq!(keys[0].name, "impart");
    assert_eq!(keys[0].arity, 3);
    assert_eq!(keys[1].name, "later");
    assert_eq!(keys[1].arity, 3);
}

#[test]
fn adversarial_predicate_names_do_not_leak() {
    let dir = tempfile::tempdir().unwrap();
    let storage = Storage::open(dir.path().join("db")).unwrap();
    let store = StorageFactStore::new(&storage);
    store.put_fact(&term("impart(a, b, c).")).unwrap();
    store.put_fact(&term("'impart/3'(a, b, c).")).unwrap();
    store.put_fact(&term("'impart/3:x/1'(a, b, c).")).unwrap();

    let impart_key = predicate_key(&term("impart(a, b, c).")).unwrap();
    let facts = store.facts_for(&impart_key).unwrap();
    assert_eq!(facts.len(), 1);
    assert_eq!(facts[0], term("impart(a, b, c)."));

    // The adversarial names appear as their own predicates, not as impart/3.
    let keys = store.predicate_keys().unwrap();
    assert_eq!(keys.len(), 3);
    assert!(keys.iter().any(|k| k.name == "impart/3" && k.arity == 3));
    assert!(keys
        .iter()
        .any(|k| k.name == "impart/3:x/1" && k.arity == 3));
}

#[test]
fn corrupted_record_is_skipped() {
    let dir = tempfile::tempdir().unwrap();
    let storage = Storage::open(dir.path().join("db")).unwrap();
    let store = StorageFactStore::new(&storage);
    store.put_fact(&term("impart(a, b, c).")).unwrap();

    // Corrupt the stored bytes: identity check must filter the record out.
    for (key, _) in storage.scan_prefix("fact:v1:").unwrap() {
        storage.put_raw(&key, b"garbage").unwrap();
    }
    let facts = store
        .facts_for(&predicate_key(&term("impart(a, b, c).")).unwrap())
        .unwrap();
    assert!(facts.is_empty());
}

#[test]
fn mismatched_identity_record_is_skipped() {
    let dir = tempfile::tempdir().unwrap();
    let storage = Storage::open(dir.path().join("db")).unwrap();
    let store = StorageFactStore::new(&storage);
    store.put_fact(&term("impart(a, b, c).")).unwrap();

    // Rewrite the record under a key with a different identity suffix while
    // keeping a valid deserializable value: the identity check (not the
    // deserialization path) must filter it out.
    let (key, value) = storage.scan_prefix("fact:v1:").unwrap().remove(0);
    storage.delete_raw(&key).unwrap();
    let (identity, rest) = key.rsplit_once(':').unwrap();
    let flipped = if identity.starts_with('0') {
        format!("1{}", identity.strip_prefix('0').unwrap_or_default())
    } else {
        format!("0{}", identity.strip_prefix('0').unwrap_or(identity))
    };
    storage
        .put_raw(&format!("{rest}:{flipped}"), &value)
        .unwrap();

    let facts = store
        .facts_for(&predicate_key(&term("impart(a, b, c).")).unwrap())
        .unwrap();
    assert!(facts.is_empty());
}
