use std::collections::{BTreeMap, HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::wam::error::{WamError, WamResult};
use crate::wam::predicate::PredicateKey;
use crate::wam::rule_store::CompiledRuleArtifact;

use super::stratification::{extract_signed_dependencies, Polarity, SignedDependency};

/// A negative cycle found during stratification analysis.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NegativeCycle {
    /// Predicates in the non-stratified SCC (sorted, stable order).
    pub predicates: Vec<PredicateKey>,
    /// Clause ids of the rule artifacts whose heads sit in the cycle.
    pub clauses: Vec<String>,
}

/// Stratification analysis result. `strata` maps each user-rule predicate to
/// its stratum; predicates inside a violated SCC get `usize::MAX` (their
/// stratum is undefined until the violation is fixed).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StratificationReport {
    pub strata: BTreeMap<PredicateKey, usize>,
    pub violations: Vec<NegativeCycle>,
}

impl StratificationReport {
    pub fn is_stratified(&self) -> bool {
        self.violations.is_empty()
    }
}

/// Compute SCCs, strata, and negative-cycle violations over the given rule
/// artifacts. Edges to predicates without user-rule clauses (builtins,
/// providers, introspection, graph algorithms) are dropped — those are
/// external/complete and negating them is always safe.
#[allow(clippy::too_many_lines)]
pub fn analyze(rules: &[CompiledRuleArtifact]) -> WamResult<StratificationReport> {
    let user: HashSet<PredicateKey> = rules.iter().map(|rule| rule.key.clone()).collect();
    let mut signed: HashMap<PredicateKey, HashSet<SignedDependency>> = HashMap::new();
    let mut clauses: HashMap<PredicateKey, Vec<String>> = HashMap::new();
    for artifact in rules {
        clauses
            .entry(artifact.key.clone())
            .or_default()
            .push(artifact.clause_id.clone());
        let dependencies = extract_signed_dependencies(&artifact.source)?;
        signed.entry(artifact.key.clone()).or_default().extend(
            dependencies
                .into_iter()
                .filter(|dependency| user.contains(&dependency.predicate)),
        );
    }

    let nodes: Vec<PredicateKey> = user.iter().cloned().collect();
    let mut adjacency: HashMap<PredicateKey, HashSet<(PredicateKey, Polarity)>> = HashMap::new();
    for (source, dependencies) in &signed {
        adjacency.entry(source.clone()).or_default().extend(
            dependencies
                .iter()
                .map(|dependency| (dependency.predicate.clone(), dependency.polarity)),
        );
    }

    let components = tarjan_sccs(&nodes, &adjacency);
    let mut violations = Vec::new();
    for component in &components {
        if let Some(cycle) = negative_cycle(component, &adjacency, &clauses) {
            violations.push(cycle);
        }
    }

    let mut strata = BTreeMap::new();
    let component_strata = component_strata(&components, &adjacency);
    for (index, component) in components.iter().enumerate() {
        let stratum = if violations.iter().any(|cycle| {
            cycle.predicates.iter().all(|key| component.contains(key))
                && cycle.predicates.len() == component.len()
        }) {
            usize::MAX
        } else {
            component_strata[&index]
        };
        for key in component {
            strata.insert(key.clone(), stratum);
        }
    }

    Ok(StratificationReport { strata, violations })
}

fn negative_cycle(
    component: &HashSet<PredicateKey>,
    adjacency: &HashMap<PredicateKey, HashSet<(PredicateKey, Polarity)>>,
    clauses: &HashMap<PredicateKey, Vec<String>>,
) -> Option<NegativeCycle> {
    let has_negative_internal_edge = component.iter().any(|source| {
        adjacency.get(source).is_some_and(|targets| {
            targets.iter().any(|(target, polarity)| {
                component.contains(target) && *polarity == Polarity::Negative
            })
        })
    });
    if !has_negative_internal_edge {
        return None;
    }
    let mut predicates: Vec<PredicateKey> = component.iter().cloned().collect();
    predicates.sort_by(|left, right| (&left.name, left.arity).cmp(&(&right.name, right.arity)));
    let clause_ids = predicates
        .iter()
        .filter_map(|key| clauses.get(key))
        .flatten()
        .cloned()
        .collect();
    Some(NegativeCycle {
        predicates,
        clauses: clause_ids,
    })
}

