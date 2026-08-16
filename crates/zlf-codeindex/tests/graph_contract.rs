//! Contract resolution: versioned manual mapping manifests link clients and
//! implementations across repositories and languages without merging concrete
//! symbol nodes.

use std::path::Path;
use zlf_codeindex::graph::contract::{ContractManifest, ContractMapping};
use zlf_codeindex::{CodeGraph, FileRef, IndexLifecycle, Language};

fn import(graph: &CodeGraph, repo: &str, life: &mut IndexLifecycle, rel: &str, src: &str) {
    let f = FileRef {
        rel_path: Path::new(rel).to_path_buf(),
        language: Some(Language::Python),
        size_bytes: 0,
    };
    life.import_file(&f, src.as_bytes(), &[]).unwrap();
    graph.sync(repo, life).unwrap();
}

#[allow(clippy::too_many_lines)]
#[test]
fn manifest_links_clients_and_implementations_across_repos() {
    let dir = tempfile::tempdir().unwrap();
    let graph = CodeGraph::open(dir.path()).unwrap();
    // Client and implementation each use their own lifecycle root so one
    // repository's revision never includes the other repository's files.
    let mut life_a = IndexLifecycle::open(dir.path().join("indexA")).unwrap();
    let mut life_b = IndexLifecycle::open(dir.path().join("indexB")).unwrap();
    import(
        &graph,
        "repoA",
        &mut life_a,
        "client.py",
        "def api_call():\n    pass\n",
    );
    let f = FileRef {
        rel_path: Path::new("server.rs").to_path_buf(),
        language: Some(Language::Rust),
        size_bytes: 0,
    };
    life_b.import_file(&f, b"fn handle() {}\n", &[]).unwrap();
    graph.sync("repoB", &life_b).unwrap();

    let manifest = ContractManifest {
        version: "1".to_string(),
        mappings: vec![ContractMapping {
            contract: "acme-api".to_string(),
            kind: "http-op".to_string(),
            clients: vec!["api_call".to_string()],
            implementations: vec!["handle".to_string()],
        }],
    };
    let stats = graph.resolve_contracts(&manifest).unwrap();
    assert_eq!(stats.contracts, 1);
    assert_eq!(stats.links, 2, "client link + implementation link");

    // One shared contract node, two distinct concrete symbols.
    let contracts = graph.storage().get_nodes_by_label("code_contract").unwrap();
    assert_eq!(contracts.len(), 1);
    let cid = contracts[0].id.clone();
    assert_eq!(
        contracts[0].get_property("name").unwrap().as_string(),
        Some("acme-api")
    );
    assert_eq!(
        contracts[0]
            .get_property("manifest_version")
            .unwrap()
            .as_string(),
        Some("1")
    );

    let syms = graph.storage().get_nodes_by_label("code_symbol").unwrap();
    assert_eq!(
        syms.len(),
        2,
        "client and implementation stay separate nodes"
    );
    assert_ne!(syms[0].id, syms[1].id, "no merging of concrete symbols");

    let links = graph.storage().get_edges_by_type("code_links").unwrap();
    assert_eq!(links.len(), 2);
    assert!(
        links.iter().any(|e| e.target == cid),
        "client links to the contract"
    );
    assert!(
        links.iter().any(|e| e.source == cid),
        "contract links to the implementation"
    );
    for link in &links {
        assert_eq!(
            link.get_property("certainty").unwrap().as_string(),
            Some("specified")
        );
        assert_eq!(
            link.get_property("provider").unwrap().as_string(),
            Some("mapping-manifest")
        );
    }
}

#[test]
fn unknown_references_are_skipped() {
    let dir = tempfile::tempdir().unwrap();
    let graph = CodeGraph::open(dir.path()).unwrap();
    let mut life = IndexLifecycle::open(dir.path()).unwrap();
    import(
        &graph,
        "repo",
        &mut life,
        "main.py",
        "def present():\n    pass\n",
    );

    let manifest = ContractManifest {
        version: "1".to_string(),
        mappings: vec![ContractMapping {
            contract: "api".to_string(),
            kind: "rpc".to_string(),
            clients: vec!["missing".to_string()],
            implementations: vec!["present".to_string()],
        }],
    };
    let stats = graph.resolve_contracts(&manifest).unwrap();
    assert_eq!(stats.contracts, 1);
    assert_eq!(stats.links, 1, "missing client reference skipped");
}
