# Delivery record v1: Stage 1 Tree-sitter ingestion

## Outcome

Accepted and delivered.

The new `zlf-codeindex` crate (a workspace member) delivers zero-configuration
scan-root bootstrap, a versioned ten-language parser registry, safe discovery
(nested `.gitignore`/standard Git excludes, nested-repository boundaries, and
explicit binary/oversize/symlink/encoding policies), a content-addressed
zstd-compressed blob store with reopen checksum validation and generation-safe
garbage collection, and an incremental per-file generation lifecycle
(idempotent re-import, changed/deleted convergence, incomplete-parse handling,
and optional provenance-bearing enrichers with syntax-only fallback).

## Components

- `crates/zlf-codeindex/` — new crate. Deps: `tree-sitter` 0.25, ten pinned
  grammar crates (Java, C, C++, Python, Rust, JavaScript, TypeScript, Kotlin,
  Go, Swift), `ignore`, `sha2`, `zstd`, `serde`/`serde_json`, `thiserror`.
  Kotlin is pinned to git rev `1852ea17` (0.4.0, unpublished on crates.io) and
  shares `tree-sitter-language` 0.1 with the other grammars.
- `src/language.rs`, `src/symbol.rs`, `src/enricher.rs`, `src/blob.rs`,
  `src/extract.rs`, `src/discovery/{mod,inspect,identity}.rs`,
  `src/parse/{mod,registry,error}.rs`, `src/parse/adapters/*` (ten adapters),
  `src/lifecycle/{mod,state}.rs`.
- `tests/{golden,discovery,blob,lifecycle}.rs`.

## Evidence (fresh)

- `cargo test -p zlf-codeindex`: 32/32 — 3 unit, 4 blob, 5 discovery, 13 golden
  (a golden fixture per language plus range and bounded-diagnostic assertions),
  7 lifecycle.
- Full gates: `cargo fmt --all`; `scripts/check-rust-size.py`;
  `cargo clippy --workspace --all-targets -- -D warnings -W clippy::too_many_lines`;
  `cargo test --workspace` — all exit 0.

## Review

Design self-reviewed (user instruction: no subagents); see
`../../review-feedback-design-v1.md` (F1 added the `Enricher` interface, F5
corrected the language count to ten).

## Notes and limitations

- `clippy.toml` sets `too-many-lines-threshold = 30`, forcing fine-grained
  splits: `discovery` → `mod`/`inspect`/`identity`, `lifecycle` → `mod`/`state`.
- The Kotlin grammar is a git dependency; the initial fetch required
  `CARGO_NET_GIT_FETCH_WITH_CLI=true` (libgit2 timed out). Recorded here for
  reproducibility; the resolved rev is pinned in `Cargo.toml`.
- Blob/generation persistence uses per-file JSON published atomically
  (temp + rename). Bulk-session batching and graph-store integration are
  deferred to stage 2.

## Follow-ups (later stages)

- Stage 2 (code-graph) consumes `CodeSymbol`/`SourceRange`/blob ids into the
  canonical code entity/edge schema.
- Stage 3 (code-retrieval) builds BM25 documents over these symbols.
- Stage 4 (code-benchmark) runs scale/mutation evidence over this lifecycle.
