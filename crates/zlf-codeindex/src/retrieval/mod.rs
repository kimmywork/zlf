//! Code retrieval facade: BM25 search + bounded traversal, shared by
//! zlf-Prolog predicates and JSON/HTTP via the single `CodeQuery` AST.

pub mod analyzer;
pub mod ast;
pub mod executor;
pub mod provider;
pub mod search;
pub mod viz;

use crate::graph::persist::GraphError;
use crate::retrieval::executor::{reachable, shortest_paths, simple_cycles, TraversalGraph};
use crate::retrieval::search::Hit;
use serde_json::{json, Value};
use std::collections::HashSet;
use zlf_storage::Storage;

pub use ast::{CodeBudgets, CodeQuery, Exhaustion, QueryResult, SearchFilters};
pub use provider::CodeQueryProvider;
pub use search::SymbolIndex;

const CALL_KINDS: [&str; 1] = ["calls"];
const PATH_KINDS: [&str; 2] = ["calls", "references"];

/// Bounded code retrieval over the persisted graph.
pub struct CodeRetrieval<'a> {
    storage: &'a Storage,
    index: SymbolIndex,
    graph: TraversalGraph,
}

impl<'a> CodeRetrieval<'a> {
    pub fn new(storage: &'a Storage) -> Result<Self, GraphError> {
        Ok(CodeRetrieval {
            storage,
            index: SymbolIndex::build(storage)?,
            graph: TraversalGraph::from_storage(storage, true)?,
        })
    }

    pub fn storage(&self) -> &Storage {
        self.storage
    }

    pub fn search(
        &self,
        query: &str,
        top_k: usize,
        filters: &SearchFilters,
        candidate_budget: usize,
    ) -> crate::retrieval::ast::QueryResult<Hit> {
        self.index.search(query, top_k, filters, candidate_budget)
    }

    pub fn callers(
        &self,
        symbol: &str,
        budgets: CodeBudgets,
    ) -> crate::retrieval::ast::QueryResult<String> {
        let graph = self.graph.filtered(&CALL_KINDS);
        reachable(&graph, symbol, budgets, false)
    }

    pub fn callees(
        &self,
        symbol: &str,
        budgets: CodeBudgets,
    ) -> crate::retrieval::ast::QueryResult<String> {
        let graph = self.graph.filtered(&CALL_KINDS);
        reachable(&graph, symbol, budgets, true)
    }

    pub fn paths(
        &self,
        from: &str,
        to: &str,
        top_n: usize,
        budgets: CodeBudgets,
        include_contracts: bool,
    ) -> crate::retrieval::ast::QueryResult<Vec<String>> {
        let kinds: Vec<&str> = if include_contracts {
            vec!["calls", "references", "links"]
        } else {
            PATH_KINDS.to_vec()
        };
        let graph = self.graph.filtered(&kinds);
        shortest_paths(&graph, from, to, top_n, budgets)
    }

    pub fn cycles(
        &self,
        symbol: &str,
        budgets: CodeBudgets,
    ) -> crate::retrieval::ast::QueryResult<Vec<String>> {
        let graph = self.graph.filtered(&CALL_KINDS);
        simple_cycles(&graph, symbol, budgets)
    }

    pub fn expand(
        &self,
        symbols: &[String],
        kinds: &[&str],
        budgets: CodeBudgets,
    ) -> crate::retrieval::ast::QueryResult<String> {
        let keep: Vec<&str> = if kinds.is_empty() {
            vec!["calls", "references", "imports", "extends", "implements"]
        } else {
            kinds.to_vec()
        };
        let graph = self.graph.filtered(&keep);
        let mut seen = HashSet::new();
        let mut exhausted = Vec::new();
        let mut edges = 0usize;
        for symbol in symbols {
            expand_one(
                &graph,
                symbol,
                &mut seen,
                &mut exhausted,
                budgets,
                &mut edges,
            );
            if !exhausted.is_empty() {
                break;
            }
        }
        let mut answers: Vec<String> = seen.into_iter().collect();
        answers.sort();
        crate::retrieval::ast::QueryResult { answers, exhausted }
    }

