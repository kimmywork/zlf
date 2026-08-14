use crate::parser::Term;

use super::error::WamResult;
use super::fact_provider::FactProvider;
use super::fact_store::{is_reserved, StorageFactStore};
use super::predicate::PredicateKey;
use zlf_storage::Storage;

/// Read-side provider for durable logical facts (arity >= 3).
/// Reserved predicate keys and arities below three never answer here.
pub struct FactStoreProvider<'a> {
    store: StorageFactStore<'a>,
}

impl<'a> FactStoreProvider<'a> {
    pub fn new(storage: &'a Storage) -> Self {
        Self {
            store: StorageFactStore::new(storage),
        }
    }
}

impl FactProvider for FactStoreProvider<'_> {
    fn facts_for(&self, key: &PredicateKey) -> WamResult<Vec<Term>> {
        if key.arity < 3 || is_reserved(key) {
            return Ok(Vec::new());
        }
        self.store.facts_for(key)
    }
}
