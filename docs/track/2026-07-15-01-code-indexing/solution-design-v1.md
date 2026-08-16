---
status: in_progress
scope_type: parent
created: 2026-07-15
version: 1
---

# Code Repository Indexing — Solution Design

## Goal and source requirements

Source: parent `requirements-v1.md`, the four stage `requirements-v1.md`, and `research/requirements-discovery-v1.md` (all confirmed). Integrate Tree-sitter so zlf turns repositories into queryable code symbols, lexical documents, and graph relationships, with BM25 + graph traversal as the default and no required vector embedding.

## Design principles

1. **Graph storage is source of truth; every other index is a rebuildable derivative.** Symbols/edges are ordinary graph facts; BM25 and adjacency projections are derived.
2. **One WAM runtime, one textual DSL.** The code-query DSL compiles to a typed bounded `CodeQuery` AST executed by a specialized executor, exposed to WAM as predicates — never a second evaluator.
3. **Content-derived durable identity.** Logical IDs hash canonical inputs; repository revision/source fingerprint/generation version the record without changing the logical ID.
4. **Syntax-first, semantics-optional.** Tree-sitter is always available; enrichers are versioned, provenance-bearing, and degrade to syntax-only.
5. **Bounded everything.** Parsing, extraction, traversal, search, and visualization carry explicit budgets with exhaustion metadata.

## Architecture

New crate `zlf-codeindex` (depends on `zlf-core`, `zlf-storage`, `zlf-index`, `zlf-prolog`); `zlf-query` gains it as a dependency to wire the provider.

```text
scan root
  -> discovery (repo/worktree boundaries, .gitignore, languages)   [codeindex::discovery]
  -> Tree-sitter parse + adapter extraction                          [codeindex::parse, codeindex::adapters]
  -> canonical CodeFact/CodeEdge intermediate                         [codeindex::model]
  -> blob store (content-addressed, compressed)                      [codeindex::blob]
  -> graph lowering (bulk writes through zlf-storage)                [codeindex::lower]
  -> BM25 symbol index (Tantivy, code-symbol analyzer)               [codeindex::bm25]
  -> adjacency projection (deduplicated, rebuildable)                [codeindex::adjacency]
  -> CodeQuery AST + executor + visualization IR                     [codeindex::query, codeindex::viz]
  -> CodeIndexProvider (FactProvider) -> zlf-query composite         [codeindex::provider]
```

## D1. Canonical schema and identity

All code entities are ordinary graph nodes (labels/properties/edges), so `? code_file(...)`, `? code_symbol(...)`, `? code_calls(S, T)` etc. work through existing shortcuts. A `code_*` label namespace distinguishes them from user data.

- **Repository**: `RepositoryId` (first-discovery durable id; git remotes/scan paths are rediscovery aliases stored in `code:repo:alias:`).
- **File**: id = hash(repository_id, repo-relative path); properties: language, fingerprint, blob id, revision.
- **Symbol**: logical id = hash(repository_id, language, module/package/namespace, enclosing symbol path, kind, normalized signature/overload discriminator). `simple_name` / `qualified_name` are indexed attributes; same-simple-name definitions never merge.
- **Contract / external symbol**: separate node kinds for cross-repo/cross-language linkage (OpenAPI ops, protobuf RPCs, GraphQL fields, topics, package coords, exported symbols, shared headers).
- **Occurrence edge**: identity = hash(source id, kind, target id, range); carries source range, metadata, provider/version, certainty.
- Certainty enum: `resolved | specified | declared | inferred | unresolved`.

## D2. Zero-config discovery and blob store

- **Discovery**: walk the scan root; discover repo/worktree boundaries (`.git`), follow nested `.gitignore` + standard Git excludes (via `ignore` crate), enumerate languages/build/dependency/module/contract signals. Output an inspectable inventory (JSON + persisted `code:inventory:` records).
- **Identity**: first discovery mints `RepositoryId`; git remote/path/history are aliases; ambiguous fork/copy → new id + warning.
- **Blob store**: `code:blob:{sha256}` prefix, zstd-compressed source bytes; file nodes reference blob id + fingerprint. Reopen checksum validation, crash-safe publication via bulk session, generation-safe GC, explicit source-inclusive export.

## D3. Grammar registry and adapters

Pinned Tree-sitter crates per language: `tree-sitter`, `tree-sitter-java`, `-c`, `-cpp`, `-python`, `-rust`, `-javascript`, `-typescript`, `-kotlin`, `-go`, `-swift`. Each adapter declares: language id, parse fn, bounded error capture, and a rule table lowering Tree-sitter node types to `CodeSymbol`/`CodeEdge` (containment, definition/reference, call, import, inheritance/implementation, dependency). Adapters are versioned; unsupported languages fail clearly.

