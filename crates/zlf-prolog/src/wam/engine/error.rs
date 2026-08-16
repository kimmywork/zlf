use thiserror::Error;

use super::strata::NegativeCycle;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum WamError {
    #[error("heap address out of bounds: {0}")]
    AddressOutOfBounds(usize),
    #[error("expected functor at heap address {0}")]
    ExpectedFunctor(usize),
    #[error("invalid instruction state: {0}")]
    InvalidInstructionState(&'static str),
    #[error("unsupported term for WAM codegen: {0}")]
    UnsupportedTerm(&'static str),
    #[error("fact provider error: {0}")]
    Provider(String),
    #[error("logical facts must be ground: variables are not durable fact values")]
    NonGroundFact,
    #[error("reserved predicate cannot be a logical fact: {name}/{arity}")]
    ReservedPredicate { name: String, arity: usize },
    #[error("non-stratified program: negative cycle involving {}", cycle_names(.cycles))]
    NonStratified { cycles: Vec<NegativeCycle> },
    #[error("non-ground meta-call in stored rule cannot be stratified")]
    NonGroundMetaCall,
    #[error("provider returned {count} answers for {name}/{arity}, exceeding the limit {limit}")]
    ExternalAnswerLimit {
        name: String,
        arity: usize,
        limit: usize,
        count: usize,
    },
    #[error("proof capture exceeded the node limit {limit}")]
    ProofLimit { limit: usize },
}

fn cycle_names(cycles: &[NegativeCycle]) -> String {
    cycles
        .iter()
        .map(|cycle| {
            cycle
                .predicates
                .iter()
                .map(|key| format!("{}/{}", key.name, key.arity))
                .collect::<Vec<_>>()
                .join(" -> ")
        })
        .collect::<Vec<_>>()
        .join("; ")
}

pub type WamResult<T> = std::result::Result<T, WamError>;
