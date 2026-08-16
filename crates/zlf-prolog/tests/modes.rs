use zlf_prolog::wam::{infer_modes, parse_mode_spec, ArgumentMode, CompiledRuleArtifact};
use zlf_prolog::{PrologParser, PrologRule};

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

#[test]
fn parse_mode_spec_reads_in_out_unknown() {
    let (key, modes) =
        parse_mode_spec(&PrologParser::parse_term("p(in, out, unknown)").unwrap()).unwrap();
    assert_eq!(key.name, "p");
    assert_eq!(key.arity, 3);
    assert_eq!(
        modes,
        vec![ArgumentMode::In, ArgumentMode::Out, ArgumentMode::Unknown]
    );
}

#[test]
fn parse_mode_spec_rejects_non_mode_atoms() {
    assert!(parse_mode_spec(&PrologParser::parse_term("p(in, banana)").unwrap()).is_none());
    assert!(parse_mode_spec(&PrologParser::parse_term("p(X, in)").unwrap()).is_none());
    assert!(parse_mode_spec(&PrologParser::parse_term("42").unwrap()).is_none());
}

#[test]
fn inference_marks_ground_arguments_in_and_variables_unknown() {
    let modes = infer_modes(&[artifact("p(X, c)."), artifact("p(Y, c).")]);
    let key = zlf_prolog::wam::PredicateKey {
        name: "p".into(),
        arity: 2,
    };
    assert_eq!(modes[&key], vec![ArgumentMode::Unknown, ArgumentMode::In]);
}

#[test]
fn inference_degrades_conflicting_arguments_to_unknown() {
    let modes = infer_modes(&[artifact("p(X, c)."), artifact("p(d, c).")]);
    let key = zlf_prolog::wam::PredicateKey {
        name: "p".into(),
        arity: 2,
    };
    assert_eq!(modes[&key], vec![ArgumentMode::Unknown, ArgumentMode::In]);
}

#[test]
fn inference_treats_compound_with_variables_as_not_in() {
    let modes = infer_modes(&[artifact("p(f(X), c).")]);
    let key = zlf_prolog::wam::PredicateKey {
        name: "p".into(),
        arity: 2,
    };
    assert_eq!(modes[&key], vec![ArgumentMode::Unknown, ArgumentMode::In]);
}

#[test]
fn inference_marks_fully_ground_facts_in() {
    let modes = infer_modes(&[artifact("p(a, b).")]);
    let key = zlf_prolog::wam::PredicateKey {
        name: "p".into(),
        arity: 2,
    };
    assert_eq!(modes[&key], vec![ArgumentMode::In, ArgumentMode::In]);
}
