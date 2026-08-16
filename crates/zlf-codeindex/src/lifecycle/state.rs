//! Lifecycle state types and crash-safe per-file state persistence.

use crate::discovery::DiscoveryWarning;
use crate::enricher::EnrichmentRecord;
use crate::language::Language;
use crate::symbol::CodeSymbol;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};
use thiserror::Error;

/// The durable record of one file generation (persisted per file).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileGeneration {
    pub rel_path: String,
    pub language: Option<Language>,
    pub blob_id: String,
    pub fingerprint: String,
    pub revision: u64,
    pub complete: bool,
    pub symbols: Vec<CodeSymbol>,
    pub enrichment: Vec<EnrichmentRecord>,
}

/// Result of importing one file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportOutcome {
    Unchanged,
    Published,
    Incomplete,
}

/// Result of deleting one file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeleteOutcome {
    Removed,
    NotPresent,
}

/// Aggregate result of a full inventory import.
#[derive(Debug, Clone, Default)]
pub struct ImportSummary {
    pub published: usize,
    pub unchanged: usize,
    pub incomplete: usize,
    pub deleted: usize,
    pub warnings: Vec<DiscoveryWarning>,
}

/// Result of a garbage-collection pass.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GcStats {
    pub removed_blobs: usize,
    pub kept_blobs: usize,
}

/// Lifecycle errors are I/O or unsafe-path errors, never parse failures.
#[derive(Debug, Error)]
pub enum IndexError {
    #[error("io: {0}")]
    Io(#[from] io::Error),
    #[error("unsafe relative path: {0}")]
    UnsafePath(PathBuf),
}

/// On-disk path for a generation's state file (`.json` suffix is appended).
pub(super) fn state_path(root: &Path, key: &str) -> PathBuf {
    root.join("state").join(format!("{key}.json"))
}

/// Canonicalize a relative path into a stable, platform-normalized key.
pub(super) fn rel_key(rel: &Path) -> Result<String, IndexError> {
    if rel.is_absolute() {
        return Err(IndexError::UnsafePath(rel.to_path_buf()));
    }
    for component in rel.components() {
        if matches!(
            component,
            Component::ParentDir | Component::RootDir | Component::Prefix(_)
        ) {
            return Err(IndexError::UnsafePath(rel.to_path_buf()));
        }
    }
    Ok(rel.to_string_lossy().replace('\\', "/"))
}

/// Load all persisted generations, skipping crash-leftover temp files.
pub(super) fn load_states(
    state_root: &Path,
) -> Result<HashMap<String, FileGeneration>, IndexError> {
    let mut states = HashMap::new();
    let mut stack = vec![state_root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(&dir)? {
            let entry = entry?;
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
                continue;
            }
            if path.extension().and_then(|e| e.to_str()) == Some("tmp") {
                continue;
            }
            let Ok(rel) = path.strip_prefix(state_root) else {
                continue;
            };
            let rel_str = rel.to_string_lossy();
            let key = rel_str
                .strip_suffix(".json")
                .unwrap_or(&rel_str)
                .replace('\\', "/");
            let Ok(data) = fs::read(&path) else { continue };
            if let Ok(generation) = serde_json::from_slice::<FileGeneration>(&data) {
                states.insert(key, generation);
            }
        }
    }
    Ok(states)
}

/// Crash-safe publication: write a temp file, then atomically rename.
pub(super) fn write_state(
    root: &Path,
    key: &str,
    generation: &FileGeneration,
) -> Result<(), IndexError> {
    let path = state_path(root, key);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let data = serde_json::to_vec_pretty(generation).map_err(io::Error::other)?;
    let mut tmp = path.clone().into_os_string();
    tmp.push(".tmp");
    fs::write(&tmp, data)?;
    fs::rename(&tmp, &path)?;
    Ok(())
}
