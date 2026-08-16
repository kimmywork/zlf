use zlf_prolog::wam::{StorageFactProvider, StorageFactWriter, WamError, WamRuntime};
use zlf_prolog::PrologParser;
use zlf_storage::Storage;

#[test]
#[allow(clippy::too_many_lines)]
fn external_answer_limit_fails_large_scans_with_typed_error() {
    let dir = tempfile::tempdir().unwrap();
    let storage = Storage::open(dir.path().join("db")).unwrap();
    let writer = StorageFactWriter::new(&storage);
    for i in 0..20 {
        writer
            .apply_fact(
                &PrologParser::parse_fact(&format!("node(n{i})."))
                    .unwrap()
                    .head,
            )
            .unwrap();
    }

    let mut runtime = WamRuntime::new(64);
    runtime.set_external_answer_limit(10);
    let provider = StorageFactProvider::new(&storage);

    let error = runtime
        .query_all_with_provider_and_storage(
            &PrologParser::parse_term("node(X)").unwrap(),
            &provider,
            &storage,
        )
        .unwrap_err();
    match error {
        WamError::ExternalAnswerLimit {
            name,
            arity,
            limit,
            count,
        } => {
            assert_eq!(name, "node");
            assert_eq!(arity, 1);
            assert_eq!(limit, 10);
            // Early termination: the scan stopped at limit+1 (11), not the full 20.
            assert_eq!(count, 11);
        }
        other => panic!("expected ExternalAnswerLimit, got {other:?}"),
    }
}

#[test]
fn bounded_node_scan_stops_early_in_storage() {
    let dir = tempfile::tempdir().unwrap();
    let storage = Storage::open(dir.path().join("db")).unwrap();
    let writer = StorageFactWriter::new(&storage);
    for i in 0..20 {
        writer
            .apply_fact(
                &PrologParser::parse_fact(&format!("node(n{i})."))
                    .unwrap()
                    .head,
            )
            .unwrap();
    }

    let (nodes, exceeded) = storage.get_all_nodes_bounded(10).unwrap();
    assert_eq!(nodes.len(), 10);
    assert!(exceeded);

    let (nodes, exceeded) = storage.get_all_nodes_bounded(100).unwrap();
    assert_eq!(nodes.len(), 20);
    assert!(!exceeded);
}

#[test]
fn proof_node_limit_errors_with_typed_outcome() {
    let mut runtime = WamRuntime::new(64);
    runtime.set_proof_node_limit(5);
    runtime.add_fact(PrologParser::parse_fact("p(0).").unwrap().head);
    runtime.add_rule(PrologParser::parse_rule("p(N) :- N > 0, M is N - 1, p(M).").unwrap());
    let provider = zlf_prolog::wam::StaticFactProvider::new(vec![]);

    let error = runtime
        .query_all_with_provider_with_proof(&PrologParser::parse_term("p(10)").unwrap(), &provider)
        .unwrap_err();
    assert!(matches!(error, WamError::ProofLimit { limit: 5 }));
}

#[test]
fn external_answer_limit_high_enough_returns_all_answers() {
    let dir = tempfile::tempdir().unwrap();
    let storage = Storage::open(dir.path().join("db")).unwrap();
    let writer = StorageFactWriter::new(&storage);
    for i in 0..20 {
        writer
            .apply_fact(
                &PrologParser::parse_fact(&format!("node(n{i})."))
                    .unwrap()
                    .head,
            )
            .unwrap();
    }

    let mut runtime = WamRuntime::new(64);
    runtime.set_external_answer_limit(100);
    let provider = StorageFactProvider::new(&storage);

    let rows = runtime
        .query_all_with_provider_and_storage(
            &PrologParser::parse_term("node(X)").unwrap(),
            &provider,
            &storage,
        )
        .unwrap();
    assert_eq!(rows.len(), 20);
}

#[test]
fn default_limit_is_high_and_does_not_trip_small_queries() {
    let dir = tempfile::tempdir().unwrap();
    let storage = Storage::open(dir.path().join("db")).unwrap();
    let writer = StorageFactWriter::new(&storage);
    writer
        .apply_fact(&PrologParser::parse_fact("node(a).").unwrap().head)
        .unwrap();

    let runtime = WamRuntime::new(64);
    let provider = StorageFactProvider::new(&storage);
    let rows = runtime
        .query_all_with_provider_and_storage(
            &PrologParser::parse_term("node(X)").unwrap(),
            &provider,
            &storage,
        )
        .unwrap();
    assert_eq!(rows.len(), 1);
}

#[test]
fn bounded_edge_type_scan_stops_early() {
    let dir = tempfile::tempdir().unwrap();
    let storage = Storage::open(dir.path().join("db")).unwrap();
    let writer = StorageFactWriter::new(&storage);
    for i in 0..20 {
        writer
            .apply_fact(
                &PrologParser::parse_fact(&format!("edge(n{i}, next, n{}).", i + 1))
                    .unwrap()
                    .head,
            )
            .unwrap();
    }

    let mut runtime = WamRuntime::new(64);
    runtime.set_external_answer_limit(10);
    let provider = StorageFactProvider::new(&storage);

    let error = runtime
        .query_all_with_provider_and_storage(
            &PrologParser::parse_term("next(X, Y)").unwrap(),
            &provider,
            &storage,
        )
        .unwrap_err();
    match error {
        WamError::ExternalAnswerLimit { name, count, .. } => {
            assert_eq!(name, "next");
            // Early termination: stopped at limit+1, not the full 20.
            assert_eq!(count, 11);
        }
        other => panic!("expected ExternalAnswerLimit, got {other:?}"),
    }
}

#[test]
fn larger_workload_errors_without_materializing_everything() {
    let dir = tempfile::tempdir().unwrap();
    let storage = Storage::open(dir.path().join("db")).unwrap();
    let writer = StorageFactWriter::new(&storage);
    for i in 0..5_000 {
        writer
            .apply_fact(
                &PrologParser::parse_fact(&format!("node(n{i})."))
                    .unwrap()
                    .head,
            )
            .unwrap();
    }

    let mut runtime = WamRuntime::new(64);
    runtime.set_external_answer_limit(100);
    let provider = StorageFactProvider::new(&storage);

    let error = runtime
        .query_all_with_provider_and_storage(
            &PrologParser::parse_term("node(X)").unwrap(),
            &provider,
            &storage,
        )
        .unwrap_err();
    assert!(matches!(
        error,
        WamError::ExternalAnswerLimit { limit: 100, .. }
    ));
}
