use crate::parser::Term;
use crate::wam::error::{WamError, WamResult};
use crate::wam::fact_key::{term_to_delete_pattern, DeletePattern};
use crate::wam::fact_lowering::{lower_fact, FactMutation};
use crate::wam::fact_store::is_reserved;
use crate::wam::predicate::PredicateKey;
use crate::wam::tabling::is_ground;

/// Syntactic routing of a fact write: graph mutation or logical fact.
#[derive(Debug, Clone, PartialEq)]
pub enum RoutedFact {
    Graph(FactMutation),
    Logical(PredicateKey, Term),
}

/// Syntactic routing of a retract pattern: graph delete or logical delete.
#[derive(Debug, Clone, PartialEq)]
pub enum RetractRoute {
    Graph(DeletePattern),
    Logical(PredicateKey, Term),
}

/// Route a fact write per the storage-routing contract:
/// canonical graph forms and unary/binary shortcuts stay graph-native
/// (unchanged, including `edge/2`-style shortcut writes that use a canonical
/// name as an edge type); unreserved ground P/3+ terms are logical facts;
/// non-ground facts and reserved predicate pairs are rejected with dedicated
/// errors. The reserved check applies only to the logical branch, so P/1 and
/// P/2 shortcut behavior is byte-for-byte preserved.
pub fn route_fact_write(term: &Term) -> WamResult<RoutedFact> {
    let (name, args) = compound(term)?;
    match (name, args) {
        ("node", [_]) | ("node", [_, _]) | ("node", [_, _, _]) => graph(term),
        ("property", [_, _, _]) => graph(term),
        ("edge", [_, _, _]) | ("edge", [_, _, _, _]) => graph(term),
        (_, [_]) => graph(term),
        (_, [_, _]) => graph(term),
        (_, args) if args.len() >= 3 => logical(term),
        _ => Err(unsupported(name, args.len())),
    }
}

/// Route a retract pattern. Canonical delete patterns keep their existing
/// semantics; reserved pairs are rejected; unreserved P/3+ patterns are
/// logical deletes; everything else follows the graph shortcut patterns.
pub fn route_retract(term: &Term) -> WamResult<RetractRoute> {
    let (name, args) = compound(term)?;
    if matches!(name, "node" | "label" | "property" | "edge") {
        let pattern = term_to_delete_pattern(term).ok_or_else(|| unsupported(name, args.len()))?;
        return Ok(RetractRoute::Graph(pattern));
    }
    if args.len() >= 3 {
        let key = PredicateKey {
            name: name.to_string(),
            arity: args.len(),
        };
        if is_reserved(&key) {
            return Err(unsupported(name, args.len()));
        }
        return Ok(RetractRoute::Logical(key, term.clone()));
    }
    let pattern = term_to_delete_pattern(term).ok_or_else(|| unsupported(name, args.len()))?;
    Ok(RetractRoute::Graph(pattern))
}

fn graph(term: &Term) -> WamResult<RoutedFact> {
    Ok(RoutedFact::Graph(lower_fact(term)?))
}

fn logical(term: &Term) -> WamResult<RoutedFact> {
    let (name, args) = compound(term).expect("logical branch receives a compound");
    let key = PredicateKey {
        name: name.to_string(),
        arity: args.len(),
    };
    // Precedence: a reserved (name, arity) is reported before groundness,
    // so `bm25(a, B, c)` fails as ReservedPredicate even though it is also
    // non-ground. Deliberate: reserved pairs can never be stored either way.
    if is_reserved(&key) {
        return Err(WamError::ReservedPredicate {
            name: key.name,
            arity: key.arity,
        });
    }
    if !is_ground(term) {
        return Err(WamError::NonGroundFact);
    }
    Ok(RoutedFact::Logical(key, term.clone()))
}

fn compound(term: &Term) -> WamResult<(&str, &[Term])> {
    match term {
        Term::Compound { name, args } => Ok((name, args)),
        Term::Atom(name) => Ok((name, &[])),
        _ => Err(WamError::Provider("expected fact term".to_string())),
    }
}

fn unsupported(name: &str, arity: usize) -> WamError {
    WamError::Provider(format!("unsupported storage fact: {name}/{arity}"))
}
