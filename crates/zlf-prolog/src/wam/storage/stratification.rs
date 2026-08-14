use serde::{Deserialize, Serialize};

use crate::parser::{PrologRule, Term};
use crate::wam::error::{WamError, WamResult};
use crate::wam::predicate::PredicateKey;

/// Polarity of a body-goal dependency edge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Polarity {
    Positive,
    Negative,
}

impl Polarity {
    fn flip(self) -> Self {
        match self {
            Polarity::Positive => Polarity::Negative,
            Polarity::Negative => Polarity::Positive,
        }
    }
}

/// A signed body-goal dependency: rule head -> referenced predicate.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SignedDependency {
    pub predicate: PredicateKey,
    pub polarity: Polarity,
}

/// Extract signed dependencies from a compiled rule body. The walker carries
/// the current `\+` parity and descends through meta-call wrappers
/// (`call/N`, `once/1`, `,/2`, `;/2`, `->/2`) at every depth. Non-ground
/// meta-calls are rejected: dynamic dispatch cannot be stratified statically.
pub fn extract_signed_dependencies(rule: &PrologRule) -> WamResult<Vec<SignedDependency>> {
    let mut dependencies = Vec::new();
    for goal in &rule.body {
        walk(goal, Polarity::Positive, &mut dependencies)?;
    }
    Ok(dependencies)
}

#[allow(clippy::too_many_lines)]
fn walk(term: &Term, parity: Polarity, deps: &mut Vec<SignedDependency>) -> WamResult<()> {
    match term {
        Term::Compound { name, args } => match (name.as_str(), args.as_slice()) {
            ("\\+", [argument]) => walk(argument, parity.flip(), deps),
            ("call", [argument]) | ("once", [argument]) => {
                if matches!(argument, Term::Variable(_)) {
                    return Err(WamError::NonGroundMetaCall);
                }
                walk(argument, parity, deps)
            }
            ("call", [callee, rest @ ..]) => {
                let Term::Atom(name) = callee else {
                    return Err(WamError::NonGroundMetaCall);
                };
                let goal = Term::Compound {
                    name: name.clone(),
                    args: rest.to_vec(),
                };
                walk(&goal, parity, deps)
            }
            (",", [left, right]) | (";", [left, right]) => {
                walk(left, parity, deps)?;
                walk(right, parity, deps)
            }
            ("->", [condition, then]) => {
                walk(condition, parity, deps)?;
                walk(then, parity, deps)
            }
            _ => {
                deps.push(SignedDependency {
                    predicate: PredicateKey {
                        name: name.clone(),
                        arity: args.len(),
                    },
                    polarity: parity,
                });
                Ok(())
            }
        },
        Term::Atom(name) => {
            deps.push(SignedDependency {
                predicate: PredicateKey {
                    name: name.clone(),
                    arity: 0,
                },
                polarity: parity,
            });
            Ok(())
        }
        Term::Variable(_) => Err(WamError::NonGroundMetaCall),
        _ => Ok(()),
    }
}
