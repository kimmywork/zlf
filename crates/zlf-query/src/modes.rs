use std::collections::{BTreeMap, BTreeSet};

use zlf_core::{Result, ZlfError};
use zlf_prolog::wam::{
    infer_modes, ArgumentMode, CompiledRuleArtifact, ModeOrigin, PredicateKey, PredicateMode,
};
use zlf_prolog::Term;
use zlf_storage::Storage;

use crate::ZlfDatabase;

const MODE_PREFIX: &str = "meta:mode:";

/// Read declared modes from storage (`meta:mode:{name}/{arity}`).
pub fn declared_modes(storage: &Storage) -> Result<BTreeMap<PredicateKey, Vec<ArgumentMode>>> {
    let mut modes = BTreeMap::new();
    for (key, value) in storage
        .scan_prefix(MODE_PREFIX)
        .map_err(|error| ZlfError::Internal(error.to_string()))?
    {
        let Some(name_arity) = key.strip_prefix(MODE_PREFIX) else {
            continue;
        };
        let Some((name, arity)) = name_arity.rsplit_once('/') else {
            continue;
        };
        let Ok(arity) = arity.parse::<usize>() else {
            continue;
        };
        let arguments: Vec<ArgumentMode> = bincode::deserialize(&value)
            .map_err(|error| ZlfError::Serialization(error.to_string()))?;
        modes.insert(
            PredicateKey {
                name: name.to_string(),
                arity,
            },
            arguments,
        );
    }
    Ok(modes)
}

/// Resolve the combined mode set: declared modes override inference per
/// predicate; predicates without a declaration use the inferred modes.
pub fn combined_modes(
    storage: &Storage,
    rules: &[CompiledRuleArtifact],
) -> Result<Vec<PredicateMode>> {
    let declared = declared_modes(storage)?;
    let inferred = infer_modes(rules);
    let keys: BTreeSet<PredicateKey> = declared.keys().chain(inferred.keys()).cloned().collect();
    Ok(keys
        .into_iter()
        .map(|predicate| {
            if let Some(arguments) = declared.get(&predicate) {
                PredicateMode {
                    predicate,
                    arguments: arguments.clone(),
                    origin: ModeOrigin::Declared,
                }
            } else {
                PredicateMode {
                    arguments: inferred[&predicate].clone(),
                    predicate,
                    origin: ModeOrigin::Inferred,
                }
            }
        })
        .collect())
}

pub(crate) fn mode_key(predicate: &PredicateKey) -> String {
    format!("{MODE_PREFIX}{}/{}", predicate.name, predicate.arity)
}

impl ZlfDatabase {
    /// Handle the `:- mode(p(in, out, unknown)).` directive.
    pub(super) fn apply_mode_directive(&self, spec: &Term) -> Result<()> {
        let (key, arguments) = zlf_prolog::wam::parse_mode_spec(spec)
            .ok_or_else(|| ZlfError::Internal("invalid mode declaration".to_string()))?;
        // A declaration whose arity contradicts a stored rule is a clear error.
        let rules = zlf_prolog::wam::StorageRuleStore::new(self.storage.as_ref())
            .all_rules()
            .map_err(|error| ZlfError::Internal(error.to_string()))?;
        if let Some(rule) = rules.iter().find(|rule| rule.key.name == key.name) {
            if rule.key.arity != key.arity {
                return Err(ZlfError::Internal(format!(
                    "mode declaration arity {} contradicts stored rule {}/{}",
                    key.arity, rule.key.name, rule.key.arity
                )));
            }
        }
        self.storage
            .put_raw(
                &mode_key(&key),
                &bincode::serialize(&arguments)
                    .map_err(|error| ZlfError::Serialization(error.to_string()))?,
            )
            .map_err(|error| ZlfError::Internal(error.to_string()))
    }
}
