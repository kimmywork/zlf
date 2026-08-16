//! Bounded traversal executor over the deduplicated adjacency projection.

mod path;

pub use path::{shortest_paths, simple_cycles};

use crate::graph::persist::err;
use crate::retrieval::ast::{CodeBudgets, Exhaustion, QueryResult};
use std::collections::{BTreeMap, HashSet, VecDeque};
use std::time::Instant;
use zlf_storage::Storage;

const CONTRACT_KIND: &str = "links";

/// Deterministic adjacency view built from `code_adj` projection edges.
/// Contract edges are opt-in per query.
pub struct TraversalGraph {
    pub(crate) out: BTreeMap<String, Vec<(String, String)>>,
    pub(crate) in_: BTreeMap<String, Vec<(String, String)>>,
}

impl TraversalGraph {
    pub fn from_storage(
        storage: &Storage,
        include_contracts: bool,
    ) -> Result<Self, crate::graph::persist::GraphError> {
        let mut out: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
        let mut in_: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
        for edge in storage.get_edges_by_type("code_adj").map_err(err)? {
            let kind = edge
                .get_property("kind")
                .and_then(|v| v.as_string())
                .unwrap_or("")
                .to_string();
            if kind == CONTRACT_KIND && !include_contracts {
                continue;
            }
            out.entry(edge.source.clone())
                .or_default()
                .push((edge.target.clone(), kind.clone()));
            in_.entry(edge.target.clone())
                .or_default()
                .push((edge.source.clone(), kind));
        }
        for adjacency in out.values_mut() {
            adjacency.sort();
        }
        for adjacency in in_.values_mut() {
            adjacency.sort();
        }
        Ok(TraversalGraph { out, in_ })
    }

    /// A view keeping only the given adjacency kinds (per-query opt-in).
    pub fn filtered(&self, keep: &[&str]) -> TraversalGraph {
        let keep_kind = |kind: &str| keep.contains(&kind);
        let mut out: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
        let mut in_: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
        for (node, neighbors) in &self.out {
            for (target, kind) in neighbors {
                if keep_kind(kind) {
                    out.entry(node.clone())
                        .or_default()
                        .push((target.clone(), kind.clone()));
                    in_.entry(target.clone())
                        .or_default()
                        .push((node.clone(), kind.clone()));
                }
            }
        }
        TraversalGraph { out, in_ }
    }
}

pub(super) struct Tracker {
    pub(super) budgets: CodeBudgets,
    deadline: Instant,
    pub(super) exhausted: Vec<Exhaustion>,
}

impl Tracker {
    pub(super) fn new(budgets: CodeBudgets) -> Self {
        Tracker {
            budgets,
            deadline: Instant::now() + std::time::Duration::from_millis(budgets.timeout_ms),
            exhausted: Vec::new(),
        }
    }

    pub(super) fn tick(&mut self, states: usize, edges: usize) -> bool {
        if Instant::now() >= self.deadline {
            self.exhausted.push(Exhaustion::Timeout);
            return false;
        }
        if states > self.budgets.visited_symbols {
            self.exhausted.push(Exhaustion::Visited);
            return false;
        }
        if edges > self.budgets.traversed_edges {
            self.exhausted.push(Exhaustion::Edges);
            return false;
        }
        true
    }
}

/// Reachable symbols (deduplicated) along the requested adjacency direction.
pub fn reachable(
    graph: &TraversalGraph,
    start: &str,
    budgets: CodeBudgets,
    outgoing: bool,
) -> QueryResult<String> {
    let mut tracker = Tracker::new(budgets);
    let adjacency = if outgoing { &graph.out } else { &graph.in_ };
    let mut visited = bfs(adjacency, start, budgets, &mut tracker);
    visited.remove(start);
    let mut answers: Vec<String> = visited.into_iter().collect();
    answers.sort();
    QueryResult {
        answers,
        exhausted: tracker.exhausted,
    }
}

fn bfs(
    adjacency: &BTreeMap<String, Vec<(String, String)>>,
    start: &str,
    budgets: CodeBudgets,
    tracker: &mut Tracker,
) -> HashSet<String> {
    let mut visited = HashSet::new();
    visited.insert(start.to_string());
    let mut queue = VecDeque::from([(start.to_string(), 0usize)]);
    let mut edges = 0usize;
    while let Some((node, depth)) = queue.pop_front() {
        if !tracker.tick(visited.len(), edges) {
            break;
        }
        let Some(neighbors) = adjacency.get(&node) else {
            continue;
        };
        if depth >= budgets.depth {
            if !neighbors.is_empty() {
                tracker.exhausted.push(Exhaustion::Depth);
            }
            continue;
        }
        for (target, _) in neighbors {
            edges += 1;
            if visited.insert(target.clone()) {
                queue.push_back((target.clone(), depth + 1));
            }
        }
    }
    visited
}
