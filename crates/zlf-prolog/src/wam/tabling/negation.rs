use std::collections::HashSet;

use crate::parser::Term;
use crate::wam::error::WamResult;
use crate::wam::predicate::{predicate_key, PredicateKey};
use crate::wam::runtime::WamRuntime;

use super::table_error;
use super::{TableKey, TableState};

/// Collect plain tabled predicates outside the rule's recursive component
/// that sit under an odd or even number of `\+` wrappers. Wrapper descent
/// (`call/once/;/->`) happens only inside `\+` subtrees, so programs without
/// negation see no change (S1.6.4).
pub(crate) fn negated_tabled_goals(
    runtime: &WamRuntime,
    body: &[Term],
    component: &HashSet<PredicateKey>,
) -> Vec<Term> {
    let mut goals = Vec::new();
    for body_goal in body {
        walk_negation(body_goal, false, runtime, component, &mut goals);
    }
    goals
}

fn walk_negation(
    term: &Term,
    under_negation: bool,
    runtime: &WamRuntime,
    component: &HashSet<PredicateKey>,
    goals: &mut Vec<Term>,
) {
    let Term::Compound { name, args } = term else {
        return;
    };
    match (name.as_str(), args.as_slice()) {
        ("\\+", [argument]) => walk_negation(argument, true, runtime, component, goals),
        ("call", [argument]) | ("once", [argument]) if under_negation => {
            walk_negation(argument, under_negation, runtime, component, goals);
        }
        (",", [left, right]) | (";", [left, right]) if under_negation => {
            walk_negation(left, under_negation, runtime, component, goals);
            walk_negation(right, under_negation, runtime, component, goals);
        }
        ("->", [condition, then]) if under_negation => {
            walk_negation(condition, under_negation, runtime, component, goals);
            walk_negation(then, under_negation, runtime, component, goals);
        }
        _ if under_negation => {
            if let Some(key) = predicate_key(term) {
                if runtime.tabled.contains(&key) && !component.contains(&key) {
                    goals.push(term.clone());
                }
            }
        }
        _ => {}
    }
}

/// Completion gate for stratified negation: a negated lower-stratum table
/// found Evaluating/Failed (left behind by a prior interrupted run) errors —
/// never an unsound answer.
pub(crate) fn ensure_completable(runtime: &WamRuntime, goal: &Term) -> WamResult<()> {
    let Some(key) = TableKey::from_call(goal) else {
        return Ok(());
    };
    match runtime.table_manager.state(&key)? {
        Some(TableState::Evaluating) | Some(TableState::Failed) => {
            Err(table_error(&format!("negated table not complete: {key:?}")))
        }
        _ => Ok(()),
    }
}
