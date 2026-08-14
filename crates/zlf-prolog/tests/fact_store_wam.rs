use zlf_prolog::wam::{
    term_to_fact_key, CompositeFactProvider, FactKey, FactStoreProvider, StorageFactProvider,
    StorageFactStore, StorageFactWriter, WamError, WamRuntime,
};
use zlf_prolog::{PrologParser, Term};
use zlf_storage::Storage;

fn term(source: &str) -> Term {
    PrologParser::parse_fact(source).unwrap().head
}

fn atom(name: &str) -> Term {
    Term::Atom(name.to_string())
}

fn var(name: &str) -> Term {
    Term::Variable(name.to_string())
}

fn compound(name: &str, args: Vec<Term>) -> Term {
    Term::Compound {
        name: name.to_string(),
        args,
    }
}

fn provider<'a>(
    fact_store: &'a FactStoreProvider<'a>,
    storage_provider: &'a StorageFactProvider<'a>,
) -> CompositeFactProvider<'a> {
    CompositeFactProvider::new()
        .with(storage_provider)
        .with(fact_store)
}

#[test]
#[allow(clippy::too_many_lines)]
fn logical_fact_query_exact_and_partial() {
    let dir = tempfile::tempdir().unwrap();
    let storage = Storage::open(dir.path().join("db")).unwrap();
    StorageFactWriter::new(&storage)
        .apply_fact(&term("impart(zlf, katurupi, tongtong)."))
        .unwrap();

    let fact_store = FactStoreProvider::new(&storage);
    let storage_provider = StorageFactProvider::new(&storage);
    let provider = provider(&fact_store, &storage_provider);
    let runtime = WamRuntime::new(64);

    let rows = runtime
        .query_all_with_provider_and_storage(
            &compound("impart", vec![atom("zlf"), var("From"), var("To")]),
            &provider,
            &storage,
        )
        .unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].get("From"), Some(&atom("katurupi")));
    assert_eq!(rows[0].get("To"), Some(&atom("tongtong")));

    let rows = runtime
        .query_all_with_provider_and_storage(
            &compound(
                "impart",
                vec![var("Who"), atom("katurupi"), atom("tongtong")],
            ),
            &provider,
            &storage,
        )
        .unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].get("Who"), Some(&atom("zlf")));

    let rows = runtime
        .query_all_with_provider_and_storage(
            &compound("impart", vec![atom("x"), atom("y"), atom("z")]),
            &provider,
            &storage,
        )
        .unwrap();
    assert!(rows.is_empty());
}

#[test]
#[allow(clippy::too_many_lines)]
fn asserta_and_assertz_persist_logical_facts() {
    let dir = tempfile::tempdir().unwrap();
    let storage = Storage::open(dir.path().join("db")).unwrap();
    let fact_store = FactStoreProvider::new(&storage);
    let storage_provider = StorageFactProvider::new(&storage);
    let provider = provider(&fact_store, &storage_provider);
    let runtime = WamRuntime::new(64);

    let rows = runtime
        .query_all_with_provider_and_storage(
            &compound("assertz", vec![term("impart(zlf, katurupi, tongtong).")]),
            &provider,
            &storage,
        )
        .unwrap();
    assert_eq!(rows.len(), 1);
    let rows = runtime
        .query_all_with_provider_and_storage(
            &compound("asserta", vec![term("impart(zlf, tongtong, katurupi).")]),
            &provider,
            &storage,
        )
        .unwrap();
    assert_eq!(rows.len(), 1);

    let rows = runtime
        .query_all_with_provider_and_storage(
            &compound("impart", vec![atom("zlf"), var("X"), var("Y")]),
            &provider,
            &storage,
        )
        .unwrap();
    assert_eq!(rows.len(), 2);
    let pairs: Vec<(Option<&Term>, Option<&Term>)> = rows
        .iter()
        .map(|row| (row.get("X"), row.get("Y")))
        .collect();
    assert!(pairs.contains(&(Some(&atom("katurupi")), Some(&atom("tongtong")))));
    assert!(pairs.contains(&(Some(&atom("tongtong")), Some(&atom("katurupi")))));
}

