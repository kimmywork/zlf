use zlf_prolog::wam::{
    analyze, extract_signed_dependencies, CompiledRuleArtifact, Polarity, PredicateKey,
    StorageRuleStore, WamError,
};
use zlf_prolog::{PrologParser, PrologRule};
use zlf_storage::Storage;

fn rule(source: &str) -> PrologRule {
    PrologParser::parse_rule(source).unwrap()
}

fn artifact(source: &str) -> CompiledRuleArtifact {
    let rule = match PrologParser::parse_rule(source) {
        Ok(rule) => rule,
        Err(_) => {
            let fact = PrologParser::parse_fact(source).unwrap();
            PrologRule {
                head: fact.head,
                body: vec![],
            }
        }
    };
    CompiledRuleArtifact::compile(&rule).unwrap()
}

fn deps(source: &str) -> Vec<(String, usize, Polarity)> {
    extract_signed_dependencies(&rule(source))
        .unwrap()
        .into_iter()
        .map(|dependency| {
            (
                dependency.predicate.name,
                dependency.predicate.arity,
                dependency.polarity,
            )
        })
        .collect()
}

#[test]
fn extraction_flips_parity_under_negation() {
    assert_eq!(
        deps("p(X) :- q(X)."),
        vec![("q".into(), 1, Polarity::Positive)]
    );
    assert_eq!(
        deps("p(X) :- \\+ q(X)."),
        vec![("q".into(), 1, Polarity::Negative)]
    );
    assert_eq!(
        deps("p(X) :- \\+ \\+ q(X)."),
        vec![("q".into(), 1, Polarity::Positive)]
    );
    assert_eq!(
        deps("p(X) :- q(X), \\+ r(X)."),
        vec![
            ("q".into(), 1, Polarity::Positive),
            ("r".into(), 1, Polarity::Negative)
        ]
    );
}

#[test]
fn extraction_descends_through_meta_call_wrappers() {
    assert_eq!(
        deps("p(X) :- call(\\+ q(X))."),
        vec![("q".into(), 1, Polarity::Negative)]
    );
    assert_eq!(
        deps("p(X) :- once(q(X))."),
        vec![("q".into(), 1, Polarity::Positive)]
    );
    assert_eq!(
        deps("p(X) :- (\\+ q(X)) ; r(X)."),
        vec![
            ("q".into(), 1, Polarity::Negative),
            ("r".into(), 1, Polarity::Positive)
        ]
    );
    assert_eq!(
        deps("p(X) :- (q(X) -> r(X))."),
        vec![
            ("q".into(), 1, Polarity::Positive),
            ("r".into(), 1, Polarity::Positive)
        ]
    );
    assert_eq!(
        deps("p(X) :- call(q, X, Y)."),
        vec![("q".into(), 2, Polarity::Positive)]
    );
}

#[test]
fn extraction_rejects_non_ground_meta_calls() {
    assert!(matches!(
        extract_signed_dependencies(&rule("p(X) :- call(Y).")),
        Err(WamError::NonGroundMetaCall)
    ));
    assert!(matches!(
        extract_signed_dependencies(&rule("p(X) :- \\+ call(Y).")),
        Err(WamError::NonGroundMetaCall)
    ));
    assert!(matches!(
        extract_signed_dependencies(&rule("p(X) :- Y.")),
        Err(WamError::NonGroundMetaCall)
    ));
}

#[test]
fn analysis_accepts_stratified_programs() {
    let report = analyze(&[artifact("p(X) :- \\+ q(X)."), artifact("q(a).")]).unwrap();
    assert!(report.is_stratified());
    assert_eq!(
        report.strata[&PredicateKey {
            name: "q".into(),
            arity: 1
        }],
        0
    );
    assert_eq!(
        report.strata[&PredicateKey {
            name: "p".into(),
            arity: 1
        }],
        1
    );
}

#[test]
fn analysis_rejects_direct_negative_recursion() {
    let report = analyze(&[artifact("p :- \\+ p.")]).unwrap();
    assert!(!report.is_stratified());
    assert_eq!(report.violations.len(), 1);
    assert_eq!(report.violations[0].predicates.len(), 1);
    assert_eq!(report.violations[0].predicates[0].name, "p");
}

