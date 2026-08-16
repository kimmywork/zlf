use crate::parser::Term;

use super::error::WamResult;
use super::predicate::{predicate_key, PredicateKey};

pub trait FactProvider {
    fn facts_for(&self, key: &PredicateKey) -> WamResult<Vec<Term>>;

    fn facts_for_goal(&self, goal: &Term) -> WamResult<Vec<Term>> {
        predicate_key(goal).map_or_else(|| Ok(Vec::new()), |key| self.facts_for(&key))
    }

    /// Materialize at most `limit` answers for a goal and report whether more
    /// were available. The default is a compatibility adapter over
    /// `facts_for_goal` (it truncates after the fact); providers whose scans
    /// can stop early override it for real early termination.
    fn facts_for_goal_bounded(&self, goal: &Term, limit: usize) -> WamResult<(Vec<Term>, bool)> {
        let facts = self.facts_for_goal(goal)?;
        let exceeded = facts.len() > limit;
        Ok((facts.into_iter().take(limit).collect(), exceeded))
    }
}

#[derive(Debug, Clone, Default)]
pub struct StaticFactProvider {
    facts: Vec<Term>,
}

impl StaticFactProvider {
    pub fn new(facts: Vec<Term>) -> Self {
        Self { facts }
    }
}

impl FactProvider for StaticFactProvider {
    fn facts_for(&self, key: &PredicateKey) -> WamResult<Vec<Term>> {
        Ok(self
            .facts
            .iter()
            .filter(|fact| super::predicate_key(fact).as_ref() == Some(key))
            .cloned()
            .collect())
    }
}