#[test]
fn duplicate_assert_yields_single_answer() {
    let dir = tempfile::tempdir().unwrap();
    let storage = Storage::open(dir.path().join("db")).unwrap();
    let fact_store = FactStoreProvider::new(&storage);
    let storage_provider = StorageFactProvider::new(&storage);
    let provider = provider(&fact_store, &storage_provider);
    let runtime = WamRuntime::new(64);

    let fact = term("impart(zlf, a, b).");
    runtime
        .query_all_with_provider_and_storage(
            &compound("assertz", vec![fact.clone()]),
            &provider,
            &storage,
        )
        .unwrap();
    runtime
        .query_all_with_provider_and_storage(&compound("assertz", vec![fact]), &provider, &storage)
        .unwrap();

    let rows = runtime
        .query_all_with_provider_and_storage(
            &compound("impart", vec![var("A"), var("B"), var("C")]),
            &provider,
            &storage,
        )
        .unwrap();
    assert_eq!(rows.len(), 1);
}

#[test]
#[allow(clippy::too_many_lines)]
fn retract_and_retractall_logical_facts() {
    let dir = tempfile::tempdir().unwrap();
    let storage = Storage::open(dir.path().join("db")).unwrap();
    StorageFactWriter::new(&storage)
        .apply_fact(&term("impart(zlf, katurupi, tongtong)."))
        .unwrap();
    StorageFactWriter::new(&storage)
        .apply_fact(&term("impart(zlf, tongtong, katurupi)."))
        .unwrap();

    let fact_store = FactStoreProvider::new(&storage);
    let storage_provider = StorageFactProvider::new(&storage);
    let provider = provider(&fact_store, &storage_provider);
    let runtime = WamRuntime::new(64);

    let rows = runtime
        .query_all_with_provider_and_storage(
            &compound("retract", vec![term("impart(zlf, katurupi, tongtong).")]),
            &provider,
            &storage,
        )
        .unwrap();
    assert_eq!(rows.len(), 1);

    let rows = runtime
        .query_all_with_provider_and_storage(
            &compound("impart", vec![var("A"), var("B"), var("C")]),
            &provider,
            &storage,
        )
        .unwrap();
    assert_eq!(rows.len(), 1);

    let rows = runtime
        .query_all_with_provider_and_storage(
            &compound(
                "retractall",
                vec![compound("impart", vec![atom("zlf"), var("_"), var("_")])],
            ),
            &provider,
            &storage,
        )
        .unwrap();
    assert_eq!(rows.len(), 1);

    let rows = runtime
        .query_all_with_provider_and_storage(
            &compound("impart", vec![var("A"), var("B"), var("C")]),
            &provider,
            &storage,
        )
        .unwrap();
    assert!(rows.is_empty());
}

#[test]
fn wildcard_retract_respects_variable_consistency() {
    let dir = tempfile::tempdir().unwrap();
    let storage = Storage::open(dir.path().join("db")).unwrap();
    let store = StorageFactStore::new(&storage);
    store.put_fact(&term("a(b, b, c).")).unwrap();
    store.put_fact(&term("a(b, d, c).")).unwrap();

    // a(X, X, c) matches a(b, b, c) but not a(b, d, c).
    let deleted = store.delete_fact(&term("a(X, X, c)."), false).unwrap();
    assert_eq!(deleted, vec![term("a(b, b, c).")]);
    assert_eq!(store.predicate_keys().unwrap().len(), 1);

    // Remaining fact stays.
    let remaining = store
        .facts_for(&zlf_prolog::wam::predicate_key(&term("a(x, y, z).")).unwrap())
        .unwrap();
    assert_eq!(remaining, vec![term("a(b, d, c).")]);
}

#[test]
fn identity_agreement_between_write_and_fact_key() {
    let dir = tempfile::tempdir().unwrap();
    let storage = Storage::open(dir.path().join("db")).unwrap();
    let fact = term("impart(zlf, katurupi, tongtong).");
    StorageFactWriter::new(&storage).apply_fact(&fact).unwrap();

    let stored_keys = storage.scan_prefix("fact:v1:").unwrap();
    assert_eq!(stored_keys.len(), 1);
    let identity_in_key = stored_keys[0].0.rsplit_once(':').unwrap().1.to_string();

    let key = term_to_fact_key(&fact).unwrap();
    match key {
        FactKey::Logical {
            predicate,
            arity,
            identity,
        } => {
            assert_eq!(predicate, "impart");
            assert_eq!(arity, 3);
            assert_eq!(identity, identity_in_key);
        }
        other => panic!("expected logical fact key, got {other:?}"),
    }
}