## D4. Occurrence edges and adjacency

- Occurrence edges are written as ordinary graph edges (each has its own id + range + provenance). Multiple occurrences may share `(source, kind, target)`.
- A **rebuildable adjacency projection** `code:adj:out:{sym}` / `code:adj:in:{sym}` deduplicates `(source, kind, target)` and stores occurrence count + evidence summary. Reachability/path queries use the projection; source-location queries use occurrence edges.

## D5. Symbol BM25 (Tantivy)

- New analyzer `code_symbol`: identifier-boundary subtokenization (CamelCase, acronym transitions, snake_case, kebab_case, letter/digit boundaries). `ServiceDispatcher` → `service`, `dispatcher`; a `Dispatcher` query retrieves it. No char ngram / suffix / typo / fuzzy.
- Symbol document schema: `name` (complete normalized), `qualified_name`, `kind`, `signature`/`type`, `doc` (lower weight). Reuses zlf-index profile/coordinator generation machinery; BM25 is a derivative index over the persisted symbol facts.

## D6. CodeQuery AST and executor

```rust
enum CodeQuery {
  Search { query, top_k, filters, candidate_budget },
  Callers { symbol, depth, visited_budget },
  Callees { symbol, depth, visited_budget },
  Path { from, to, top_n, edge_budget, timeout },
  Cycle { symbol, ... },
  Expand { candidates, edge_kinds, depth, ... },
}
```

- zlf-Prolog predicates `code_search`, `code_callers`, `code_callees`, `code_path`, `code_cycle` and JSON/HTTP requests compile to the **same** AST.
- A bounded executor walks the adjacency projection with finite depth/visited-symbol/traversed-edge/path-count/timeout budgets; exhaustion/truncation is explicit in results.
- The `CodeIndexProvider` exposes results to WAM; the WAM composes them with ordinary facts/rules/proof/tabling, but never performs million-symbol traversal itself.
- Watermark/generation identity tags results; disable-vector requests return the shared typed index-unavailable error.

## D7. Visualization IR and renderers

A shared bounded `VisIr` (nodes/edges with provenance/certainty + budgets) feeds `mermaid` and `plantuml` renderers for call graphs, class/type relations, static sequence diagrams along selected paths, and per-language CFG flowcharts. Static/approximate labels and truncation metadata are mandatory. Runtime-trace enrichment is out of scope.

## D8. Invalidation and lifecycle

- Incremental update/delete supersedes file-owned symbols/edges atomically (bulk session per file generation); adjacency + BM25 regenerate for the affected generation.
- Full rebuild and incremental converge to the same logical index (benchmark-verified).
- Reuses the existing generation/coordinator + tabling invalidation paths.

## D9. Phased implementation plan

Dependency order is strict: `treesitter-ingestion → code-graph → code-retrieval → code-benchmark`.

1. **Stage 1 (treesitter-ingestion)**: crate scaffold, grammar registry + adapters, discovery, blob store, symbol/range extraction, incremental file lifecycle, idempotent re-import. Oracle: golden parse fixtures + `.gitignore` fixtures + blob GC/reopen.
2. **Stage 2 (code-graph)**: canonical entity/edge schema, occurrence write path, adjacency projection, provenance/certainty, revision replacement. Oracle: definition/reference/import/call fixtures vs source ranges.
3. **Stage 3 (code-retrieval)**: `code_symbol` Tantivy analyzer + symbol BM25, `CodeQuery` AST + executor + provider + zlf-Prolog predicates, visualization IR + renderers. Oracle: symbol lookup/subtoken/ranking + caller/callee/path/cycle + Mermaid/PlantUML fixtures.
4. **Stage 4 (code-benchmark)**: frozen public/generated repositories, correctness oracles, 1K/10K/100K-file → 1M-symbol/3M-edge scale + mutation + resource reports.

## D10. Verification matrix

| Scale | Files | Symbols | Edges | Evidence |
|---|---|---|---|---|
| smoke | 1K | ~10K | ~30K | correctness fixtures only |
| mid | 10K | ~100K | ~300K | latency + RSS + correctness |
| target | 100K | 1M | 3M | full report (parse/index/query time, RSS, disk, stale count) |

## Risks and rollback

- Grammar/version proliferation → pinned versions + adapter golden fixtures.
- Ambiguous references without a compiler → certainty labels (`inferred`), never `resolved`.
- Generated-source scale → `.gitignore` exclusion + explicit oversize limits.
- Rollback: `zlf-codeindex` is a new, self-contained crate; removing it and the provider wiring restores prior behavior.
