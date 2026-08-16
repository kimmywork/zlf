//! Canonical code graph: identity, lowering, persistence, projection.

pub mod contract;
pub mod identity;
pub mod lower;
pub mod model;
pub mod occurrence;
pub mod persist;
pub mod sync;

use crate::lifecycle::FileGeneration;
use std::path::Path;
use std::sync::Arc;
use zlf_storage::Storage;

use contract::ContractManifest;
use identity::file_id;
use persist::err;

pub use contract::{resolve_contracts, ContractMapping, ContractStats};
pub use identity::{adjacency_id, contract_id, external_id, module_id, occurrence_id, symbol_id};
pub use lower::lower_file;
pub use model::{
    Certainty, CodeEdge, CodeNodeRecord, EdgeKind, EvidenceRecord, FileGraph, FileRecord,
    GraphRevision, RepositoryRecord, SymbolRecord, LABEL_CONTRACT, LABEL_EXTERNAL, LABEL_FILE,
    LABEL_MODULE, LABEL_REPOSITORY, LABEL_SYMBOL,
};
pub use occurrence::{extract_occurrences, Occurrence};
pub use persist::{
    DeleteStats, GraphError, GraphStats, GraphWriter, UpgradeOutcome, ADJ_EDGE_TYPE,
};
pub use sync::{sync_repository, SyncStats};

/// High-level code-graph facade over a graph storage directory.
pub struct CodeGraph {
    storage: Arc<Storage>,
}

impl CodeGraph {
    /// Open (creating if needed) the graph storage under `path/storage`.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, GraphError> {
        let storage_path = path.as_ref().join("storage");
        let storage = if storage_path.exists() {
            Storage::open_existing(&storage_path).map_err(err)?
        } else {
            Storage::open(&storage_path).map_err(err)?
        };
        Ok(CodeGraph {
            storage: Arc::new(storage),
        })
    }

    /// Ingest one file generation (idempotent on identical fingerprint).
    pub fn ingest_file(
        &self,
        repo_id: &str,
        generation: &FileGeneration,
        source: &[u8],
    ) -> Result<GraphStats, GraphError> {
        let writer = GraphWriter::new(&self.storage);
        writer.upsert_repository(&repo_record(repo_id))?;
        writer.upsert_file(&lower_file(repo_id, generation, source))
    }

    /// Remove every record owned by a file.
    pub fn remove_file(&self, repo_id: &str, rel_path: &str) -> Result<DeleteStats, GraphError> {
        let fid = file_id(repo_id, rel_path);
        GraphWriter::new(&self.storage).delete_file(&fid)
    }

    /// The stored fingerprint of a file, if previously ingested.
    pub fn file_fingerprint(
        &self,
        repo_id: &str,
        rel_path: &str,
    ) -> Result<Option<String>, GraphError> {
        let fid = file_id(repo_id, rel_path);
        GraphWriter::new(&self.storage).file_fingerprint(&fid)
    }

    /// Rebuild the deduplicated adjacency projection from occurrence edges.
    pub fn rebuild_adjacency(&self) -> Result<usize, GraphError> {
        GraphWriter::new(&self.storage).rebuild_adjacency()
    }

    /// Resolve a versioned contract manifest into contract nodes and links.
    pub fn resolve_contracts(
        &self,
        manifest: &ContractManifest,
    ) -> Result<contract::ContractStats, GraphError> {
        contract::resolve_contracts(&GraphWriter::new(&self.storage), manifest)
    }

    /// Synchronize a repository revision from a stage-1 lifecycle.
    pub fn sync(
        &self,
        repo_id: &str,
        lifecycle: &crate::lifecycle::IndexLifecycle,
    ) -> Result<SyncStats, GraphError> {
        sync_repository(&self.storage, repo_id, lifecycle)
    }

    /// Underlying storage (read side for verification/query).
    pub fn storage(&self) -> &Storage {
        &self.storage
    }
}

fn repo_record(repo_id: &str) -> RepositoryRecord {
    RepositoryRecord {
        id: repo_id.to_string(),
        name: repo_id.to_string(),
    }
}
