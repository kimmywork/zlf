//! Persist canonical graph records into the graph storage.

mod props;

use crate::graph::identity;
use crate::graph::model::{
    Certainty, CodeNodeRecord, EvidenceRecord, FileGraph, GraphRevision, RepositoryRecord,
    LABEL_EXTERNAL, LABEL_REPOSITORY,
};
use props::{
    adjacency_rows, certainty_of, create_edge_if_absent, file_node, history_of, history_value,
    module_node, owned_by_any, properties_equal, string_prop, string_props, symbol_node,
};
use std::collections::HashSet;
use zlf_core::{Edge, Node, Value, ZlfError};
use zlf_storage::Storage;

/// The adjacency projection edge type (deduplicated traversal view).
pub const ADJ_EDGE_TYPE: &str = "code_adj";
/// The ownership marker property on file-owned records.
pub const OWNED_BY: &str = "owned_by_file";

#[derive(Debug, thiserror::Error)]
pub enum GraphError {
    #[error("storage: {0}")]
    Storage(String),
}

pub(crate) fn err(e: ZlfError) -> GraphError {
    GraphError::Storage(e.to_string())
}

pub(crate) type GResult<T> = Result<T, GraphError>;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct GraphStats {
    pub nodes_written: usize,
    pub edges_written: usize,
    pub nodes_skipped: usize,
    pub edges_skipped: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeleteStats {
    pub edges: usize,
    pub nodes: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpgradeOutcome {
    Upgraded,
    NoChange,
    NotFound,
}

/// Writes canonical graph records into `Storage` with upsert semantics.
pub struct GraphWriter<'a> {
    storage: &'a Storage,
}

impl<'a> GraphWriter<'a> {
    pub fn new(storage: &'a Storage) -> Self {
        GraphWriter { storage }
    }

    pub(crate) fn storage(&self) -> &Storage {
        self.storage
    }

    /// Write a whole revision (repository + files). Idempotent.
    pub fn write_revision(&self, revision: &GraphRevision) -> GResult<GraphStats> {
        let mut stats = self.upsert_repository(&revision.repository)?;
        for file in &revision.files {
            stats = stats.merge(self.upsert_file(file)?);
        }
        Ok(stats)
    }

    pub fn upsert_repository(&self, repo: &RepositoryRecord) -> GResult<GraphStats> {
        let node = CodeNodeRecord::new(repo.id.clone(), vec![LABEL_REPOSITORY.to_string()])
            .with("name", &repo.name);
        self.upsert_node(&node)
    }

    /// Write one file's records (nodes then edges). Idempotent.
    pub fn upsert_file(&self, file: &FileGraph) -> GResult<GraphStats> {
        let mut stats = GraphStats::default();
        stats = stats.merge(self.upsert_node(&file_node(&file.file))?);
        stats = stats.merge(self.upsert_node(&module_node(file))?);
        for sym in &file.symbols {
            stats = stats.merge(self.upsert_node(&symbol_node(sym))?);
        }
        for ext in &file.external_nodes {
            stats = stats.merge(self.upsert_node(ext)?);
        }
        for edge in &file.edges {
            stats = stats.merge(create_edge_if_absent(self.storage, edge)?);
        }
        Ok(stats)
    }

    /// Delete every record owned by a file (edges first, then cascade).
    pub fn delete_file(&self, file_id: &str) -> GResult<DeleteStats> {
        self.delete_files(std::slice::from_ref(&file_id.to_string()))
    }

    /// Delete every record owned by any of the given files in two passes:
    /// compute owned nodes and their incident edges from single scans, delete
    /// edges, then delete the now-isolated nodes without per-node rescans.
    pub fn delete_files(&self, file_ids: &[String]) -> GResult<DeleteStats> {
        let owned: HashSet<&str> = file_ids.iter().map(String::as_str).collect();
        let nodes = self.storage.get_all_nodes().map_err(err)?;
        let owned_node_ids: HashSet<&str> = nodes
            .iter()
            .filter(|n| owned_by_any(&n.properties, &owned))
            .map(|n| n.id.as_str())
            .collect();
        let edges = self.storage.get_all_edges().map_err(err)?;
        let edge_ids: Vec<&str> = edges
            .iter()
            .filter(|e| {
                owned_by_any(&e.properties, &owned)
                    || owned_node_ids.contains(e.source.as_str())
                    || owned_node_ids.contains(e.target.as_str())
            })
            .map(|e| e.id.as_str())
            .collect();
        let edge_count = edge_ids.len();
        for edge_id in edge_ids {
            self.storage.delete_edge(edge_id).map_err(err)?;
        }
        for node in &nodes {
            if owned_node_ids.contains(node.id.as_str()) {
                self.storage.delete_isolated_node(&node.id).map_err(err)?;
            }
        }
        Ok(DeleteStats {
            edges: edge_count,
            nodes: owned_node_ids.len(),
        })
    }

    /// The stored fingerprint of a file node, if present.
    pub fn file_fingerprint(&self, file_id: &str) -> GResult<Option<String>> {
        match self.storage.get_node(file_id).map_err(err)? {
            Some(node) => Ok(node
                .get_property("fingerprint")
                .and_then(|v| v.as_string())
                .map(str::to_string)),
            None => Ok(None),
        }
    }

    /// Upgrade a relation's certainty, preserving prior provenance history.
    pub fn upgrade_relation(
        &self,
        edge_id: &str,
        new_certainty: Certainty,
        provider: &str,
        version: &str,
    ) -> GResult<UpgradeOutcome> {
        let Some(edge) = self.storage.get_edge(edge_id).map_err(err)? else {
            return Ok(UpgradeOutcome::NotFound);
        };
        let current = certainty_of(&edge.properties);
        if new_certainty <= current {
            return Ok(UpgradeOutcome::NoChange);
        }
        let mut history = history_of(&edge.properties);
        history.push(EvidenceRecord {
            certainty: current,
            provider: string_prop(&edge.properties, "provider"),
            provider_version: string_prop(&edge.properties, "provider_version"),
        });
        let mut props = edge.properties.clone();
        props.insert(
            "certainty".into(),
            Value::String(new_certainty.as_str().into()),
        );
        props.insert("provider".into(), Value::String(provider.into()));
        props.insert("provider_version".into(), Value::String(version.into()));
        props.insert("history".into(), history_value(&history));
        persist_recreated(self.storage, edge, props)?;
        Ok(UpgradeOutcome::Upgraded)
    }

    /// Rebuild the deduplicated adjacency projection from occurrence edges.
    pub fn rebuild_adjacency(&self) -> GResult<usize> {
        let old = self.storage.get_edges_by_type(ADJ_EDGE_TYPE).map_err(err)?;
        for edge in old {
            self.storage.delete_edge(&edge.id).map_err(err)?;
        }
        let mut written = 0;
        for (source, kind, target, count) in adjacency_rows(self.storage)? {
            let id = identity::adjacency_id(&source, &kind, &target);
            if self.storage.get_edge(&id).map_err(err)?.is_some() {
                continue;
            }
            let props = vec![
                ("kind".into(), Value::String(kind.clone())),
                ("occurrence_count".into(), Value::Number(count as f64)),
            ]
            .into_iter()
            .collect();
            self.storage
                .create_edge(Edge::with_id(
                    id,
                    ADJ_EDGE_TYPE.to_string(),
                    source,
                    target,
                    props,
                ))
                .map_err(err)?;
            written += 1;
        }
        Ok(written)
    }

    /// Remove external nodes with no incident edges.
    pub fn gc_external(&self) -> GResult<usize> {
        let edges = self.storage.get_all_edges().map_err(err)?;
        let referenced: HashSet<&str> = edges
            .iter()
            .flat_map(|e| [e.source.as_str(), e.target.as_str()])
            .collect();
        let mut removed = 0;
        for node in self
            .storage
            .get_nodes_by_label(LABEL_EXTERNAL)
            .map_err(err)?
        {
            if !referenced.contains(node.id.as_str()) {
                self.storage.delete_node(&node.id).map_err(err)?;
                removed += 1;
            }
        }
        Ok(removed)
    }

    pub(crate) fn upsert_node(&self, record: &CodeNodeRecord) -> GResult<GraphStats> {
        let props = string_props(&record.properties);
        match self.storage.get_node(&record.id).map_err(err)? {
            Some(existing) if properties_equal(&existing.properties, &props) => Ok(GraphStats {
                nodes_skipped: 1,
                ..Default::default()
            }),
            Some(_) => {
                self.storage.update_node(&record.id, props).map_err(err)?;
                Ok(GraphStats {
                    nodes_written: 1,
                    ..Default::default()
                })
            }
            None => {
                self.storage
                    .create_node(Node::with_id(
                        record.id.clone(),
                        record.labels.clone(),
                        props,
                    ))
                    .map_err(err)?;
                Ok(GraphStats {
                    nodes_written: 1,
                    ..Default::default()
                })
            }
        }
    }
}

impl GraphStats {
    fn merge(self, other: GraphStats) -> GraphStats {
        GraphStats {
            nodes_written: self.nodes_written + other.nodes_written,
            edges_written: self.edges_written + other.edges_written,
            nodes_skipped: self.nodes_skipped + other.nodes_skipped,
            edges_skipped: self.edges_skipped + other.edges_skipped,
        }
    }
}

/// Delete an edge and recreate it with upgraded properties (same identity).
fn persist_recreated(
    storage: &Storage,
    edge: Edge,
    props: std::collections::HashMap<String, Value>,
) -> GResult<()> {
    storage.delete_edge(&edge.id).map_err(err)?;
    storage
        .create_edge(Edge::with_id(
            edge.id,
            edge.edge_type,
            edge.source,
            edge.target,
            props,
        ))
        .map_err(err)?;
    Ok(())
}
