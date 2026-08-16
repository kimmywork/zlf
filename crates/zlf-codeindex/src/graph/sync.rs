//! Repository revision synchronization over a stage-1 lifecycle.

use crate::graph::identity::file_id;
use crate::graph::lower::lower_file;
use crate::graph::model::{RepositoryRecord, LABEL_FILE};
use crate::graph::persist::{err, GraphError, GraphWriter};
use crate::lifecycle::IndexLifecycle;
use std::collections::HashSet;
use zlf_storage::Storage;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SyncStats {
    pub added: usize,
    pub updated: usize,
    pub unchanged: usize,
    pub removed: usize,
}

/// Converge the graph to the lifecycle's current revision: ingest new and
/// changed files, remove deleted files, rebuild the adjacency projection,
/// and collect orphaned external nodes.
pub fn sync_repository(
    storage: &Storage,
    repo_id: &str,
    lifecycle: &IndexLifecycle,
) -> Result<SyncStats, GraphError> {
    let writer = GraphWriter::new(storage);
    let mut stats = SyncStats::default();
    let mut live = HashSet::new();

    for generation in lifecycle.file_generations() {
        live.insert(generation.rel_path.clone());
        let fid = file_id(repo_id, &generation.rel_path);
        match writer.file_fingerprint(&fid)? {
            Some(fp) if fp == generation.fingerprint => stats.unchanged += 1,
            Some(_) => {
                writer.delete_file(&fid)?;
                ingest_one(&writer, repo_id, &generation, lifecycle)?;
                stats.updated += 1;
            }
            None => {
                ingest_one(&writer, repo_id, &generation, lifecycle)?;
                stats.added += 1;
            }
        }
    }

    stats.removed = remove_stale(storage, &writer, repo_id, &live)?;
    writer.rebuild_adjacency()?;
    writer.gc_external()?;
    Ok(stats)
}

fn ingest_one(
    writer: &GraphWriter<'_>,
    repo_id: &str,
    generation: &crate::lifecycle::FileGeneration,
    lifecycle: &IndexLifecycle,
) -> Result<(), GraphError> {
    let source = lifecycle
        .read_source(generation)
        .map_err(|e| GraphError::Storage(e.to_string()))?;
    writer.upsert_repository(&RepositoryRecord {
        id: repo_id.to_string(),
        name: repo_id.to_string(),
    })?;
    writer.upsert_file(&lower_file(repo_id, generation, &source))?;
    Ok(())
}

fn remove_stale(
    storage: &Storage,
    writer: &GraphWriter<'_>,
    repo_id: &str,
    live: &HashSet<String>,
) -> Result<usize, GraphError> {
    let mut removed = 0;
    for node in storage.get_nodes_by_label(LABEL_FILE).map_err(err)? {
        let in_repo = node
            .get_property("repo_id")
            .and_then(|v| v.as_string())
            .map(|s| s == repo_id)
            .unwrap_or(false);
        if !in_repo {
            continue;
        }
        let rel = node
            .get_property("rel_path")
            .and_then(|v| v.as_string())
            .unwrap_or("");
        if !live.contains(rel) {
            writer.delete_file(&node.id)?;
            removed += 1;
        }
    }
    Ok(removed)
}
