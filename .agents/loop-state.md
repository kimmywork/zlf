# Loop State: zlf

**Updated:** 2026-07-15
**Autonomy:** full
**Current phase:** build (code-indexing — stage 1 delivered)

## Active Track

`docs/track/2026-07-15-01-code-indexing/` — parent track, status `in_progress`. Requirements (parent + 4 stages) and solution design (parent + 4 stages) are complete and design-reviewed. Stage 1 (Tree-sitter ingestion) is delivered; next is stage 2 (code-graph), then stage 3 (retrieval) and stage 4 (benchmark).

Goal: integrate Tree-sitter so zlf turns repositories into queryable code symbols, lexical documents, and graph relationships — BM25 + graph traversal by default, no vector embedding required.

Primary source:

- `docs/track/2026-07-15-01-code-indexing/requirements-v1.md` (parent), `scope-map.md`, `research/requirements-discovery-v1.md`, the four stage `requirements-v1.md` docs, parent/stage `solution-design-v1.md`, and `review-feedback-design-v1.md`.

## Stage status

| Stage | Status |
|---|---|
| `2026-07-15-01-treesitter-ingestion` | done — `zlf-codeindex` crate (10-language registry, discovery, blob store, extraction, lifecycle); delivery record `2026-07-15-01-treesitter-ingestion/delivery-record-v1.md` |
| `2026-07-15-02-code-graph` | pending — canonical code entity/edge schema over `CodeSymbol`/`SourceRange`/blob ids |
| `2026-07-15-03-code-retrieval` | pending — BM25 + bounded graph/Prolog retrieval |
| `2026-07-15-04-code-benchmark` | pending — correctness/mutation/scale/resource/query evidence |

## Paused Track

`docs/track/2026-07-10-02-roadmap-stage9/` — delivered S0, S1, S2, S3, S4a. Remaining: S4b (delete support), S5–S11 (optional modules; detailed design + necessity analysis in `research/s5-s11-design-and-necessity.md`). Resume on user request.

## Delivered Baseline (relevant)

- `2026-07-15-03-general-fact-store` — durable P/3+ FactStore (content-addressed identity, routing).
- `zlf-kernel-enhancements` — Stages 0–8 (proof, positive tabling, persisted selective invalidation, bound pushdown, mode-aware plans, ISO builtins).
- `2026-07-10-01-ncbi-taxonomy-scale` — bulk pipeline, tabling scale, stress suite.
- `2026-07-10-02-roadmap-stage9` S0–S4a — capabilities, corpora + stress harness, stratified/tabled negation, mode declarations + bounded iteration, insert-delta table maintenance.
- `2026-07-15-01-code-indexing` stage 1 — Tree-sitter ingestion (`zlf-codeindex`).

## Next Action

Implement stage 2 `2026-07-15-02-code-graph`: canonical code entity/edge schema (node/edge identity, `code_*` label namespace, `Certainty` provenance) that lowers `CodeSymbol`/`SourceRange`/blob ids from stage 1 into the graph store, with occurrence/adjacency edges. Then self-review and stage-2 delivery record.
