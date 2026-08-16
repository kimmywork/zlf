use crate::parser::Term;
use crate::wam::builtin_catalog::builtin_predicates;
use crate::wam::error::{WamError, WamResult};
use crate::wam::predicate::{predicate_key, PredicateKey};
use crate::wam::predicate_catalog::{
    graph_algorithm_predicates, graph_view_predicates, index_predicates,
};
use crate::wam::tabling::is_ground;
use zlf_storage::Storage;

/// Storage key prefix for all logical fact records.
pub(crate) const PREFIX: &str = "fact:v1:";
const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

/// Durable store for unreserved ground Prolog facts of arity >= 3.
///
/// Key layout: `fact:v1:{name_len}:{name}/{arity}:{identity:016x}`, where
/// `name_len` is the UTF-8 byte length of the predicate name (making the
/// predicate prefix unambiguous even for quoted functors containing `/` or
/// `:`) and `identity` is the FNV-1a fingerprint of the canonical term
/// encoding. Values are the bincode-encoded canonical term.
pub struct StorageFactStore<'a> {
    storage: &'a Storage,
}

impl<'a> StorageFactStore<'a> {
    pub fn new(storage: &'a Storage) -> Self {
        Self { storage }
    }

    /// Persist a ground unreserved P/3+ fact. Returns `true` when written and
    /// `false` when an identical fact already exists (idempotent). Terms are
    /// stored bit-exactly (only non-finite floats are rejected), so an exact
    /// literal query always matches what was written.
    pub fn put_fact(&self, fact: &Term) -> WamResult<bool> {
        let key = validate_fact(fact)?;
        let identity = logical_identity(fact);
        let storage_key = storage_key(&key, &identity);
        if let Some(existing) = self.storage.get_raw(&storage_key).map_err(provider_error)? {
            let stored: Term = bincode::deserialize(&existing).map_err(provider_error)?;
            if stored != *fact {
                return Err(WamError::Provider(format!(
                    "fact identity collision for {}/{}",
                    key.name, key.arity
                )));
            }
            return Ok(false);
        }
        let bytes = bincode::serialize(fact).map_err(provider_error)?;
        self.storage
            .put_raw(&storage_key, &bytes)
            .map_err(provider_error)?;
        Ok(true)
    }

    /// Read all stored facts for a predicate key, narrowed by key prefix.
    /// Records whose stored bytes fail the identity check are skipped.
    pub fn facts_for(&self, key: &PredicateKey) -> WamResult<Vec<Term>> {
        if key.arity < 3 {
            return Ok(Vec::new());
        }
        let mut facts = Vec::new();
        for (storage_key, value) in self
            .storage
            .scan_prefix(&predicate_prefix(key))
            .map_err(provider_error)?
        {
            let Ok(term) = bincode::deserialize::<Term>(&value) else {
                continue;
            };
            if !identity_matches(&storage_key, &term) {
                continue;
            }
            facts.push(term);
        }
        Ok(facts)
    }

    /// Delete facts matching `pattern` (structural match, `_` and
    /// consistent named variables as wildcards). `remove_all` deletes every
    /// match; otherwise only the first in canonical key order. Returns the
    /// deleted terms.
    pub fn delete_fact(&self, pattern: &Term, remove_all: bool) -> WamResult<Vec<Term>> {
        let key = predicate_key(pattern)
            .ok_or_else(|| WamError::Provider("expected fact term".to_string()))?;
        if key.arity < 3 {
            return Err(WamError::Provider(format!(
                "logical fact patterns require arity >= 3: {}/{}",
                key.name, key.arity
            )));
        }
        let mut deleted = Vec::new();
        for (storage_key, value) in self
            .storage
            .scan_prefix(&predicate_prefix(&key))
            .map_err(provider_error)?
        {
            let Ok(term) = bincode::deserialize::<Term>(&value) else {
                continue;
            };
            if !identity_matches(&storage_key, &term) || !match_pattern(pattern, &term) {
                continue;
            }
            self.storage
                .delete_raw(&storage_key)
                .map_err(provider_error)?;
            deleted.push(term);
            if !remove_all {
                break;
            }
        }
        Ok(deleted)
    }

