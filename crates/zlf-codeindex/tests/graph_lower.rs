//! Lowering fixtures: containment, calls, imports, inheritance, and
//! occurrence/edge properties.

use zlf_codeindex::graph::lower::lower_file;
use zlf_codeindex::graph::model::{Certainty, EdgeKind};
use zlf_codeindex::parse::registry::{extract, parse};
use zlf_codeindex::{FileGeneration, Language, SymbolKind};

fn generation(rel: &str, lang: Language, src: &str) -> FileGeneration {
    let tree = parse(lang, src.as_bytes()).unwrap();
    let symbols = extract(lang, &tree, src.as_bytes());
    FileGeneration {
        rel_path: rel.to_string(),
        language: Some(lang),
        blob_id: "blob".to_string(),
        fingerprint: "fp".to_string(),
        revision: 1,
        complete: true,
        symbols,
        enrichment: Vec::new(),
    }
}

fn symbol_id_by_name<'a>(graph: &'a zlf_codeindex::graph::model::FileGraph, name: &str) -> &'a str {
    graph
        .symbols
        .iter()
        .find(|s| s.simple_name == name)
        .unwrap_or_else(|| panic!("symbol {name} not found"))
        .id
        .as_str()
}

fn edges(
    graph: &zlf_codeindex::graph::model::FileGraph,
    kind: EdgeKind,
) -> Vec<&zlf_codeindex::graph::model::CodeEdge> {
    graph.edges.iter().filter(|e| e.kind == kind).collect()
}

#[allow(clippy::too_many_lines)]
#[test]
fn python_calls_and_containment() {
    let src = "def greet(name):\n    return name\n\ndef main():\n    greet(\"x\")\n";
    let graph = lower_file(
        "repo",
        &generation("main.py", Language::Python, src),
        src.as_bytes(),
    );

    assert_eq!(graph.symbols.len(), 2, "greet + main definitions");
    let greet = symbol_id_by_name(&graph, "greet");
    let main = symbol_id_by_name(&graph, "main");

    let contains = edges(&graph, EdgeKind::Contains);
    assert_eq!(
        contains.len(),
        2,
        "both symbols contained in the file module"
    );
    assert!(
        contains.iter().all(|e| e.source == graph.module_id),
        "top-level symbols attach to the file module"
    );

    let calls = edges(&graph, EdgeKind::Calls);
    assert_eq!(calls.len(), 1, "one call site");
    let call = &calls[0];
    assert_eq!(call.source, main);
    assert_eq!(
        call.target, greet,
        "same-file call resolved to local definition"
    );
    assert_eq!(call.certainty, Certainty::Inferred);
    assert_eq!(call.extraction_rule.as_deref(), Some("call"));
    assert_eq!(call.provider, "tree-sitter");
    let range = call
        .range
        .expect("occurrence edge carries its source range");
    assert!(range.byte_len() > 0);
}

#[test]
fn python_inheritance() {
    let src = "class Animal:\n    pass\n\nclass Dog(Animal):\n    pass\n";
    let graph = lower_file(
        "repo",
        &generation("animals.py", Language::Python, src),
        src.as_bytes(),
    );

    let animal = symbol_id_by_name(&graph, "Animal");
    let dog = symbol_id_by_name(&graph, "Dog");
    let extends = edges(&graph, EdgeKind::Extends);
    assert_eq!(extends.len(), 1);
    assert_eq!(extends[0].source, dog);
    assert_eq!(extends[0].target, animal);
    assert_eq!(extends[0].certainty, Certainty::Inferred);
    assert_eq!(
        extends[0].extraction_rule.as_deref(),
        Some("class_definition")
    );
}