    /// Execute any `CodeQuery` and serialize a uniform JSON result.
    pub fn execute(&self, query: &CodeQuery) -> Result<Value, RetrievalError> {
        Ok(match query {
            CodeQuery::Search {
                query,
                top_k,
                filters,
                candidate_budget,
            } => search_json(self.search(query, *top_k, filters, *candidate_budget)),
            CodeQuery::Callers { symbol, budgets } => {
                reach_json("callers", self.callers(symbol, *budgets))
            }
            CodeQuery::Callees { symbol, budgets } => {
                reach_json("callees", self.callees(symbol, *budgets))
            }
            CodeQuery::Path {
                from,
                to,
                top_n,
                budgets,
            } => path_json(self.paths(from, to, *top_n, *budgets, false)),
            CodeQuery::Cycle { symbol, budgets } => cycle_json(self.cycles(symbol, *budgets)),
            CodeQuery::Expand {
                symbols,
                edge_kinds,
                budgets,
            } => expand_json(self, symbols, edge_kinds, *budgets),
        })
    }

    /// Parse a JSON request into the shared `CodeQuery` AST and execute it.
    pub fn execute_json(&self, json_text: &str) -> Result<Value, RetrievalError> {
        let query: CodeQuery = serde_json::from_str(json_text)?;
        self.execute(&query)
    }
}

fn expand_one(
    graph: &executor::TraversalGraph,
    start: &str,
    seen: &mut HashSet<String>,
    exhausted: &mut Vec<Exhaustion>,
    budgets: CodeBudgets,
    edges: &mut usize,
) {
    let mut stack = vec![start.to_string()];
    while let Some(node) = stack.pop() {
        if seen.len() > budgets.visited_symbols {
            exhausted.push(Exhaustion::Visited);
            return;
        }
        if !seen.insert(node.clone()) {
            continue;
        }
        expand_neighbors(graph, &node, &mut stack, edges, budgets, exhausted);
        if !exhausted.is_empty() {
            return;
        }
    }
}

fn expand_neighbors(
    graph: &executor::TraversalGraph,
    node: &str,
    stack: &mut Vec<String>,
    edges: &mut usize,
    budgets: CodeBudgets,
    exhausted: &mut Vec<Exhaustion>,
) {
    let Some(neighbors) = graph.out.get(node) else {
        return;
    };
    for (target, _) in neighbors {
        *edges += 1;
        if *edges > budgets.traversed_edges {
            exhausted.push(Exhaustion::Edges);
            return;
        }
        stack.push(target.clone());
    }
}

fn expand_json(
    retrieval: &CodeRetrieval<'_>,
    symbols: &[String],
    edge_kinds: &[String],
    budgets: CodeBudgets,
) -> Value {
    let kinds: Vec<&str> = edge_kinds.iter().map(String::as_str).collect();
    reach_json("expand", retrieval.expand(symbols, &kinds, budgets))
}

fn search_json(result: crate::retrieval::ast::QueryResult<search::Hit>) -> Value {
    json!({
        "op": "search",
        "answers": result.answers.iter().map(|h| json!({"symbol_id": h.symbol_id, "score": h.score})).collect::<Vec<_>>(),
        "exhausted": exhaustion_json(&result.exhausted),
    })
}

fn reach_json(op: &str, result: crate::retrieval::ast::QueryResult<String>) -> Value {
    json!({
        "op": op,
        "answers": result.answers.iter().map(|s| json!({"symbol": s})).collect::<Vec<_>>(),
        "exhausted": exhaustion_json(&result.exhausted),
    })
}

fn path_json(result: crate::retrieval::ast::QueryResult<Vec<String>>) -> Value {
    json!({
        "op": "path",
        "answers": result.answers.iter().map(|p| json!({"path": p})).collect::<Vec<_>>(),
        "exhausted": exhaustion_json(&result.exhausted),
    })
}

fn cycle_json(result: crate::retrieval::ast::QueryResult<Vec<String>>) -> Value {
    json!({
        "op": "cycle",
        "answers": result.answers.iter().map(|c| json!({"cycle": c})).collect::<Vec<_>>(),
        "exhausted": exhaustion_json(&result.exhausted),
    })
}

fn exhaustion_json(exhausted: &[Exhaustion]) -> Vec<Value> {
    exhausted.iter().map(|e| json!(e.as_str())).collect()
}

#[derive(Debug, thiserror::Error)]
pub enum RetrievalError {
    #[error("graph: {0}")]
    Graph(#[from] GraphError),
    #[error("json: {0}")]
    Json(#[from] serde_json::Error),
}
