//! Canonical code-graph model types.

use crate::symbol::SourceRange;
use serde::{Deserialize, Serialize};

/// Node labels used by the canonical code graph.
pub const LABEL_REPOSITORY: &str = "code_repository";
pub const LABEL_FILE: &str = "code_file";
pub const LABEL_MODULE: &str = "code_module";
pub const LABEL_SYMBOL: &str = "code_symbol";
pub const LABEL_CONTRACT: &str = "code_contract";
pub const LABEL_EXTERNAL: &str = "code_external";

/// Confidence class attached to every relation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Certainty {
    Unresolved = 0,
    Inferred = 1,
    Declared = 2,
    Specified = 3,
    Resolved = 4,
}

impl Certainty {
    pub fn as_str(self) -> &'static str {
        match self {
            Certainty::Unresolved => "unresolved",
            Certainty::Inferred => "inferred",
            Certainty::Declared => "declared",
            Certainty::Specified => "specified",
            Certainty::Resolved => "resolved",
        }
    }
}

/// Canonical typed edge kinds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EdgeKind {
    Contains,
    Defines,
    References,
    Calls,
    Imports,
    Extends,
    Implements,
    DependsOn,
    Links,
}

impl EdgeKind {
    /// Storage edge type (Prolog `EdgeType(Source, Target)` predicate name).
    pub fn edge_type(self) -> &'static str {
        match self {
            EdgeKind::Contains => "code_contains",
            EdgeKind::Defines => "code_defines",
            EdgeKind::References => "code_references",
            EdgeKind::Calls => "code_calls",
            EdgeKind::Imports => "code_imports",
            EdgeKind::Extends => "code_extends",
            EdgeKind::Implements => "code_implements",
            EdgeKind::DependsOn => "code_depends_on",
            EdgeKind::Links => "code_links",
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            EdgeKind::Contains => "contains",
            EdgeKind::Defines => "defines",
            EdgeKind::References => "references",
            EdgeKind::Calls => "calls",
            EdgeKind::Imports => "imports",
            EdgeKind::Extends => "extends",
            EdgeKind::Implements => "implements",
            EdgeKind::DependsOn => "depends_on",
            EdgeKind::Links => "links",
        }
    }
}

/// One provenance record in an edge's history (upgrades never delete it).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EvidenceRecord {
    pub certainty: Certainty,
    pub provider: String,
    pub provider_version: String,
}

/// A canonical occurrence/relation edge with independent identity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodeEdge {
    pub id: String,
    pub kind: EdgeKind,
    pub source: String,
    pub target: String,
    pub range: Option<SourceRange>,
    pub certainty: Certainty,
    pub provider: String,
    pub provider_version: String,
    /// Extraction rule (node type) that produced an inferred edge.
    pub extraction_rule: Option<String>,
    /// Prior certainties/provenance; upgrades append, never remove.
    pub history: Vec<EvidenceRecord>,
    /// Owning file node id (empty for repo-scoped edges like contract links).
    pub owner: String,
}

/// A canonical graph node (all properties are string-valued).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodeNodeRecord {
    pub id: String,
    pub labels: Vec<String>,
    pub properties: Vec<(String, String)>,
}

impl CodeNodeRecord {
    pub fn new(id: String, labels: Vec<String>) -> Self {
        CodeNodeRecord {
            id,
            labels,
            properties: Vec::new(),
        }
    }

    pub fn with(mut self, key: &str, value: &str) -> Self {
        self.properties.push((key.to_string(), value.to_string()));
        self
    }
}

/// Repository node record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepositoryRecord {
    pub id: String,
    pub name: String,
}

/// File node record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileRecord {
    pub id: String,
    pub repo_id: String,
    pub rel_path: String,
    pub language: Option<crate::Language>,
    pub fingerprint: String,
    pub revision: u64,
}

/// Symbol definition record (identity carries scope/kind/name/signature).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SymbolRecord {
    pub id: String,
    pub kind: crate::SymbolKind,
    pub simple_name: String,
    pub qualified_name: String,
    pub signature: String,
    pub range: crate::SourceRange,
    pub enclosing_scope: Option<String>,
    pub file_id: String,
    /// Overload discriminator within the same scope (0 when unique).
    pub overload_index: u32,
}

/// Everything lowered for one file in one revision.
#[derive(Debug, Clone)]
pub struct FileGraph {
    pub file: FileRecord,
    pub module_id: String,
    pub symbols: Vec<SymbolRecord>,
    pub edges: Vec<CodeEdge>,
    /// External (unresolved) nodes introduced by this file; shared, not owned.
    pub external_nodes: Vec<CodeNodeRecord>,
    /// Node ids owned by this file (superseded on change/delete).
    pub owns_nodes: Vec<String>,
    /// Edge ids owned by this file (superseded on change/delete).
    pub owns_edges: Vec<String>,
}

/// The lowered revision of one repository.
#[derive(Debug, Clone)]
pub struct GraphRevision {
    pub repository: RepositoryRecord,
    pub files: Vec<FileGraph>,
}