#[allow(clippy::too_many_lines)]
#[test]
fn java_calls_from_methods() {
    let src = "class Calc {\n    int add(int a, int b) { return a + b; }\n    void run() { add(1, 2); }\n}\n";
    let graph = lower_file(
        "repo",
        &generation("Calc.java", Language::Java, src),
        src.as_bytes(),
    );

    assert_eq!(graph.symbols.len(), 3, "Calc + add + run");
    let add = symbol_id_by_name(&graph, "add");
    let run = symbol_id_by_name(&graph, "run");

    let calls = edges(&graph, EdgeKind::Calls);
    assert_eq!(calls.len(), 1);
    assert_eq!(
        calls[0].source, run,
        "call attributed to the enclosing method"
    );
    assert_eq!(calls[0].target, add);
    assert_eq!(
        calls[0].extraction_rule.as_deref(),
        Some("method_invocation")
    );

    let contains = edges(&graph, EdgeKind::Contains);
    let calc = symbol_id_by_name(&graph, "Calc");
    assert!(
        contains.iter().any(|e| e.source == calc && e.target == add),
        "methods contained in their class"
    );
    assert!(
        contains
            .iter()
            .any(|e| e.source == graph.module_id && e.target == calc),
        "class contained in the file module"
    );
}

#[test]
fn rust_imports_and_calls() {
    let src = "use std::collections::HashMap;\n\nfn helper() {}\n\nfn main() {\n    helper();\n}\n";
    let graph = lower_file(
        "repo",
        &generation("lib.rs", Language::Rust, src),
        src.as_bytes(),
    );

    let imports = edges(&graph, EdgeKind::Imports);
    assert_eq!(imports.len(), 1);
    assert_eq!(imports[0].source, graph.module_id);
    assert_eq!(
        imports[0].certainty,
        Certainty::Unresolved,
        "external import unresolved"
    );
    assert!(imports[0].target.starts_with("code:external:"));

    let helper = symbol_id_by_name(&graph, "helper");
    let main = symbol_id_by_name(&graph, "main");
    let calls = edges(&graph, EdgeKind::Calls);
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].source, main);
    assert_eq!(calls[0].target, helper);
}

#[test]
fn unresolved_calls_target_external_nodes() {
    let src = "def main():\n    external_function()\n";
    let graph = lower_file(
        "repo",
        &generation("main.py", Language::Python, src),
        src.as_bytes(),
    );

    let calls = edges(&graph, EdgeKind::Calls);
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].certainty, Certainty::Unresolved);
    assert!(calls[0].target.starts_with("code:external:"));
    assert!(
        graph.external_nodes.iter().any(|n| n.id == calls[0].target),
        "external node listed for unresolved target"
    );
    assert!(graph.external_nodes.iter().any(|n| n
        .properties
        .iter()
        .any(|(k, v)| k == "name" && v == "external_function")));
}

#[test]
fn no_language_degrades_to_file_and_module_only() {
    let mut gen = generation("README.md", Language::Python, "hello\n");
    gen.language = None;
    gen.symbols.clear();
    let graph = lower_file("repo", &gen, b"hello\n");
    assert!(graph.symbols.is_empty());
    assert!(graph.edges.is_empty());
    assert_eq!(graph.file.rel_path, "README.md");
}

#[test]
fn distinct_symbol_kinds_are_extracted() {
    let src = "import os\n\nclass A:\n    pass\n\nclass B:\n    def m(self):\n        pass\n";
    let graph = lower_file(
        "repo",
        &generation("a.py", Language::Python, src),
        src.as_bytes(),
    );
    let kinds: Vec<SymbolKind> = graph.symbols.iter().map(|s| s.kind).collect();
    assert!(kinds.contains(&SymbolKind::Type));
    // Python methods are `function_definition` nodes -> Function kind, with
    // the class recorded as their enclosing scope.
    let m = graph.symbols.iter().find(|s| s.simple_name == "m").unwrap();
    assert_eq!(m.kind, SymbolKind::Function);
    assert_eq!(m.enclosing_scope.as_deref(), Some("B"));
    assert!(
        !graph.symbols.iter().any(|s| s.kind == SymbolKind::Import),
        "imports are edges, not nodes"
    );
}
