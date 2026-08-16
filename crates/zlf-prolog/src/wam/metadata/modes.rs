use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::parser::Term;
use crate::wam::predicate::PredicateKey;
use crate::wam::rule_store::CompiledRuleArtifact;
use crate::wam::tabling::is_ground;

/// Argument mode of a predicate argument.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ArgumentMode {
    In,
    Out,
    Unknown,
}

/// Whether a mode came from a declaration or conservative inference.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ModeOrigin {
    Declared,
    Inferred,
}

/// The resolved mode of one predicate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PredicateMode {
    pub predicate: PredicateKey,
    pub arguments: Vec<ArgumentMode>,
    pub origin: ModeOrigin,
}

/// Parse a `mode(p(in, out, unknown))` spec: returns the predicate key and
/// its argument modes, or `None` for a malformed spec.
pub fn parse_mode_spec(term: &Term) -> Option<(PredicateKey, Vec<ArgumentMode>)> {
    let Term::Compound { name, args } = term else {
        return None;
    };
    let arguments = args
        .iter()
        .map(|argument| match argument {
            Term::Atom(value) if value == "in" => Some(ArgumentMode::In),
            Term::Atom(value) if value == "out" => Some(ArgumentMode::Out),
            Term::Atom(value) if value == "unknown" => Some(ArgumentMode::Unknown),
            _ => None,
        })
        .collect::<Option<Vec<_>>>()?;
    Some((
        PredicateKey {
            name: name.clone(),
            arity: args.len(),
        },
        arguments,
    ))
}

/// Conservative mode inference over stored rules: an argument is `In` iff it
/// is ground in every clause head; otherwise `Unknown`. Inference never
/// emits `Out` — that requires an explicit declaration.
pub fn infer_modes(rules: &[CompiledRuleArtifact]) -> BTreeMap<PredicateKey, Vec<ArgumentMode>> {
    let mut heads: BTreeMap<PredicateKey, Vec<&Term>> = BTreeMap::new();
    for artifact in rules {
        heads
            .entry(artifact.key.clone())
            .or_default()
            .push(&artifact.source.head);
    }
    let mut result = BTreeMap::new();
    for (key, clauses) in heads {
        let arity = clauses
            .iter()
            .map(|head| head_args_len(head))
            .max()
            .unwrap_or(0);
        let mut modes = Vec::with_capacity(arity);
        for index in 0..arity {
            let ground_in_every_clause = clauses
                .iter()
                .all(|head| head_arg(head, index).is_some_and(is_ground));
            modes.push(if ground_in_every_clause {
                ArgumentMode::In
            } else {
                ArgumentMode::Unknown
            });
        }
        result.insert(key, modes);
    }
    result
}

fn head_args_len(term: &Term) -> usize {
    match term {
        Term::Compound { args, .. } => args.len(),
        _ => 0,
    }
}

fn head_arg(term: &Term, index: usize) -> Option<&Term> {
    match term {
        Term::Compound { args, .. } => args.get(index),
        _ => None,
    }
}
