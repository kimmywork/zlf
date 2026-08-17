//! Lower stage-1 generations and occurrences into canonical graph records.

use crate::graph::identity;
use crate::graph::model::{
    Certainty, CodeEdge, CodeNodeRecord, EdgeKind, FileGraph, FileRecord, SymbolRecord,
};
use crate::graph::occurrence::Occurrence;
use crate::lifecycle::FileGeneration;
use crate::symbol::{CodeSymbol, SymbolKind};

pub const PROVIDER: &str = "tree-sitter";
pub const PROVIDER_VERSION: &str = "0.1";

/// Lower one file generation (with its source) into a canonical `FileGraph`.
pub fn lower_file(repo_id: &str, generation: &FileGeneration, source: &[u8]) -> FileGraph {
    let file_id = identity::file_id(repo_id, &generation.rel_path);
    let module_id = identity::module_id(repo_id, &generation.rel_path);
    let file = file_record(repo_id, generation, file_id.clone());

    let symbols = build_symbols(repo_id, &generation.rel_path, &file_id, &generation.symbols);
    let occurrences = generation
        .language
        .map(|lang| crate::graph::occurrence::extract_occurrences(lang, source))
        .unwrap_or_default();
    let edges = collect_edges(
        repo_id,
        &module_id,
        &file_id,
        &symbols,
        &generation.symbols,
        &occurrences,
    );
    let external_nodes = build_externals(repo_id, &generation.symbols, &occurrences, &symbols);
    let owns_nodes = owned_nodes(&file_id, &module_id, &symbols);
    let owns_edges = edges.iter().map(|e| e.id.clone()).collect();

    FileGraph {
        file,
        module_id,
        symbols,
        edges,
        external_nodes,
        owns_nodes,
        owns_edges,
    }
}

fn file_record(repo_id: &str, generation: &FileGeneration, id: String) -> FileRecord {
    FileRecord {
        id,
        repo_id: repo_id.to_string(),
        rel_path: generation.rel_path.clone(),
        language: generation.language,
        fingerprint: generation.fingerprint.clone(),
        revision: generation.revision,
    }
}

fn collect_edges(
    repo_id: &str,
    module_id: &str,
    file_id: &str,
    symbols: &[SymbolRecord],
    imports: &[CodeSymbol],
    occurrences: &[Occurrence],
) -> Vec<CodeEdge> {
    let mut edges = Vec::new();
    edges.extend(contains_edges(module_id, file_id, symbols));
    edges.extend(import_edges(repo_id, module_id, file_id, imports));
    edges.extend(occurrence_edges(
        repo_id,
        module_id,
        file_id,
        symbols,
        occurrences,
    ));
    edges
}

fn build_symbols(
    repo_id: &str,
    module_scope: &str,
    file_id: &str,
    all_symbols: &[CodeSymbol],
) -> Vec<SymbolRecord> {
    let mut indexed = Vec::new();
    let mut counts: std::collections::HashMap<(String, String, String), u32> =
        std::collections::HashMap::new();
    for sym in all_symbols.iter().filter(|s| s.kind != SymbolKind::Import) {
        let scope = sym.enclosing_scope.clone().unwrap_or_default();
        let key = (scope.clone(), sym.kind.name().to_string(), sym.name.clone());
        let idx = counts.entry(key).or_insert(0);
        indexed.push(symbol_record(
            repo_id,
            module_scope,
            file_id,
            sym,
            &scope,
            *idx,
        ));
        *idx += 1;
    }
    indexed
}

fn symbol_record(
    repo_id: &str,
    module_scope: &str,
    file_id: &str,
    sym: &CodeSymbol,
    scope: &str,
    idx: u32,
) -> SymbolRecord {
    let discriminator = if idx > 0 {
        idx.to_string()
    } else {
        String::new()
    };
    SymbolRecord {
        id: identity::symbol_id(
            repo_id,
            module_scope,
            scope,
            sym.kind.name(),
            &sym.name,
            &discriminator,
        ),
        kind: sym.kind,
        simple_name: sym.name.clone(),
        qualified_name: qualify(scope, &sym.name),
        signature: String::new(),
        range: sym.range,
        enclosing_scope: sym.enclosing_scope.clone(),
        file_id: file_id.to_string(),
        overload_index: idx,
    }
}

fn qualify(scope: &str, name: &str) -> String {
    if scope.is_empty() {
        name.to_string()
    } else {
        format!("{scope}::{name}")
    }
}

