//! Contract/external resolution: cross-repository and cross-language links.

use crate::graph::identity;
use crate::graph::model::{CodeNodeRecord, EdgeKind, LABEL_CONTRACT, LABEL_SYMBOL};
use crate::graph::persist::{err, GResult, GraphWriter};
use serde::{Deserialize, Serialize};
use zlf_core::{Edge, Value};
use zlf_storage::Storage;

const LINK_PROVIDER: &str = "mapping-manifest";

/// A versioned manual mapping manifest (JSON).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContractManifest {
    pub version: String,
    pub mappings: Vec<ContractMapping>,
}

/// One contract with its client and implementation symbol references.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContractMapping {
    pub contract: String,
    pub kind: String,
    /// Qualified symbol names (e.g. `src/server.rs::handle`).
    pub clients: Vec<String>,
    pub implementations: Vec<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ContractStats {
    pub contracts: usize,
    pub links: usize,
    pub skipped: usize,
}

/// Resolve manifest contracts into contract nodes and specified links.
pub fn resolve_contracts(
    writer: &GraphWriter<'_>,
    manifest: &ContractManifest,
) -> GResult<ContractStats> {
    let mut stats = ContractStats::default();
    for mapping in &manifest.mappings {
        let cid = identity::contract_id(&mapping.contract);
        let node = contract_node(mapping, manifest);
        writer.upsert_node(&node)?;
        stats.contracts += 1;
        for client in &mapping.clients {
            stats.links += link(writer, &cid, client, true, &manifest.version)?;
        }
        for implementation in &mapping.implementations {
            stats.links += link(writer, &cid, implementation, false, &manifest.version)?;
        }
    }
    Ok(stats)
}

fn contract_node(mapping: &ContractMapping, manifest: &ContractManifest) -> CodeNodeRecord {
    CodeNodeRecord::new(
        identity::contract_id(&mapping.contract),
        vec![LABEL_CONTRACT.to_string()],
    )
    .with("name", &mapping.contract)
    .with("kind", &mapping.kind)
    .with("manifest_version", &manifest.version)
}

/// Link a client (symbol -> contract) or implementation (contract -> symbol).
fn link(
    writer: &GraphWriter<'_>,
    contract_id: &str,
    qualified: &str,
    is_client: bool,
    version: &str,
) -> GResult<usize> {
    let Some(symbol_id) = find_symbol_by_qualified(writer.storage(), qualified) else {
        return Ok(0);
    };
    let (source, target) = if is_client {
        (symbol_id.clone(), contract_id.to_string())
    } else {
        (contract_id.to_string(), symbol_id.clone())
    };
    let edge_id = identity::occurrence_id(&source, "links", &target, None);
    if writer.storage().get_edge(&edge_id).map_err(err)?.is_some() {
        return Ok(0);
    }
    let props = vec![
        ("certainty".into(), Value::String("specified".into())),
        ("provider".into(), Value::String(LINK_PROVIDER.into())),
        ("provider_version".into(), Value::String(version.into())),
        ("history".into(), Value::Array(Vec::new())),
    ]
    .into_iter()
    .collect();
    let edge = Edge::with_id(
        edge_id,
        EdgeKind::Links.edge_type().to_string(),
        source,
        target,
        props,
    );
    writer.storage().create_edge(edge).map_err(err)?;
    Ok(1)
}

/// Find a symbol node by its `qualified_name` property (bounded scan).
fn find_symbol_by_qualified(storage: &Storage, qualified: &str) -> Option<String> {
    let nodes = storage.get_nodes_by_label(LABEL_SYMBOL).ok()?;
    nodes.into_iter().find_map(|node| {
        let matches = node
            .get_property("qualified_name")
            .and_then(|v| v.as_string())
            .map(|name| name == qualified)
            .unwrap_or(false);
        if matches {
            Some(node.id)
        } else {
            None
        }
    })
}