#[test]
fn graph_shortcuts_preserved_for_unary_and_binary() {
    let dir = tempfile::tempdir().unwrap();
    let storage = Storage::open(dir.path().join("db")).unwrap();
    let writer = StorageFactWriter::new(&storage);
    writer.apply_fact(&term("node(zlf).")).unwrap();
    writer.apply_fact(&term("knows(zlf, tongtong).")).unwrap();

    assert!(storage.get_node("zlf").unwrap().is_some());
    assert!(storage.get_edge("zlf:knows:tongtong").unwrap().is_some());
    assert!(storage.scan_prefix("fact:v1:").unwrap().is_empty());

    let fact_store = FactStoreProvider::new(&storage);
    let storage_provider = StorageFactProvider::new(&storage);
    let provider = provider(&fact_store, &storage_provider);
    let runtime = WamRuntime::new(64);

    let rows = runtime
        .query_all_with_provider_and_storage(
            &compound("knows", vec![atom("zlf"), var("Who")]),
            &provider,
            &storage,
        )
        .unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].get("Who"), Some(&atom("tongtong")));
}

#[test]
#[allow(clippy::too_many_lines)]
fn r5_shortcut_with_props_is_logical_fact_not_edge() {
    let dir = tempfile::tempdir().unwrap();
    let storage = Storage::open(dir.path().join("db")).unwrap();
    let writer = StorageFactWriter::new(&storage);

    // Canonical edge/4 creates a property-bearing edge.
    writer
        .apply_fact(&term("edge(carol, likes, dave, { since: 2024 })."))
        .unwrap();
    let edge = storage.get_edge("carol:likes:dave").unwrap().unwrap();
    assert_eq!(
        edge.get_property("since"),
        Some(&zlf_core::Value::Number(2024.0))
    );

    // The former P/3 shortcut does not create an edge; it is a logical fact.
    writer
        .apply_fact(&term("knows(eve, frank, { since: 2024 })."))
        .unwrap();
    assert!(storage.get_edge("eve:knows:frank").unwrap().is_none());

    let fact_store = FactStoreProvider::new(&storage);
    let storage_provider = StorageFactProvider::new(&storage);
    let provider = provider(&fact_store, &storage_provider);
    let runtime = WamRuntime::new(64);

    let rows = runtime
        .query_all_with_provider_and_storage(
            &compound("knows", vec![atom("eve"), atom("frank"), var("Props")]),
            &provider,
            &storage,
        )
        .unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(
        rows[0].get("Props"),
        Some(&Term::Object(vec![(
            "since".to_string(),
            Term::Integer(2024)
        )]))
    );
}

#[test]
fn term_to_fact_key_returns_none_for_reserved_and_wildcard() {
    // Reserved pairs are not storable logical facts, so no fact key exists.
    assert!(term_to_fact_key(&term("bm25(a, b, c).")).is_none());
    // Wildcard retract patterns cannot reproduce write-time identity and
    // must fall back to predicate-level invalidation.
    assert!(term_to_fact_key(&term("impart(zlf, _, _).")).is_none());
}

#[test]
fn write_errors_are_loud() {
    let dir = tempfile::tempdir().unwrap();
    let storage = Storage::open(dir.path().join("db")).unwrap();
    let writer = StorageFactWriter::new(&storage);

    assert!(matches!(
        writer.apply_fact(&term("impart(X, y, z).")),
        Err(WamError::NonGroundFact)
    ));
    let reserved =
        |fact: &str, expect_name: &str, expect_arity: usize| match writer.apply_fact(&term(fact)) {
            Err(WamError::ReservedPredicate { name, arity }) => {
                assert_eq!(name, expect_name);
                assert_eq!(arity, expect_arity);
            }
            other => panic!("expected reserved predicate error, got {other:?}"),
        };
    reserved("bm25(a, b, c).", "bm25", 3);
    // Canonical names are reserved for the logical branch (arity >= 3).
    reserved("label(a, b, c).", "label", 3);
    reserved("node(a, b, c, d).", "node", 4);
    assert!(matches!(
        writer.retract_fact(&term("bm25(a, b, c).")),
        Err(WamError::Provider(_))
    ));
    assert!(storage.scan_prefix("fact:v1:").unwrap().is_empty());
}
