//! The typed `CodeQuery` AST shared by zlf-Prolog predicates and JSON/HTTP.

use crate::graph::model::EdgeKind;
use serde::{Deserialize, Serialize};

/// Finite budgets for every traversal/expansion request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CodeBudgets {
    pub depth: usize,
    pub visited_symbols: usize,
    pub traversed_edges: usize,
    pub path_count: usize,
    pub timeout_ms: u64,
}

impl Default for CodeBudgets {
    fn default() -> Self {
        CodeBudgets {
            depth: 32,
            visited_symbols: 100_000,
            traversed_edges: 500_000,
            path_count: 10_000,
            timeout_ms: 5_000,
        }
    }
}

/// Symbol filters for search.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchFilters {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path_prefix: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub kinds: Vec<String>,
}

/// The one query language for bounded code retrieval.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum CodeQuery {
    Search {
        query: String,
        #[serde(default = "default_top_k")]
        top_k: usize,
        #[serde(default)]
        filters: SearchFilters,
        #[serde(default = "default_candidates")]
        candidate_budget: usize,
    },
    Callers {
        symbol: String,
        #[serde(default)]
        budgets: CodeBudgets,
    },
    Callees {
        symbol: String,
        #[serde(default)]
        budgets: CodeBudgets,
    },
    Path {
        from: String,
        to: String,
        #[serde(default = "default_top_n")]
        top_n: usize,
        #[serde(default)]
        budgets: CodeBudgets,
    },
    Cycle {
        symbol: String,
        #[serde(default)]
        budgets: CodeBudgets,
    },
    Expand {
        symbols: Vec<String>,
        edge_kinds: Vec<String>,
        #[serde(default)]
        budgets: CodeBudgets,
    },
}

pub fn default_top_k() -> usize {
    10
}

pub fn default_candidates() -> usize {
    1_000
}

pub fn default_top_n() -> usize {
    8
}

/// A budget that was exhausted during execution (explicit exhaustion).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "budget")]
pub enum Exhaustion {
    Depth,
    Visited,
    Edges,
    Paths,
    Timeout,
}

impl Exhaustion {
    pub fn as_str(self) -> &'static str {
        match self {
            Exhaustion::Depth => "depth",
            Exhaustion::Visited => "visited",
            Exhaustion::Edges => "edges",
            Exhaustion::Paths => "paths",
            Exhaustion::Timeout => "timeout",
        }
    }
}

/// Ordered answers plus explicit exhaustion metadata.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct QueryResult<T> {
    pub answers: Vec<T>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub exhausted: Vec<Exhaustion>,
}

impl<T> QueryResult<T> {
    pub fn new(answers: Vec<T>) -> Self {
        QueryResult {
            answers,
            exhausted: Vec::new(),
        }
    }
}

/// Map an edge-kind string to its typed kind (used by Expand/JSON).
pub fn parse_edge_kind(s: &str) -> Option<EdgeKind> {
    match s {
        "code_calls" | "calls" => Some(EdgeKind::Calls),
        "code_references" | "references" => Some(EdgeKind::References),
        "code_imports" | "imports" => Some(EdgeKind::Imports),
        "code_extends" | "extends" => Some(EdgeKind::Extends),
        "code_implements" | "implements" => Some(EdgeKind::Implements),
        "code_links" | "links" => Some(EdgeKind::Links),
        _ => None,
    }
}
