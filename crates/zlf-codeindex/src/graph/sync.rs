//! Repository revision synchronization over a stage-1 lifecycle.

use crate::graph::identity::file_id;
use crate::graph::lower::lower_file;
use crate::graph::model::{RepositoryRecord, LABEL_FILE};
use crate::graph::persist::{err, GraphError, GraphWriter};
use crate::lifecycle::{FileGeneration, IndexLifecycle};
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
/// changed files, batch-delete changed/stale file records, rebuild the
/// adjacency projection, and collect orphaned external nodes.
pub fn sync_repository(
    storage: &Storage,
    repo_id: &str,
    lifecycle: &IndexLifecycle,
) -> Result<SyncStats, GraphError> {
    let writer = GraphWriter::new(storage);
    let mut stats = SyncStats::default();
    let mut live = HashSet::new();
    let mut to_delete = HashSet::new();
    let mut to_ingest = Vec::new();

    classify_generations(
        &writer,
        repo_id,
        lifecycle,
        &mut live,
        &mut to_delete,
        &mut to_ingest,
        &mut stats,
    )?;
    stale_files(storage, &writer, repo_id, &live, &mut to_delete, &mut stats)?;

    if !to_delete.is_empty() {
        let ids: Vec<String> = to_delete.into_iter().collect();
        writer.delete_files(&ids)?;
    }
    for generation in to_ingest {
        ingest_one(&writer, repo_id, &generation, lifecycle)?;
    }
    writer.rebuild_adjacency()?;
    writer.gc_external()?;
    Ok(stats)
}

fn classify_generations(
    writer: &GraphWriter<'_>,
    repo_id: &str,
    lifecycle: &IndexLifecycle,
    live: &mut HashSet<String>,
    to_delete: &mut HashSet<String>,
    to_ingest: &mut Vec<FileGeneration>,
    stats: &mut SyncStats,
) -> Result<(), GraphError> {
    for generation in lifecycle.file_generations() {
        live.insert(generation.rel_path.clone());
        let fid = file_id(repo_id, &generation.rel_path);
        match writer.file_fingerprint(&fid)? {
            Some(fp) if fp == generation.fingerprint => stats.unchanged += 1,
            Some(_) => {
                to_delete.insert(fid);
                to_ingest.push(generation.clone());
                stats.updated += 1;
            }
            None => {
                to_ingest.push(generation.clone());
                stats.added += 1;
            }
        }
    }
    Ok(())
}

fn stale_files(
    storage: &Storage,
    writer: &GraphWriter<'_>,
    repo_id: &str,
    live: &HashSet<String>,
    to_delete: &mut HashSet<String>,
    stats: &mut SyncStats,
) -> Result<(), GraphError> {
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
            to_delete.insert(node.id);
            stats.removed += 1;
        }
    }
    let _ = writer;
    Ok(())
}

fn ingest_one(
    writer: &GraphWriter<'_>,
    repo_id: &str,
    generation: &FileGeneration,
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
