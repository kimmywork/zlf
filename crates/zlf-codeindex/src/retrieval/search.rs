//! Derivative Okapi-BM25 symbol index over the persisted canonical symbols.
//!
//! The index is rebuildable from the graph storage; it never replaces the
//! graph as the source of truth.

use crate::graph::model::LABEL_SYMBOL;
use crate::graph::persist::err;
use crate::retrieval::analyzer::{query_tokens, subtokens};
use crate::retrieval::ast::{Exhaustion, QueryResult, SearchFilters};
use std::collections::HashMap;
use zlf_storage::Storage;

const K1: f64 = 1.2;
const B: f64 = 0.75;
const NAME_WEIGHT: f64 = 2.0;

/// One indexed symbol document.
#[derive(Debug, Clone, PartialEq)]
pub struct SymbolDoc {
    pub id: String,
    pub name: String,
    pub qualified_name: String,
    pub kind: String,
    pub signature: String,
    pub doc: String,
    pub repo: String,
    pub language: String,
    pub path: String,
}

/// A ranked search hit with human-readable metadata.
#[derive(Debug, Clone, PartialEq)]
pub struct Hit {
    pub symbol_id: String,
    pub score: f64,
    pub name: String,
    pub qualified_name: String,
    pub kind: String,
    pub language: String,
    pub path: String,
}

/// Rebuildable BM25 index over symbol documents.
pub struct SymbolIndex {
    docs: Vec<SymbolDoc>,
    terms: Vec<Vec<(String, f64)>>,
    df: HashMap<String, usize>,
    avg_len: f64,
}

impl SymbolIndex {
    /// Build the index from all `code_symbol` nodes and their file nodes.
    pub fn build(storage: &Storage) -> Result<Self, crate::graph::persist::GraphError> {
        let mut docs = Vec::new();
        for node in storage.get_nodes_by_label(LABEL_SYMBOL).map_err(err)? {
            docs.push(doc_from_node(storage, node));
        }
        Self::from_docs(docs)
    }

    fn from_docs(docs: Vec<SymbolDoc>) -> Result<Self, crate::graph::persist::GraphError> {
        let mut terms = Vec::with_capacity(docs.len());
        let mut df: HashMap<String, usize> = HashMap::new();
        let mut total_len = 0.0;
        for doc in &docs {
            let tokens = doc_tokens(doc);
            total_len += tokens.len() as f64;
            for (term, _) in &tokens {
                *df.entry(term.clone()).or_insert(0) += 1;
            }
            terms.push(tokens);
        }
        let avg_len = if docs.is_empty() {
            1.0
        } else {
            total_len / docs.len() as f64
        };
        Ok(SymbolIndex {
            docs,
            terms,
            df,
            avg_len,
        })
    }

    /// Exact lookup by simple name (boundary-subtoken matching included via
    /// the analyzer tokens; exact name first).
    pub fn search(
        &self,
        query: &str,
        top_k: usize,
        filters: &SearchFilters,
        candidate_budget: usize,
    ) -> QueryResult<Hit> {
        let query_terms = query_tokens(query);
        let mut scored: Vec<Hit> = Vec::new();
        let mut exhausted = Vec::new();
        let mut scanned = 0usize;
        for (doc, terms) in self.docs.iter().zip(self.terms.iter()) {
            if !filters.matches(doc) {
                continue;
            }
            scanned += 1;
            if scanned > candidate_budget {
                exhausted.push(Exhaustion::Visited);
                break;
            }
            let score = score(terms, &query_terms, &self.df, self.docs.len(), self.avg_len);
            if score > 0.0 {
                scored.push(Hit {
                    symbol_id: doc.id.clone(),
                    score,
                    name: doc.name.clone(),
                    qualified_name: doc.qualified_name.clone(),
                    kind: doc.kind.clone(),
                    language: doc.language.clone(),
                    path: doc.path.clone(),
                });
            }
        }
        ranked(scored, top_k, exhausted)
    }
}

fn ranked(scored: Vec<Hit>, top_k: usize, exhausted: Vec<Exhaustion>) -> QueryResult<Hit> {
    let mut scored = scored;
    scored.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.symbol_id.cmp(&b.symbol_id))
    });
    scored.truncate(top_k);
    QueryResult {
        answers: scored,
        exhausted,
    }
}

fn doc_tokens(doc: &SymbolDoc) -> Vec<(String, f64)> {
    let mut counts: HashMap<String, f64> = HashMap::new();
    add(&mut counts, &doc.name, NAME_WEIGHT);
    add(&mut counts, &doc.qualified_name, NAME_WEIGHT);
    add(&mut counts, &doc.kind, 1.0);
    add(&mut counts, &doc.signature, 1.0);
    add(&mut counts, &doc.doc, 0.5);
    counts.into_iter().collect()
}

fn doc_from_node(storage: &Storage, node: zlf_core::Node) -> SymbolDoc {
    let file = node
        .get_property("file_id")
        .and_then(|v| v.as_string())
        .and_then(|fid| storage.get_node(fid).ok().flatten());
    let props = |key: &str| {
        node.get_property(key)
            .and_then(|v| v.as_string())
            .unwrap_or("")
            .to_string()
    };
    let file_prop = |key: &str| {
        file.as_ref()
            .and_then(|f| f.get_property(key))
            .and_then(|v| v.as_string())
            .unwrap_or("")
            .to_string()
    };
    SymbolDoc {
        id: node.id.clone(),
        name: props("simple_name"),
        qualified_name: props("qualified_name"),
        kind: props("kind"),
        signature: props("signature"),
        doc: String::new(),
        repo: file_prop("repo_id"),
        language: file_prop("language"),
        path: file_prop("rel_path"),
    }
}

fn add(counts: &mut HashMap<String, f64>, text: &str, weight: f64) {
    for token in subtokens(text) {
        *counts.entry(token).or_insert(0.0) += weight;
    }
}

fn score(
    terms: &[(String, f64)],
    query_terms: &[String],
    df: &HashMap<String, usize>,
    n: usize,
    avg_len: f64,
) -> f64 {
    let doc_len: f64 = terms.iter().map(|(_, w)| w).sum();
    query_terms
        .iter()
        .map(|q| term_score(q, terms, doc_len, avg_len, df, n))
        .sum()
}

fn term_score(
    q: &str,
    terms: &[(String, f64)],
    doc_len: f64,
    avg_len: f64,
    df: &HashMap<String, usize>,
    n: usize,
) -> f64 {
    let Some(tf) = terms.iter().find(|(t, _)| t == q).map(|(_, w)| *w) else {
        return 0.0;
    };
    let doc_freq = df.get(q).copied().unwrap_or(0) as f64;
    let idf = (1.0 + (n as f64 - doc_freq + 0.5) / (doc_freq + 0.5)).ln();
    let tf_norm = tf * (K1 + 1.0) / (tf + K1 * (1.0 - B + B * doc_len / avg_len));
    idf * tf_norm
}

impl SearchFilters {
    fn matches(&self, doc: &SymbolDoc) -> bool {
        if self.repo.as_deref().is_some_and(|r| r != doc.repo) {
            return false;
        }
        if self.language.as_deref().is_some_and(|l| l != doc.language) {
            return false;
        }
        if self
            .path_prefix
            .as_deref()
            .is_some_and(|p| !doc.path.starts_with(p))
        {
            return false;
        }
        if !self.kinds.is_empty() && !self.kinds.iter().any(|k| k == &doc.kind) {
            return false;
        }
        true
    }
}