fn contains_edges(module_id: &str, file_id: &str, symbols: &[SymbolRecord]) -> Vec<CodeEdge> {
    let mut edges = Vec::new();
    for sym in symbols {
        let parent = resolve_parent(module_id, sym, symbols);
        edges.push(CodeEdge {
            id: identity::occurrence_id(parent, "contains", &sym.id, None),
            kind: EdgeKind::Contains,
            source: parent.to_string(),
            target: sym.id.clone(),
            range: Some(sym.range),
            certainty: Certainty::Declared,
            provider: PROVIDER.to_string(),
            provider_version: PROVIDER_VERSION.to_string(),
            extraction_rule: Some("definition".to_string()),
            history: Vec::new(),
            owner: file_id.to_string(),
        });
    }
    edges
}

fn resolve_parent<'a>(
    module_id: &'a str,
    sym: &SymbolRecord,
    symbols: &'a [SymbolRecord],
) -> &'a str {
    match &sym.enclosing_scope {
        Some(name) if !name.is_empty() => symbols
            .iter()
            .find(|s| &s.simple_name == name)
            .map(|s| s.id.as_str())
            .unwrap_or(module_id),
        _ => module_id,
    }
}

fn import_edges(
    repo_id: &str,
    module_id: &str,
    file_id: &str,
    all_symbols: &[CodeSymbol],
) -> Vec<CodeEdge> {
    let mut edges = Vec::new();
    for sym in all_symbols.iter().filter(|s| s.kind == SymbolKind::Import) {
        let target = identity::external_id(repo_id, &sym.name);
        edges.push(CodeEdge {
            id: identity::occurrence_id(module_id, "imports", &target, Some(&sym.range)),
            kind: EdgeKind::Imports,
            source: module_id.to_string(),
            target,
            range: Some(sym.range),
            certainty: Certainty::Unresolved,
            provider: PROVIDER.to_string(),
            provider_version: PROVIDER_VERSION.to_string(),
            extraction_rule: Some("import".to_string()),
            history: Vec::new(),
            owner: file_id.to_string(),
        });
    }
    edges
}

fn occurrence_edges(
    repo_id: &str,
    module_id: &str,
    file_id: &str,
    symbols: &[SymbolRecord],
    occurrences: &[Occurrence],
) -> Vec<CodeEdge> {
    let mut edges = Vec::new();
    for occ in occurrences {
        let source = enclosing_symbol(occ.range.start.byte, symbols)
            .map(|s| s.id.as_str())
            .unwrap_or(module_id);
        let (target, certainty) = match symbols.iter().find(|s| s.simple_name == occ.name) {
            Some(s) => (s.id.clone(), Certainty::Inferred),
            None => (
                identity::external_id(repo_id, &occ.name),
                Certainty::Unresolved,
            ),
        };
        edges.push(CodeEdge {
            id: identity::occurrence_id(source, occ.kind.as_str(), &target, Some(&occ.range)),
            kind: occ.kind,
            source: source.to_string(),
            target,
            range: Some(occ.range),
            certainty,
            provider: PROVIDER.to_string(),
            provider_version: PROVIDER_VERSION.to_string(),
            extraction_rule: Some(occ.extraction_rule.clone()),
            history: Vec::new(),
            owner: file_id.to_string(),
        });
    }
    edges
}

fn enclosing_symbol(byte: usize, symbols: &[SymbolRecord]) -> Option<&SymbolRecord> {
    symbols
        .iter()
        .filter(|s| s.range.start.byte <= byte && byte < s.range.end.byte)
        .min_by_key(|s| s.range.byte_len())
}

fn build_externals(
    repo_id: &str,
    all_symbols: &[CodeSymbol],
    occurrences: &[Occurrence],
    resolved: &[SymbolRecord],
) -> Vec<CodeNodeRecord> {
    let mut seen = std::collections::BTreeSet::new();
    let mut nodes = Vec::new();
    // Imports always produce external targets...
    for name in all_symbols
        .iter()
        .filter(|s| s.kind == SymbolKind::Import)
        .map(|s| &s.name)
    {
        if seen.insert(name.clone()) {
            nodes.push(external_node(repo_id, name));
        }
    }
    // ...but occurrence targets resolved to local definitions must not.
    for occ in occurrences {
        if resolved.iter().any(|s| s.simple_name == occ.name) {
            continue;
        }
        if seen.insert(occ.name.clone()) {
            nodes.push(external_node(repo_id, &occ.name));
        }
    }
    nodes
}

fn external_node(repo_id: &str, name: &str) -> CodeNodeRecord {
    CodeNodeRecord::new(
        identity::external_id(repo_id, name),
        vec![crate::graph::model::LABEL_EXTERNAL.to_string()],
    )
    .with("name", name)
}

fn owned_nodes(file_id: &str, module_id: &str, symbols: &[SymbolRecord]) -> Vec<String> {
    let mut nodes = vec![file_id.to_string(), module_id.to_string()];
    nodes.extend(symbols.iter().map(|s| s.id.clone()));
    nodes
}
