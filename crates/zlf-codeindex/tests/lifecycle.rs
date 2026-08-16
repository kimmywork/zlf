//! Lifecycle: idempotence, changed/deleted convergence, incomplete parses,
//! enrichment fallback, reopen, and generation-safe GC.

use std::collections::HashSet;
use std::path::Path;
use zlf_codeindex::{
    CodeSymbol, EnrichError, Enricher, FileRef, ImportOutcome, IndexLifecycle, Language,
    SourcePosition, SourceRange, SymbolKind,
};

fn file(rel: &str, lang: Option<Language>) -> FileRef {
    FileRef {
        rel_path: Path::new(rel).to_path_buf(),
        language: lang,
        size_bytes: 0,
    }
}

struct FailingEnricher;
impl Enricher for FailingEnricher {
    fn capabilities(&self) -> &[&'static str] {
        &["build"]
    }
    fn tool_identity(&self) -> (&'static str, &'static str) {
        ("test-build", "1.0")
    }
    fn enrich(&self, _file: &FileRef, _source: &[u8]) -> Result<Vec<CodeSymbol>, EnrichError> {
        Err(EnrichError::Unavailable(
            "test-build",
            "no tool".to_string(),
        ))
    }
}

struct ExtraSymbolEnricher;
impl Enricher for ExtraSymbolEnricher {
    fn capabilities(&self) -> &[&'static str] {
        &["deps"]
    }
    fn tool_identity(&self) -> (&'static str, &'static str) {
        ("test-deps", "2.0")
    }
    fn enrich(&self, _file: &FileRef, _source: &[u8]) -> Result<Vec<CodeSymbol>, EnrichError> {
        Ok(vec![CodeSymbol {
            kind: SymbolKind::Import,
            name: "enriched-dep".to_string(),
            range: SourceRange {
                start: SourcePosition {
                    byte: 0,
                    line: 1,
                    column: 1,
                },
                end: SourcePosition {
                    byte: 1,
                    line: 1,
                    column: 2,
                },
            },
            enclosing_scope: None,
        }])
    }
}

#[test]
fn import_is_idempotent() {
    let dir = tempfile::tempdir().unwrap();
    let mut life = IndexLifecycle::open(dir.path()).unwrap();
    let f = file("src/lib.rs", Some(Language::Rust));
    let src = b"fn main() {}\n";

    assert_eq!(
        life.import_file(&f, src, &[]).unwrap(),
        ImportOutcome::Published
    );
    assert_eq!(
        life.import_file(&f, src, &[]).unwrap(),
        ImportOutcome::Unchanged
    );

    let gens = life.file_generations();
    assert_eq!(gens.len(), 1);
    assert_eq!(gens[0].revision, 1);
    assert!(gens[0].complete);
    assert!(gens[0]
        .symbols
        .iter()
        .any(|s| s.kind == SymbolKind::Function && s.name == "main"));
}

#[test]
fn changed_and_deleted_files_converge() {
    let dir = tempfile::tempdir().unwrap();
    let mut life = IndexLifecycle::open(dir.path()).unwrap();
    let f = file("main.py", Some(Language::Python));

    let v1 = b"def old():\n    pass\n";
    assert_eq!(
        life.import_file(&f, v1, &[]).unwrap(),
        ImportOutcome::Published
    );

    let v2 = b"def old():\n    pass\n\ndef new():\n    pass\n";
    assert_eq!(
        life.import_file(&f, v2, &[]).unwrap(),
        ImportOutcome::Published
    );

    let gens = life.file_generations();
    assert_eq!(gens.len(), 1);
    assert_eq!(gens[0].revision, 2);
    assert!(gens[0].symbols.iter().any(|s| s.name == "new"));

    assert_eq!(
        life.delete_file(Path::new("main.py")).unwrap(),
        zlf_codeindex::lifecycle::DeleteOutcome::Removed
    );
    assert!(life.file_generations().is_empty());
}

#[test]
fn incomplete_parse_does_not_publish_complete_generation() {
    let dir = tempfile::tempdir().unwrap();
    let mut life = IndexLifecycle::open(dir.path()).unwrap();
    let f = file("broken.rs", Some(Language::Rust));
    let src = b"fn broken() {\n";

    assert_eq!(
        life.import_file(&f, src, &[]).unwrap(),
        ImportOutcome::Incomplete
    );
    let gens = life.file_generations();
    assert_eq!(gens.len(), 1);
    assert!(!gens[0].complete, "parse error must not mark complete");
    assert!(gens[0].symbols.is_empty());
}

#[test]
fn enrichment_falls_back_to_syntax_only() {
    let dir = tempfile::tempdir().unwrap();
    let mut life = IndexLifecycle::open(dir.path()).unwrap();
    let f = file("main.py", Some(Language::Python));
    let src = b"x = 1\n";

    // Failing enricher must not block publication or label the generation complete.
    assert_eq!(
        life.import_file(&f, src, &[&FailingEnricher]).unwrap(),
        ImportOutcome::Published
    );
    let gens = life.file_generations();
    assert!(gens[0].complete);
    assert!(
        gens[0].enrichment.is_empty(),
        "no provenance for failed enricher"
    );
}

#[test]
fn successful_enricher_records_provenance() {
    let dir = tempfile::tempdir().unwrap();
    let mut life = IndexLifecycle::open(dir.path()).unwrap();
    let f = file("main.py", Some(Language::Python));
    let src = b"x = 1\n";

    life.import_file(&f, src, &[&ExtraSymbolEnricher]).unwrap();
    let gens = life.file_generations();
    assert_eq!(gens[0].enrichment.len(), 1);
    assert_eq!(gens[0].enrichment[0].tool, "test-deps");
    assert!(
        gens[0].symbols.iter().any(|s| s.name == "enriched-dep"),
        "enriched symbol merged"
    );
}

#[test]
fn reopen_loads_generations_and_gc_is_generation_safe() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_path_buf();

    let mut life = IndexLifecycle::open(&root).unwrap();
    let keep = file("keep.rs", Some(Language::Rust));
    let dropped = file("drop.rs", Some(Language::Rust));
    life.import_file(&keep, b"fn keep() {}\n", &[]).unwrap();
    life.import_file(&dropped, b"fn drop() {}\n", &[]).unwrap();
    drop(life);

    // Reopen and converge a deletion, then GC.
    let mut reopened = IndexLifecycle::open(&root).unwrap();
    assert_eq!(
        reopened.file_generations().len(),
        2,
        "reopen loads generations"
    );
    reopened.delete_file(Path::new("drop.rs")).unwrap();

    let before = reopened.live_blob_ids();
    let stats = reopened.gc().unwrap();
    assert_eq!(stats.kept_blobs, before.len());
    assert_eq!(
        stats.removed_blobs, 1,
        "dropped generation's blob collected"
    );

    let kept = reopened.file_generations();
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].rel_path, "keep.rs");
}

#[test]
fn live_blob_ids_and_source_export() {
    let dir = tempfile::tempdir().unwrap();
    let mut life = IndexLifecycle::open(dir.path()).unwrap();
    let f = file("a.py", Some(Language::Python));
    let src = b"x = 1\n";
    life.import_file(&f, src, &[]).unwrap();

    let live: HashSet<String> = life
        .live_blob_ids()
        .into_iter()
        .map(|id| id.hex())
        .collect();
    let gens = life.file_generations();
    assert!(live.contains(&gens[0].blob_id));

    assert_eq!(
        life.read_source(&gens[0]).unwrap(),
        src,
        "explicit source export"
    );
}
