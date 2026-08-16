use std::sync::Arc;

use tempfile::tempdir;
use zlf_prolog::wam::{
    FactKey, PredicateKey, RocksTableBackend, StorageFactProvider, StorageFactWriter, TableManager,
    WamRuntime,
};
use zlf_prolog::{PrologParser, Term};
use zlf_storage::Storage;

fn term(source: &str) -> Term {
    PrologParser::parse_term(source).unwrap()
}

fn runtime(manager: Arc<TableManager>) -> WamRuntime {
    let mut runtime = WamRuntime::new(64);
    runtime.set_table_manager(manager);
    runtime.add_rule(PrologParser::parse_rule("reachable(X,Y) :- edge(X, next, Y).").unwrap());
    runtime.add_rule(
        PrologParser::parse_rule("reachable(X,Y) :- reachable(X,Z), edge(Z, next, Y).").unwrap(),
    );
    runtime.declare_tabled(PredicateKey {
        name: "reachable".to_string(),
        arity: 2,
    });
    runtime
}

#[test]
#[allow(clippy::too_many_lines)]
fn insert_delta_resumes_incrementally_and_matches_full_recompute() {
    let temp = tempdir().unwrap();
    let storage = Arc::new(Storage::open(temp.path().join("db")).unwrap());
    let writer = StorageFactWriter::new(&storage);
    writer.apply_fact(&term("edge(a, next, b).")).unwrap();
    writer.apply_fact(&term("edge(b, next, c).")).unwrap();

    let manager = Arc::new(TableManager::with_backend(Arc::new(
        RocksTableBackend::new(Arc::clone(&storage)),
    )));
    let provider = StorageFactProvider::new(&storage);
    let runtime = runtime(Arc::clone(&manager));

    let before = runtime
        .query_all_with_provider_and_storage(&term("reachable(a, X)"), &provider, &storage)
        .unwrap();
    assert_eq!(before.len(), 2);

    // Insert a new edge, then invalidate (insert-only) as apply_fact does.
    writer.apply_fact(&term("edge(c, next, d).")).unwrap();
    manager
        .invalidate_facts_inserted(
            &[FactKey::Edge {
                source: "c".to_string(),
                edge_type: "next".to_string(),
                target: "d".to_string(),
            }],
            &[PredicateKey {
                name: "edge".to_string(),
                arity: 3,
            }],
        )
        .unwrap();

    let after = runtime
        .query_all_with_provider_and_storage(&term("reachable(a, X)"), &provider, &storage)
        .unwrap();
    let xs: Vec<&Term> = after.iter().map(|row| row.get("X").unwrap()).collect();
    assert_eq!(after.len(), 3);
    assert!(xs.contains(&&term("b")));
    assert!(xs.contains(&&term("c")));
    assert!(xs.contains(&&term("d")));

    // The incremental resume was used, not a full recompute.
    assert_eq!(manager.metrics().delta_resumes, 1);
    assert_eq!(manager.metrics().full_recomputes, 0);
}

#[test]
fn delete_falls_back_to_full_recompute() {
    let temp = tempdir().unwrap();
    let storage = Arc::new(Storage::open(temp.path().join("db")).unwrap());
    let writer = StorageFactWriter::new(&storage);
    writer.apply_fact(&term("edge(a, next, b).")).unwrap();
    writer.apply_fact(&term("edge(b, next, c).")).unwrap();

    let manager = Arc::new(TableManager::with_backend(Arc::new(
        RocksTableBackend::new(Arc::clone(&storage)),
    )));
    let provider = StorageFactProvider::new(&storage);
    let runtime = runtime(Arc::clone(&manager));

    runtime
        .query_all_with_provider_and_storage(&term("reachable(a, X)"), &provider, &storage)
        .unwrap();

    // Actually delete the edge, then invalidate (delete -> full recompute).
    writer.retract_fact(&term("edge(b, next, c).")).unwrap();
    manager
        .invalidate_facts_deleted(&[FactKey::Edge {
            source: "b".to_string(),
            edge_type: "next".to_string(),
            target: "c".to_string(),
        }])
        .unwrap();

    let after = runtime
        .query_all_with_provider_and_storage(&term("reachable(a, X)"), &provider, &storage)
        .unwrap();
    assert_eq!(after.len(), 1);
    assert_eq!(manager.metrics().delta_resumes, 0);
    assert_eq!(manager.metrics().full_recomputes, 1);
}
