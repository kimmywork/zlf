use serde::{Deserialize, Serialize};

use zlf_core::{Result, ZlfError};

use crate::ZlfDatabase;

/// Optional runtime capabilities from the roadmap-stage9 track. All are
/// disabled by default; the enabled set is persisted per database under
/// `meta:capability:{name}` and surfaced through `capability/1`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Capability {
    ConstraintB,
    ConstraintFd,
    OrderSortedTypes,
    Probability,
    Mil,
}

const CAPABILITY_PREFIX: &str = "meta:capability:";

impl Capability {
    pub const ALL: [Capability; 5] = [
        Capability::ConstraintB,
        Capability::ConstraintFd,
        Capability::OrderSortedTypes,
        Capability::Probability,
        Capability::Mil,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Capability::ConstraintB => "clpb",
            Capability::ConstraintFd => "clpfd",
            Capability::OrderSortedTypes => "order_sorted_types",
            Capability::Probability => "probability",
            Capability::Mil => "mil",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|capability| capability.name() == name)
    }
}

impl ZlfDatabase {
    pub fn enable_capability(&self, capability: Capability) -> Result<()> {
        self.storage
            .put_raw(&capability_key(capability), capability.name().as_bytes())
            .map_err(|error| ZlfError::Internal(error.to_string()))
    }

    pub fn disable_capability(&self, capability: Capability) -> Result<()> {
        self.storage
            .delete_raw(&capability_key(capability))
            .map_err(|error| ZlfError::Internal(error.to_string()))
    }

    pub fn capabilities(&self) -> Result<Vec<Capability>> {
        Ok(self
            .storage
            .scan_prefix(CAPABILITY_PREFIX)
            .map_err(|error| ZlfError::Internal(error.to_string()))?
            .into_iter()
            .filter_map(|(key, _)| key.strip_prefix(CAPABILITY_PREFIX).map(str::to_string))
            .filter_map(|name| Capability::from_name(&name))
            .collect())
    }

    pub(crate) fn capability_names(&self) -> Result<Vec<String>> {
        Ok(self
            .capabilities()?
            .into_iter()
            .map(|capability| capability.name().to_string())
            .collect())
    }
}

fn capability_key(capability: Capability) -> String {
    format!("{CAPABILITY_PREFIX}{}", capability.name())
}