    /// Distinct (name, arity) pairs currently stored under the fact prefix.
    pub fn predicate_keys(&self) -> WamResult<Vec<PredicateKey>> {
        let mut keys = Vec::new();
        for (storage_key, _) in self.storage.scan_prefix(PREFIX).map_err(provider_error)? {
            if let Some(key) = parse_predicate_key(&storage_key) {
                if !keys.contains(&key) {
                    keys.push(key);
                }
            }
        }
        keys.sort_by(|left, right| (&left.name, left.arity).cmp(&(&right.name, right.arity)));
        Ok(keys)
    }
}

/// Reserved predicate pairs: canonical graph names at any arity plus every
/// registered builtin / index / graph-algorithm / graph-view (name, arity).
/// On the write path this governs only the logical-fact branch (arity >= 3);
/// P/1 and P/2 shortcuts are routed before any reserved check.
pub fn is_reserved(key: &PredicateKey) -> bool {
    const CANONICAL_NAMES: &[&str] = &["node", "label", "property", "edge", "mode"];
    CANONICAL_NAMES.contains(&key.name.as_str())
        || builtin_predicates()
            .iter()
            .any(|(candidate, _)| candidate == key)
        || index_predicates().iter().any(|candidate| candidate == key)
        || graph_algorithm_predicates()
            .iter()
            .any(|candidate| candidate == key)
        || graph_view_predicates()
            .iter()
            .any(|candidate| candidate == key)
}

/// Canonical identity: FNV-1a over the bincode term encoding of the
/// bit-exact term (only non-finite floats are rejected). `term_to_fact_key`
/// and `put_fact` must both go through this so fact-level table invalidation
/// always matches write-time identity. No value normalization: WAM
/// unification is string-strict, so any rewrite (e.g. -0.0 -> 0.0) would make
/// an exact literal query miss what was written.
pub(crate) fn canonical_identity(term: &Term) -> WamResult<String> {
    validate_finite(term)?;
    Ok(logical_identity(term))
}

fn validate_fact(fact: &Term) -> WamResult<PredicateKey> {
    let key =
        predicate_key(fact).ok_or_else(|| WamError::Provider("expected fact term".to_string()))?;
    if key.arity < 3 {
        return Err(WamError::Provider(format!(
            "logical facts require arity >= 3: {}/{}",
            key.name, key.arity
        )));
    }
    if is_reserved(&key) {
        return Err(WamError::ReservedPredicate {
            name: key.name,
            arity: key.arity,
        });
    }
    if !is_ground(fact) {
        return Err(WamError::NonGroundFact);
    }
    validate_finite(fact)?;
    Ok(key)
}

fn logical_identity(term: &Term) -> String {
    let bytes = bincode::serialize(term).unwrap_or_default();
    let hash = bytes.iter().fold(FNV_OFFSET, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(FNV_PRIME)
    });
    format!("{hash:016x}")
}

fn validate_finite(term: &Term) -> WamResult<()> {
    match term {
        Term::Float(value) if !value.is_finite() => Err(WamError::Provider(
            "non-finite float in logical fact".to_string(),
        )),
        Term::Compound { args, .. } | Term::List(args) => args.iter().try_for_each(validate_finite),
        Term::Object(entries) => entries
            .iter()
            .try_for_each(|(_, value)| validate_finite(value)),
        _ => Ok(()),
    }
}

fn predicate_prefix(key: &PredicateKey) -> String {
    format!("{}{}:{}/{}:", PREFIX, key.name.len(), key.name, key.arity)
}

fn storage_key(key: &PredicateKey, identity: &str) -> String {
    format!("{}{}", predicate_prefix(key), identity)
}

fn identity_matches(storage_key: &str, term: &Term) -> bool {
    storage_key
        .rsplit_once(':')
        .is_some_and(|(_, identity)| identity == logical_identity(term))
}

fn parse_predicate_key(storage_key: &str) -> Option<PredicateKey> {
    let rest = storage_key.strip_prefix(PREFIX)?;
    let (len_text, rest) = rest.split_once(':')?;
    let name_len: usize = len_text.parse().ok()?;
    let name = rest.get(..name_len)?;
    let rest = rest.get(name_len..)?;
    let rest = rest.strip_prefix('/')?;
    let (arity_text, _) = rest.split_once(':')?;
    Some(PredicateKey {
        name: name.to_string(),
        arity: arity_text.parse().ok()?,
    })
}

/// Structural pattern matching for delete patterns lives in `fact_match`;
/// re-exported here so the store keeps a single matching import surface.
pub(crate) use super::fact_match::match_pattern;

fn provider_error(error: impl std::fmt::Display) -> WamError {
    WamError::Provider(error.to_string())
}