/// Tarjan SCC. Recursion depth is bounded by the number of predicates;
/// acceptable at current rule-store scale (documented in the design).
#[allow(clippy::too_many_lines)]
fn tarjan_sccs(
    nodes: &[PredicateKey],
    adjacency: &HashMap<PredicateKey, HashSet<(PredicateKey, Polarity)>>,
) -> Vec<HashSet<PredicateKey>> {
    struct TarjanState {
        index: HashMap<PredicateKey, usize>,
        lowlink: HashMap<PredicateKey, usize>,
        stack: Vec<PredicateKey>,
        on_stack: HashSet<PredicateKey>,
        counter: usize,
        components: Vec<HashSet<PredicateKey>>,
    }

    fn strong_connect(
        node: &PredicateKey,
        adjacency: &HashMap<PredicateKey, HashSet<(PredicateKey, Polarity)>>,
        state: &mut TarjanState,
    ) {
        state.index.insert(node.clone(), state.counter);
        state.lowlink.insert(node.clone(), state.counter);
        state.counter += 1;
        state.stack.push(node.clone());
        state.on_stack.insert(node.clone());
        if let Some(targets) = adjacency.get(node) {
            let mut ordered: Vec<&(PredicateKey, Polarity)> = targets.iter().collect();
            ordered.sort_by(|left, right| {
                (&left.0.name, left.0.arity).cmp(&(&right.0.name, right.0.arity))
            });
            for (target, _) in ordered {
                if !state.index.contains_key(target) {
                    strong_connect(target, adjacency, state);
                    let target_low = state.lowlink[target];
                    state
                        .lowlink
                        .insert(node.clone(), state.lowlink[node].min(target_low));
                } else if state.on_stack.contains(target) {
                    state
                        .lowlink
                        .insert(node.clone(), state.lowlink[node].min(state.index[target]));
                }
            }
        }
        if state.lowlink[node] == state.index[node] {
            let mut component = HashSet::new();
            while let Some(member) = state.stack.pop() {
                state.on_stack.remove(&member);
                let is_root = &member == node;
                component.insert(member);
                if is_root {
                    break;
                }
            }
            state.components.push(component);
        }
    }

    let mut state = TarjanState {
        index: HashMap::new(),
        lowlink: HashMap::new(),
        stack: Vec::new(),
        on_stack: HashSet::new(),
        counter: 0,
        components: Vec::new(),
    };
    let mut ordered_nodes = nodes.to_vec();
    ordered_nodes.sort_by(|left, right| (&left.name, left.arity).cmp(&(&right.name, right.arity)));
    for node in &ordered_nodes {
        if !state.index.contains_key(node) {
            strong_connect(node, adjacency, &mut state);
        }
    }
    state.components
}

/// Strata over the condensation DAG. Tarjan emits each SCC when its root
/// finishes, so dependencies (sinks) appear before their dependents; a
/// forward pass therefore computes dependencies first.
fn component_strata(
    components: &[HashSet<PredicateKey>],
    adjacency: &HashMap<PredicateKey, HashSet<(PredicateKey, Polarity)>>,
) -> HashMap<usize, usize> {
    let component_of: HashMap<PredicateKey, usize> = components
        .iter()
        .enumerate()
        .flat_map(|(index, component)| component.iter().map(move |key| (key.clone(), index)))
        .collect();
    let mut strata = HashMap::new();
    for (index, component) in components.iter().enumerate() {
        let mut stratum = 0;
        for source in component {
            if let Some(targets) = adjacency.get(source) {
                for (target, polarity) in targets {
                    if *polarity == Polarity::Negative {
                        let target_stratum = component_of
                            .get(target)
                            .and_then(|i| strata.get(i))
                            .copied();
                        if let Some(target_stratum) = target_stratum {
                            stratum = stratum.max(target_stratum + 1);
                        }
                    }
                }
            }
        }
        strata.insert(index, stratum);
    }
    strata
}

/// Paired metadata key for a rule record: the rule's own storage key with the
/// `rule:` prefix replaced by `strat:`.
pub fn strat_rule_key(rule_storage_key: &str) -> String {
    rule_storage_key.replacen("rule:", "strat:", 1)
}

/// Run the full-store analysis on existing rules plus a candidate artifact;
/// used by the enforcement point before any write.
pub fn analyze_with_candidate(
    rules: &[CompiledRuleArtifact],
    candidate: &CompiledRuleArtifact,
) -> WamResult<StratificationReport> {
    let mut combined = rules.to_vec();
    combined.push(candidate.clone());
    analyze(&combined)
}

pub(crate) fn strat_error(report: &StratificationReport) -> Option<WamError> {
    if report.is_stratified() {
        None
    } else {
        Some(WamError::NonStratified {
            cycles: report.violations.clone(),
        })
    }
}
