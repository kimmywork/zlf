# Delivery record v1: Stage 2 Canonical code graph

## Outcome

Accepted and delivered.

A `graph` module in `zlf-codeindex` persists language-neutral repository, file,
module, symbol, external, and contract entities plus containment, calls,
references, imports, inheritance/implementation, and contract-link edges with
source provenance and certainty into the existing graph storage, queryable
through ordinary zlf-Prolog label/property/edge shortcuts and a deduplicated
adjacency projection.

## Components

- `src/graph/identity.rs` — stable content-derived IDs: `file`/`module`/
  `symbol` (scope+kind+name+overload discriminator)/`occurrence`/`contract`/
  `external`/`adjacency`. IDs are stable across unchanged re-imports and
  distinguish repositories, languages, scopes, and overloads.
- `src/graph/model.rs` — `Certainty` (`unresolved`..`resolved`), `EdgeKind`
  (contains/defines/references/calls/imports/extends/implements/depends_on/
  links), `CodeEdge`, `CodeNodeRecord`, `FileGraph`, `GraphRevision`.
- `src/graph/occurrence.rs` — per-language call-site rules (Python `call`,
  Java `method_invocation`, others `call_expression`) and inheritance rules
  (Python argument-list bases, Java `superclass`/`interfaces`, JS/TS
  `superclass`); occurrences carry kind, target simple name, range, and the
  extraction rule (node type).
- `src/graph/lower.rs` — lowers stage-1 `FileGeneration` + source into
  `FileGraph`: symbol nodes (with overload indexing), containment edges,
  import edges to external nodes, occurrence edges resolved to same-file
  definitions (`inferred`) or external nodes (`unresolved`), file-owned
  record lists.
- `src/graph/persist/{mod,props}.rs` — `GraphWriter` with idempotent upsert
  (no-op when properties are identical), edge creation guarded by occurrence
  identity, per-file ownership markers (`owned_by_file`) with cascade
  supersession, fingerprint query, certainty upgrades that append provenance
  history (delete+recreate, never dropping prior evidence), rebuildable
  `code_adj` projection (dedup `(source, kind, target)` + occurrence count),
  and orphaned-external GC.
- `src/graph/contract.rs` — versioned `ContractManifest` (JSON) resolving
  shared contract nodes (repo-independent identity) and `specified`
  `code_links` from clients and to implementations across repositories and
  languages, without merging concrete symbol nodes.
- `src/graph/mod.rs` + `src/graph/sync.rs` — `CodeGraph` facade
  (`ingest_file`/`remove_file`/`file_fingerprint`/`rebuild_adjacency`/
  `resolve_contracts`/`sync`) and `sync_repository` convergence
  (added/updated/unchanged/removed, projection rebuild, external GC).

## Evidence (fresh)

- `cargo test -p zlf-codeindex`: 51/51 (3 unit, 4 blob, 5 discovery, 13 golden,
  7 lifecycle, 2 contract, 4 identity, 7 lower, 6 persist).
- `crates/zlf-query/tests/code_graph_prolog.rs` 2/2 — Prolog fixtures: label
  shortcut `code_symbol/1`, edge shortcut `code_calls/2` (deduplicated pair),
  occurrence traceability via `edge_id/4`, property shortcut
  `prop_simple_name/2`, and a bounded `code_adj` traversal `c -> b -> a`.
- Full gates: `cargo fmt --all`; `scripts/check-rust-size.py`;
  `cargo clippy --workspace --all-targets -- -D warnings -W clippy::too_many_lines`;
  `cargo test --workspace` — all exit 0.

## Acceptance mapping

- Stable IDs / repo / language / scope / overload distinction —
  `graph_identity.rs` + `ingest_is_idempotent_and_keeps_ids_stable`.
- Evidence upgrade without deleting provenance history —
  `upgrade_preserves_provenance_history` (history retains `inferred`+
  `tree-sitter` prior evidence; downgrades rejected).
- Contract resolution + versioned mapping manifest across repos/languages,
  no symbol merging — `manifest_links_clients_and_implementations_across_repos`.
- Inferred edges name rule/range/certainty — `inferred_edges_name_rule_range_and_certainty`.
- Occurrences traceable + deduplicated adjacency — `occurrence_traceability_and_dedup_projection` + Prolog `code_adj` traversal.
- File update/delete atomically supersedes owned records —
  `file_update_and_delete_supersede_owned_records`.
- Revision replacement converges to full rebuild — `revision_replacement_converges_to_rebuild`.
- Graph/Prolog fixtures — `code_graph_prolog.rs`.

## Review

Self-review (user instruction: no subagents). Stage design already passed the
parent design review (`../review-feedback-design-v1.md`); findings applied here:
contract identity made repo-independent for cross-repo links, and ownership is
per-file via an `owned_by_file` marker (scan-based supersession; an ownership
index is a scale follow-up).

## Notes and limitations

- Cross-file reference resolution is out of scope: occurrences resolve to
  same-file definitions (`inferred`) or external nodes (`unresolved`), never
  `resolved` without compiler/LSP evidence.
- Signature-based overload identity uses a position-stable overload index
  (same-scope same-name duplicates get distinct IDs); true signature parsing
  is a follow-up.
- Supersession and projection currently scan nodes/edges; a reverse ownership
  index and projection persistence under `code:adj:*` raw keys are scale
  follow-ups for the benchmark stage.
- Orphaned external nodes are removed by `gc_external` during sync.

## Follow-ups (later stages)

- Stage 3 (code-retrieval): BM25 documents over symbols + bounded code query
  APIs and explanations.
- Stage 4 (code-benchmark): scale/mutation/resource evidence over ingestion +
  graph + retrieval.
- Optional: package/module extraction for Java/Kotlin (`package` declarations)
  as a module-scope refinement.
