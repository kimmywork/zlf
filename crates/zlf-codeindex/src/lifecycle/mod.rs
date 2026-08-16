//! Incremental per-file generation lifecycle over the blob store.

mod state;

pub use state::{DeleteOutcome, FileGeneration, GcStats, ImportOutcome, ImportSummary, IndexError};

use crate::blob::{sha256_hex, BlobId, BlobStore};
use crate::discovery::{DiscoveryInventory, FileRef};
use crate::enricher::{Enricher, EnrichmentRecord};
use crate::language::Language;
use crate::parse::registry;
use crate::symbol::CodeSymbol;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use state::{load_states, rel_key, state_path, write_state};

/// Incremental index lifecycle: per-file generations over a blob store.
pub struct IndexLifecycle {
    root: PathBuf,
    blobs: BlobStore,
    states: HashMap<String, FileGeneration>,
}

impl IndexLifecycle {
    /// Open (or create) a lifecycle rooted at `root`. Loads prior generations.
    pub fn open(root: impl Into<PathBuf>) -> Result<Self, IndexError> {
        let root = root.into();
        fs::create_dir_all(&root)?;
        let blobs = BlobStore::open(root.join("blobs"))?;
        let state_root = root.join("state");
        fs::create_dir_all(&state_root)?;
        let states = load_states(&state_root)?;
        Ok(IndexLifecycle {
            root,
            blobs,
            states,
        })
    }

    /// Import one file generation. Idempotent on unchanged fingerprints.
    pub fn import_file(
        &mut self,
        file: &FileRef,
        source: &[u8],
        enrichers: &[&dyn Enricher],
    ) -> Result<ImportOutcome, IndexError> {
        let key = rel_key(&file.rel_path)?;
        let fingerprint = sha256_hex(source);
        if self
            .states
            .get(&key)
            .is_some_and(|g| g.fingerprint == fingerprint)
        {
            return Ok(ImportOutcome::Unchanged);
        }

        let (mut symbols, complete) = match file.language {
            Some(language) => self.extract(language, source),
            None => (Vec::new(), true),
        };
        let enrichment = apply_enrichers(enrichers, file, source, &mut symbols);
        let prepared = Prepared {
            fingerprint,
            symbols,
            complete,
            enrichment,
        };
        self.commit(&key, file, source, prepared)?;

        Ok(if complete {
            ImportOutcome::Published
        } else {
            ImportOutcome::Incomplete
        })
    }

    fn commit(
        &mut self,
        key: &str,
        file: &FileRef,
        source: &[u8],
        prepared: Prepared,
    ) -> Result<(), IndexError> {
        let blob_id = self.blobs.put(source)?;
        let revision = self.states.get(key).map(|g| g.revision + 1).unwrap_or(1);
        let generation = FileGeneration {
            rel_path: key.to_string(),
            language: file.language,
            blob_id: blob_id.hex(),
            fingerprint: prepared.fingerprint,
            revision,
            complete: prepared.complete,
            symbols: prepared.symbols,
            enrichment: prepared.enrichment,
        };
        write_state(&self.root, key, &generation)?;
        self.states.insert(key.to_string(), generation);
        Ok(())
    }

    /// Import a whole discovery inventory and converge deletions.
    pub fn import_inventory(
        &mut self,
        inventory: &DiscoveryInventory,
        scan_root: &Path,
        enrichers: &[&dyn Enricher],
    ) -> Result<ImportSummary, IndexError> {
        let mut summary = ImportSummary::default();
        let mut live: HashSet<String> = HashSet::new();

        for file in &inventory.files {
            live.insert(rel_key(&file.rel_path)?);
            let path = scan_root.join(&file.rel_path);
            let source = fs::read(&path)?;
            match self.import_file(file, &source, enrichers)? {
                ImportOutcome::Unchanged => summary.unchanged += 1,
                ImportOutcome::Published => summary.published += 1,
                ImportOutcome::Incomplete => summary.incomplete += 1,
            }
        }

        // Converge deletions: drop generations not present in the new scan.
        let stale: Vec<String> = self
            .states
            .keys()
            .filter(|k| !live.contains(*k))
            .cloned()
            .collect();
        for key in stale {
            if self.delete_key(&key)? == DeleteOutcome::Removed {
                summary.deleted += 1;
            }
        }

        Ok(summary)
    }

    /// Delete a file's generation and its persisted state.
    pub fn delete_file(&mut self, rel_path: &Path) -> Result<DeleteOutcome, IndexError> {
        let key = rel_key(rel_path)?;
        self.delete_key(&key)
    }

    /// The set of blob ids referenced by current generations (GC input).
    pub fn live_blob_ids(&self) -> HashSet<BlobId> {
        self.states
            .values()
            .filter_map(|g| BlobId::from_hex(&g.blob_id))
            .collect()
    }

    /// Remove unreferenced blobs.
    pub fn gc(&self) -> Result<GcStats, IndexError> {
        let live = self.live_blob_ids();
        let removed = self.blobs.collect_garbage(&live)?;
        let kept = live.iter().filter(|id| self.blobs.contains(id)).count();
        Ok(GcStats {
            removed_blobs: removed,
            kept_blobs: kept,
        })
    }

    /// All current generations (reopen inspection / downstream consumers).
    pub fn file_generations(&self) -> Vec<FileGeneration> {
        let mut gens: Vec<FileGeneration> = self.states.values().cloned().collect();
        gens.sort_by(|a, b| a.rel_path.cmp(&b.rel_path));
        gens
    }

    /// Read a stored blob (source export) for a generation.
    pub fn read_source(&self, generation: &FileGeneration) -> Result<Vec<u8>, IndexError> {
        let id = BlobId::from_hex(&generation.blob_id).ok_or_else(|| {
            IndexError::Io(io::Error::new(io::ErrorKind::InvalidData, "bad blob id"))
        })?;
        Ok(self.blobs.get(&id)?)
    }

    fn extract(&self, language: Language, source: &[u8]) -> (Vec<CodeSymbol>, bool) {
        match registry::parse(language, source) {
            Ok(tree) => (registry::extract(language, &tree, source), true),
            Err(_) => (Vec::new(), false),
        }
    }

    fn delete_key(&mut self, key: &str) -> Result<DeleteOutcome, IndexError> {
        let Some(generation) = self.states.remove(key) else {
            return Ok(DeleteOutcome::NotPresent);
        };
        let _ = generation;
        let path = state_path(&self.root, key);
        if path.exists() {
            fs::remove_file(path)?;
        }
        Ok(DeleteOutcome::Removed)
    }
}

/// A fully extracted and enriched generation, ready to be committed.
struct Prepared {
    fingerprint: String,
    symbols: Vec<CodeSymbol>,
    complete: bool,
    enrichment: Vec<EnrichmentRecord>,
}

fn apply_enrichers(
    enrichers: &[&dyn Enricher],
    file: &FileRef,
    source: &[u8],
    symbols: &mut Vec<CodeSymbol>,
) -> Vec<EnrichmentRecord> {
    let mut enrichment = Vec::new();
    for enricher in enrichers {
        match enricher.enrich(file, source) {
            Ok(extra) => {
                let count = extra.len();
                symbols.extend(extra);
                let (tool, version) = enricher.tool_identity();
                enrichment.push(EnrichmentRecord {
                    tool: tool.to_string(),
                    version: version.to_string(),
                    capabilities: enricher
                        .capabilities()
                        .iter()
                        .map(|s| s.to_string())
                        .collect(),
                    symbol_count: count,
                });
            }
            Err(_) => {
                // Non-fatal: fall back to syntax-only and keep provenance.
            }
        }
    }
    enrichment
}
