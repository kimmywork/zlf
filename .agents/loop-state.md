# Loop State: zlf

**Updated:** 2026-07-15
**Autonomy:** full
**Current phase:** build (code-indexing — stages 1–2 delivered)

## Active Track

`docs/track/2026-07-15-01-code-indexing/` — parent track, status `in_progress`. Requirements (parent + 4 stages) and solution design (parent + 4 stages) are complete and design-reviewed. Stages 1 (Tree-sitter ingestion) and 2 (canonical code graph) are delivered; next is stage 3 (code-retrieval), then stage 4 (benchmark).

Goal: integrate Tree-sitter so zlf turns repositories into queryable code symbols, lexical documents, and graph relationships — BM25 + graph traversal by default, no vector embedding required.

Primary source:

- `docs/track/2026-07-15-01-code-indexing/requirements-v1.md` (parent), `scope-map.md`, `research/requirements-discovery-v1.md`, the four stage `requirements-v1.md` docs, parent/stage `solution-design-v1.md`, `review-feedback-design-v1.md`.

## Stage status

| Stage | Status |
|---|---|
| `2026-07-15-01-treesitter-ingestion` | done — `zlf-codeindex` crate (10-language registry, discovery, blob store, extraction, lifecycle) |
| `2026-07-15-02-code-graph` | done — graph module: stable IDs, occurrence extraction, lowering, persist (upsert/supersede/projection/upgrade), contracts, Prolog fixtures |
| `2026-07-15-03-code-retrieval` | pending — BM25 + bounded graph/Prolog retrieval |
| `2026-07-15-04-code-benchmark` | pending — correctness/mutation/scale/resource/query evidence |

## Paused Track

`docs/track/2026-07-10-02-roadmap-stage9/` — delivered S0, S1, S2, S3, S4a. Remaining: S4b (delete support), S5–S11 (optional modules; detailed design + necessity analysis in `research/s5-s11-design-and-necessity.md`). Resume on user request.

## Delivered Baseline (relevant)

- `2026-07-15-03-general-fact-store` — durable P/3+ FactStore (content-addressed identity, routing).
- `zlf-kernel-enhancements` — Stages 0–8 (proof, positive tabling, persisted selective invalidation, bound pushdown, mode-aware plans, ISO builtins).
- `2026-07-10-01-ncbi-taxonomy-scale` — bulk pipeline, tabling scale, stress suite.
- `2026-07-10-02-roadmap-stage9` S0–S4a — capabilities, corpora + stress harness, stratified/tabled negation, mode declarations + bounded iteration, insert-delta table maintenance.
- `2026-07-15-01-code-indexing` stages 1–2 — Tree-sitter ingestion + canonical code graph (delivery records in each stage dir).

## Next Action

Implement stage 3 `2026-07-15-03-code-retrieval`: BM25 symbol documents (Tantivy `code_symbol` analyzer, `code_*` namespace), bounded code query APIs (top-k/candidate/depth limits, deterministic ordering), and graph/Prolog composition; self-review and stage-3 delivery record.
