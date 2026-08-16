use std::collections::{HashMap, HashSet};
use std::sync::atomic::Ordering;

use crate::parser::Term;
use crate::wam::error::WamResult;
use crate::wam::fact_key::FactKey;
use crate::wam::predicate::PredicateKey;
use crate::wam::runtime::WamRuntime;

use super::manager::lock_error;
use super::terms::substitute;
use super::{TableKey, TableManager, TableState};

impl TableManager {
    /// Insert-only invalidation: directly-affected hot tables keep their base
    /// answers for incremental resume; the backend is still invalidated so
    /// backend-only tables recompute safely on their next lookup.
    pub fn invalidate_facts_inserted(
        &self,
        facts: &[FactKey],
        predicates: &[PredicateKey],
    ) -> WamResult<Vec<TableKey>> {
        let fact_set = facts.iter().cloned().collect::<HashSet<_>>();
        let predicate_set = predicates.iter().cloned().collect::<HashSet<_>>();
        let mut impacted = self
            .hot
            .write()
            .map_err(lock_error)?
            .invalidate_facts_inserted(&fact_set, &predicate_set)
            .into_iter()
            .collect::<HashSet<_>>();
        if let Some(backend) = &self.backend {
            impacted.extend(backend.invalidate_facts(facts)?);
            impacted.extend(backend.invalidate_predicates(predicates)?);
        }
        self.metrics
            .stale_invalidations
            .fetch_add(impacted.len() as u64, Ordering::Relaxed);
        Ok(impacted.into_iter().collect())
    }

    pub fn invalidate_facts_deleted(&self, facts: &[FactKey]) -> WamResult<Vec<TableKey>> {
        self.invalidate_facts(facts)
    }

    /// Take the reusable base answers of a stale, insert-invalidated table,
    /// clearing its incremental flag. Returns `None` otherwise.
    pub fn take_incremental_base(&self, key: &TableKey) -> WamResult<Option<Vec<Vec<Term>>>> {
        let mut hot = self.hot.write().map_err(lock_error)?;
        let Some(entry) = hot.get_mut(key) else {
            return Ok(None);
        };
        if entry.state != TableState::Stale || !entry.incremental {
            return Ok(None);
        }
        entry.incremental = false;
        Ok(Some(
            entry
                .answers
                .iter()
                .map(|answer| answer.values.clone())
                .collect(),
        ))
    }

    pub fn record_delta_resume(&self) {
        self.metrics.delta_resumes.fetch_add(1, Ordering::Relaxed);
    }

    pub fn record_full_recompute(&self) {
        self.metrics.full_recomputes.fetch_add(1, Ordering::Relaxed);
    }
}

/// Resolve the base facts for an incrementally-resumable table, recording the
/// delta-resume / full-recompute metric. Returns `(base_facts, was_stale)`.
pub(crate) fn incremental_base_facts(
    runtime: &WamRuntime,
    key: &TableKey,
    query: &Term,
    variables: &[String],
) -> WamResult<(Vec<Term>, bool)> {
    let was_stale = runtime
        .table_manager
        .state(key)?
        .is_some_and(|state| state == TableState::Stale);
    let base_answers = runtime.table_manager.take_incremental_base(key)?;
    let base_facts = base_answers.map_or_else(
        || {
            if was_stale {
                runtime.table_manager.record_full_recompute();
            }
            Vec::new()
        },
        |answers| {
            runtime.table_manager.record_delta_resume();
            answers
                .into_iter()
                .map(|values| {
                    let bindings: HashMap<String, Term> =
                        variables.iter().cloned().zip(values).collect();
                    substitute(query, &bindings)
                })
                .collect()
        },
    );
    Ok((base_facts, was_stale))
}
