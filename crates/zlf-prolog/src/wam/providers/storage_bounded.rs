use crate::parser::Term;

use super::error::WamResult;
use super::storage_provider::{
    edge_properties, edge_property_shortcut_term, node_properties, node_property_shortcut_term,
    provider_error, StorageFactProvider,
};

impl StorageFactProvider<'_> {
    pub(crate) fn bounded_property_facts(&self, limit: usize) -> WamResult<(Vec<Term>, bool)> {
        let (nodes, node_exceeded) = self
            .storage
            .get_all_nodes_bounded(limit)
            .map_err(provider_error)?;
        let mut facts: Vec<Term> = nodes.into_iter().flat_map(node_properties).collect();
        if node_exceeded {
            return Ok((facts, true));
        }
        let (edges, edge_exceeded) = self
            .storage
            .get_all_edges_bounded(limit.saturating_sub(facts.len()))
            .map_err(provider_error)?;
        facts.extend(edges.into_iter().flat_map(edge_properties));
        Ok((facts, edge_exceeded))
    }

    pub(crate) fn bounded_property_shortcut_facts(
        &self,
        name: &str,
        limit: usize,
    ) -> WamResult<(Vec<Term>, bool)> {
        let key = name.trim_start_matches("prop_");
        let (nodes, node_exceeded) = self
            .storage
            .get_all_nodes_bounded(limit)
            .map_err(provider_error)?;
        let mut facts: Vec<Term> = nodes
            .into_iter()
            .filter_map(|node| node_property_shortcut_term(key, node))
            .collect();
        if node_exceeded {
            return Ok((facts, true));
        }
        let (edges, edge_exceeded) = self
            .storage
            .get_all_edges_bounded(limit.saturating_sub(facts.len()))
            .map_err(provider_error)?;
        facts.extend(
            edges
                .into_iter()
                .filter_map(|edge| edge_property_shortcut_term(key, edge)),
        );
        Ok((facts, edge_exceeded))
    }
}
