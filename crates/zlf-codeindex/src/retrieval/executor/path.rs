//! Top-N shortest simple paths and simple cycles over the traversal graph.

use super::{Tracker, TraversalGraph};
use crate::retrieval::ast::{CodeBudgets, Exhaustion, QueryResult};
use std::collections::HashSet;

/// Top-N shortest simple paths from `from` to `to`, deterministically ordered
/// by (path length, lexicographic path).
pub fn shortest_paths(
    graph: &TraversalGraph,
    from: &str,
    to: &str,
    top_n: usize,
    budgets: CodeBudgets,
) -> QueryResult<Vec<String>> {
    let mut tracker = Tracker::new(budgets);
    let mut results = Vec::new();
    let mut path = vec![from.to_string()];
    let mut on_path = HashSet::new();
    on_path.insert(from.to_string());
    let mut state = SearchState {
        tracker: &mut tracker,
        results: &mut results,
        path: &mut path,
        on_path: &mut on_path,
        path_count: 0usize,
        depth: 0usize,
        edges: 0usize,
        top_n,
    };
    dfs_shortest(graph, from, to, &mut state);
    results.sort_by(|a, b| a.len().cmp(&b.len()).then_with(|| a.cmp(b)));
    results.truncate(top_n);
    QueryResult {
        answers: results,
        exhausted: tracker.exhausted,
    }
}

struct SearchState<'a> {
    tracker: &'a mut Tracker,
    results: &'a mut Vec<Vec<String>>,
    path: &'a mut Vec<String>,
    on_path: &'a mut HashSet<String>,
    path_count: usize,
    depth: usize,
    edges: usize,
    top_n: usize,
}

fn dfs_shortest(graph: &TraversalGraph, node: &str, to: &str, state: &mut SearchState<'_>) {
    if node == to && state.path.len() > 1 {
        record_path(state);
        return;
    }
    if !state.tracker.tick(state.path_count, state.edges) {
        return;
    }
    let Some(neighbors) = graph.out.get(node) else {
        return;
    };
    if !depth_gate(state.tracker, state.depth, !neighbors.is_empty()) {
        return;
    }
    for (target, _) in neighbors {
        if target == to || !state.on_path.contains(target) {
            state.edges += 1;
            state.path.push(target.clone());
            state.on_path.insert(target.clone());
            state.depth += 1;
            dfs_shortest(graph, target, to, state);
            state.depth -= 1;
            state.on_path.remove(target);
            state.path.pop();
            if state.results.len() >= state.top_n || !state.tracker.exhausted.is_empty() {
                return;
            }
        }
    }
}

fn record_path(state: &mut SearchState<'_>) {
    state.results.push(state.path.clone());
    state.path_count += 1;
    if state.path_count >= state.tracker.budgets.path_count {
        state.tracker.exhausted.push(Exhaustion::Paths);
    }
}

/// Simple cycles containing the symbol (bounded, deterministically sorted).
pub fn simple_cycles(
    graph: &TraversalGraph,
    symbol: &str,
    budgets: CodeBudgets,
) -> QueryResult<Vec<String>> {
    let mut tracker = Tracker::new(budgets);
    let mut results = Vec::new();
    let mut path = vec![symbol.to_string()];
    let mut on_path = HashSet::new();
    on_path.insert(symbol.to_string());
    let mut state = CycleState {
        tracker: &mut tracker,
        results: &mut results,
        path: &mut path,
        on_path: &mut on_path,
        path_count: 0usize,
        depth: 0usize,
        edges: 0usize,
    };
    dfs_cycles(graph, symbol, symbol, &mut state);
    results.sort();
    QueryResult {
        answers: results,
        exhausted: tracker.exhausted,
    }
}

struct CycleState<'a> {
    tracker: &'a mut Tracker,
    results: &'a mut Vec<Vec<String>>,
    path: &'a mut Vec<String>,
    on_path: &'a mut HashSet<String>,
    path_count: usize,
    depth: usize,
    edges: usize,
}

fn dfs_cycles(graph: &TraversalGraph, start: &str, node: &str, state: &mut CycleState<'_>) {
    if !state.tracker.tick(state.path_count, state.edges) {
        return;
    }
    let Some(neighbors) = graph.out.get(node) else {
        return;
    };
    if !depth_gate(state.tracker, state.depth, !neighbors.is_empty()) {
        return;
    }
    for (target, _) in neighbors {
        if target == start && state.path.len() > 1 {
            state.results.push(state.path.clone());
            state.path_count += 1;
            if state.path_count >= state.tracker.budgets.path_count {
                state.tracker.exhausted.push(Exhaustion::Paths);
            }
            continue;
        }
        if !state.on_path.contains(target) {
            state.edges += 1;
            state.path.push(target.clone());
            state.on_path.insert(target.clone());
            state.depth += 1;
            dfs_cycles(graph, start, target, state);
            state.depth -= 1;
            state.on_path.remove(target);
            state.path.pop();
        }
    }
}

fn depth_gate(tracker: &mut Tracker, depth: usize, has_neighbors: bool) -> bool {
    if depth >= tracker.budgets.depth {
        if has_neighbors {
            tracker.exhausted.push(Exhaustion::Depth);
        }
        return false;
    }
    true
}