#[test]
fn analysis_rejects_mutual_negative_recursion() {
    let report = analyze(&[artifact("p :- \\+ q."), artifact("q :- p.")]).unwrap();
    assert!(!report.is_stratified());
    assert_eq!(report.violations.len(), 1);
    let names: Vec<&str> = report.violations[0]
        .predicates
        .iter()
        .map(|key| key.name.as_str())
        .collect();
    assert!(names.contains(&"p"));
    assert!(names.contains(&"q"));
}

#[test]
fn analysis_accepts_positive_cycles_at_same_stratum() {
    let report = analyze(&[artifact("p :- q."), artifact("q :- p.")]).unwrap();
    assert!(report.is_stratified());
    let p = PredicateKey {
        name: "p".into(),
        arity: 0,
    };
    let q = PredicateKey {
        name: "q".into(),
        arity: 0,
    };
    assert_eq!(report.strata[&p], 0);
    assert_eq!(report.strata[&q], 0);
}

#[test]
fn analysis_drops_external_predicate_edges() {
    // node/1 has no user-rule clause: negating it is always safe.
    let report = analyze(&[
        artifact("p(X) :- \\+ node(X)."),
        artifact("q(X) :- node(X)."),
    ])
    .unwrap();
    assert!(report.is_stratified());
    assert_eq!(
        report.strata[&PredicateKey {
            name: "p".into(),
            arity: 1
        }],
        0
    );
}

#[test]
fn store_writes_rule_and_strat_pair_atomically() {
    let dir = tempfile::tempdir().unwrap();
    let storage = Storage::open(dir.path().join("db")).unwrap();
    let store = StorageRuleStore::new(&storage);

    store
        .add_compiled_rule(&artifact("p(X) :- \\+ q(X)."))
        .unwrap();
    assert_eq!(storage.scan_prefix("rule:").unwrap().len(), 1);
    assert_eq!(storage.scan_prefix("strat:").unwrap().len(), 1);
}

#[test]
fn store_rejects_non_stratified_without_writing() {
    let dir = tempfile::tempdir().unwrap();
    let storage = Storage::open(dir.path().join("db")).unwrap();
    let store = StorageRuleStore::new(&storage);

    let error = store
        .add_compiled_rule(&artifact("p :- \\+ p."))
        .unwrap_err();
    assert!(matches!(error, WamError::NonStratified { .. }));
    assert!(storage.scan_prefix("rule:").unwrap().is_empty());
    assert!(storage.scan_prefix("strat:").unwrap().is_empty());
}

#[test]
fn store_removal_deletes_rule_and_strat_pair() {
    let dir = tempfile::tempdir().unwrap();
    let storage = Storage::open(dir.path().join("db")).unwrap();
    let store = StorageRuleStore::new(&storage);
    store
        .add_compiled_rule(&artifact("p(X) :- \\+ q(X)."))
        .unwrap();

    let removed = store
        .remove_rule(&rule("p(X) :- \\+ q(X)."), false)
        .unwrap();
    assert_eq!(removed, 1);
    assert!(storage.scan_prefix("rule:").unwrap().is_empty());
    assert!(storage.scan_prefix("strat:").unwrap().is_empty());
}

#[test]
fn strata_are_identical_after_reload() {
    let dir = tempfile::tempdir().unwrap();
    let storage = Storage::open(dir.path().join("db")).unwrap();
    let store = StorageRuleStore::new(&storage);
    store
        .add_compiled_rule(&artifact("p(X) :- \\+ q(X)."))
        .unwrap();
    store.add_compiled_rule(&artifact("q(a).")).unwrap();

    let reloaded = StorageRuleStore::new(&storage).all_rules().unwrap();
    let report = analyze(&reloaded).unwrap();
    assert!(report.is_stratified());
    let q = PredicateKey {
        name: "q".into(),
        arity: 1,
    };
    let p = PredicateKey {
        name: "p".into(),
        arity: 1,
    };
    assert_eq!(report.strata[&q], 0);
    assert_eq!(report.strata[&p], 1);
}
