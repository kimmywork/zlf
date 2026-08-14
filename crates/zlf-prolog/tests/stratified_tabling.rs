use std::sync::Arc;

use tempfile::tempdir;
use zlf_prolog::wam::{
    PredicateKey, RocksTableBackend, StaticFactProvider, StorageFactProvider, StorageFactWriter,
    TableKey, TableManager, TableState, WamRuntime,
};
use zlf_prolog::{PrologParser, Term};
use zlf_storage::Storage;

fn term(source: &str) -> Term {
    PrologParser::parse_term(source).unwrap()
}

fn runtime(manager: Arc<TableManager>, tabled: &[(&str, usize)], rules: &[&str]) -> WamRuntime {
    let mut runtime = WamRuntime::new(64);
    runtime.set_table_manager(manager);
    for rule in rules {
        runtime.add_rule(PrologParser::parse_rule(rule).unwrap());
    }
    for (name, arity) in tabled {
        runtime.declare_tabled(PredicateKey {
            name: (*name).to_string(),
            arity: *arity,
        });
    }
    runtime
}

fn manager(storage: &Arc<Storage>) -> Arc<TableManager> {
    Arc::new(TableManager::with_backend(Arc::new(
        RocksTableBackend::new(Arc::clone(storage)),
    )))
}

fn setup() -> (tempfile::TempDir, Arc<Storage>, Arc<TableManager>) {
    let temp = tempdir().unwrap();
    let storage = Arc::new(Storage::open(temp.path().join("db")).unwrap());
    let writer = StorageFactWriter::new(&storage);
    writer.apply_fact(&term("edge(b, kind, a).")).unwrap();
    writer.apply_fact(&term("node(c).")).unwrap();
    let manager = manager(&storage);
    (temp, storage, manager)
}

#[test]
fn tabled_negation_answers_by_absence_over_completed_lower_stratum() {
    let (_, storage, manager) = setup();
    let runtime = runtime(
        Arc::clone(&manager),
        &[("q", 1), ("p", 1)],
        &["q(X) :- edge(X, kind, a).", "p(X) :- \\+ q(X)."],
    );
    let provider = StorageFactProvider::new(&storage);

    // q(b) holds, so \+ q(X) fails for X=b and p(X) has no answers.
    let rows = runtime
        .query_all_with_provider(&term("p(X)"), &provider)
        .unwrap();
    assert_eq!(rows.len(), 0);
    // p(b) fails; p(c) succeeds by absence.
    assert_eq!(
        runtime
            .query_all_with_provider(&term("p(b)"), &provider)
            .unwrap()
            .len(),
        0
    );
    assert_eq!(
        runtime
            .query_all_with_provider(&term("p(c)"), &provider)
            .unwrap()
            .len(),
        1
    );

    // q's table was completed as a side effect of the negation gate.
    let entry = manager
        .lookup(&TableKey::from_call(&term("q(X)")).unwrap())
        .unwrap()
        .unwrap();
    assert_eq!(entry.state, TableState::Complete);
}

#[test]
fn double_negation_materializes_and_succeeds() {
    let (_, storage, manager) = setup();
    let runtime = runtime(
        Arc::clone(&manager),
        &[("q", 1), ("p", 1)],
        &["q(X) :- edge(X, kind, a).", "p(b) :- \\+ \\+ q(b)."],
    );
    let provider = StorageFactProvider::new(&storage);

    let rows = runtime
        .query_all_with_provider(&term("p(b)"), &provider)
        .unwrap();
    assert_eq!(rows.len(), 1);
}

#[test]
fn negated_table_left_evaluating_errors_instead_of_answering() {
    let (_, storage, manager) = setup();
    let runtime = runtime(
        Arc::clone(&manager),
        &[("q", 1), ("p", 1)],
        &["q(X) :- edge(X, kind, a).", "p(X) :- \\+ q(X)."],
    );
    let provider = StorageFactProvider::new(&storage);

    // Seed q's table in an Evaluating state (as a prior interrupted run would).
    manager
        .begin(TableKey::from_call(&term("q(X)")).unwrap())
        .unwrap();

    let error = runtime
        .query_all_with_provider(&term("p(X)"), &provider)
        .unwrap_err();
    assert!(
        error.to_string().contains("negated table not complete"),
        "unexpected error: {error}"
    );
}

#[test]
fn tabled_programs_without_negation_behave_as_before() {
    let (_, storage, manager) = setup();
    let mut runtime = runtime(
        Arc::clone(&manager),
        &[("reach", 2)],
        &[
            "reach(X, Y) :- edge(X, kind, Y).",
            "reach(X, Y) :- reach(X, Z), edge(Z, kind, Y).",
        ],
    );
    runtime.add_fact(term("edge(a, kind, b)."));
    runtime.add_fact(term("edge(b, kind, c)."));
    let provider = StorageFactProvider::new(&storage);

    let rows = runtime
        .query_all_with_provider(&term("reach(a, X)"), &provider)
        .unwrap();
    assert_eq!(rows.len(), 2);
}

#[test]
fn mutation_builtins_stay_rejected_in_tabled_bodies() {
    let (_, _storage, manager) = setup();
    let runtime = runtime(
        Arc::clone(&manager),
        &[("p", 1)],
        &["p(X) :- assertz(q(X))."],
    );
    let provider = StaticFactProvider::new(vec![]);

    let error = runtime
        .query_all_with_provider(&term("p(X)"), &provider)
        .unwrap_err();
    assert!(error.to_string().contains("unsupported control"));
}
