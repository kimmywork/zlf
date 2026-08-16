---
status: in_progress
scope_type: stage
created: 2026-07-15
parent_id: 2026-07-15-01-code-indexing
version: 1
---

# Stage 1 — Tree-sitter Ingestion: Solution Design

## Goal

Zero-config scan-root bootstrap, versioned parser registry, safe discovery, blob store, and incremental syntax-backed symbol/range extraction for Java, C, C++, Python, Rust, JavaScript, TypeScript, Kotlin, Go, Swift.

## Components

| Component | Location (in `zlf-codeindex`) | Responsibility |
|---|---|---|
| Crate scaffold + deps | `Cargo.toml` (tree-sitter + 9 grammar crates + `ignore` + `sha2` + `zstd`/`flate2`) | pinned versions |
| Grammar registry | `src/parse/registry.rs` | language id → adapter; unsupported → clear error |
| Adapters | `src/parse/adapters/{java,c,cpp,python,rust,javascript,typescript,kotlin,go,swift}.rs` | parse + bounded error capture + node-type rule table |
| Discovery | `src/discovery.rs` | repo/worktree boundaries, `.gitignore`, language detection, inventory |
| Blob store | `src/blob.rs` | `code:blob:{sha256}`, zstd, checksum, GC, explicit export |
| Extraction | `src/extract.rs` | Tree-sitter nodes → `CodeSymbol` + ranges (byte/line) |
| Lifecycle | `src/lifecycle.rs` | per-file generation; idempotent re-import; delete supersession |

## Contracts

```rust
pub enum Language { Java, C, Cpp, Python, Rust, JavaScript, TypeScript, Kotlin, Go, Swift }
pub trait Adapter {
    fn language(&self) -> Language;
    fn parse(&self, source: &[u8]) -> Result<Tree, ParseError>; // bounded diagnostics
    fn extract(&self, tree: &Tree, source: &[u8]) -> Vec<CodeSymbol>;
}
pub struct CodeSymbol { pub kind: SymbolKind, pub name: String, pub range: SourceRange, /* enclosing path */ }
pub struct DiscoveryInventory { pub repositories: Vec<RepositoryId>, pub files: Vec<FileRef>, pub warnings: Vec<DiscoveryWarning> }

/// Optional, versioned, provenance-bearing semantic enricher. Missing or
/// failed enrichers degrade to syntax-only indexing.
pub trait Enricher {
    fn capabilities(&self) -> &[&'static str];
    fn tool_identity(&self) -> (&'static str, &'static str); // name, version
    fn enrich(&self, file: &FileRef, source: &[u8]) -> Result<Vec<CodeSymbol>, EnrichError>;
}
```

## Design decisions

- **D1 Blob store**: `code:blob:{sha256}` with zstd compression; file node stores `(blob_id, fingerprint, language, revision)`. Crash-safe publication via a bulk session; GC keeps only referenced blobs.
- **D2 Discovery**: use the `ignore` crate for nested `.gitignore` + standard Git excludes; detect `.git` boundaries; symlink/binary/encoding/oversize policies explicit (`MAX_FILE_BYTES`, binary sniff, UTF-8 with lossy-decode + warning).
- **D3 Extraction**: syntax baseline only — symbol kinds (module/type/function/method/variable/import) + source ranges + enclosing scopes; no cross-file resolution in this stage. Optional enrichers (build/LSP/compiler) add symbols/edges with provenance and are tested to fall back to syntax-only.
- **D4 Idempotence**: re-import of an unchanged fingerprint is a no-op; changed files publish a new file generation atomically; deleted files remove owned records.

## Verification

- Golden parse fixtures per language (a small committed snippet each) assert symbol kinds + ranges.
- `.gitignore`/worktree/submodule fixtures assert discovery.
- Blob dedupe/reopen-checksum/GC/oversize/binary tests.
- Full gates + `cargo test -p zlf-codeindex`.

## Risks

- Grammar version churn → pin exact versions; adapter golden tests.
- Encoding/binary edge cases → explicit policy + fixtures.
