---
track_id: 2026-07-15-01-code-indexing
scope_type: record
version: 1
status: completed
---

# Code indexing — design review (v1)

Reviewer: maintainer (self-review, no external subagent — see Limitations).
Reviewed artifacts:

- `solution-design-v1.md` (parent)
- `2026-07-15-01-treesitter-ingestion/solution-design-v1.md`
- `2026-07-15-02-code-graph/solution-design-v1.md`
- `2026-07-15-03-code-retrieval/solution-design-v1.md`
- `2026-07-15-04-code-benchmark/solution-design-v1.md`

## Verdict

**PASSED** — design is accepted for implementation, with the findings below already
applied or deferred.

## Findings

| # | Severity | Finding | Disposition |
|---|----------|---------|-------------|
| F1 | Minor | Stage-1 requirements include a "semantic enrichment policy" but the stage design did not define an enricher interface. | Added `Enricher` trait + D3 policy (fall back to syntax-only, provenance-bearing, versioned) to stage-1 design. |
| F2 | Minor | Enricher output must be attributed so graph/retrieval stages can filter or drop enrichment. | `EnrichError` + `tool_identity` carry provenance; graph stage treats provenance-bearing symbols/edges as a distinct source. |
| F3 | Info | `Certainty` vocabulary must stay consistent across graph and retrieval. | Confirmed identical `Certainty` enum (`Exact`/`Heuristic`/`Low`) in stage 2 and 3. |
| F4 | Info | BM25 is enough; no vector embedding in scope. | Confirmed: retrieval design pins Tantivy BM25 with the `code_symbol` tokenizer; `code_*` label namespace excludes vector fields. |
| F5 | Info | Language matrix (10 languages) must match the corpus plan. | Confirmed: Java, C, C++, Python, Rust, JavaScript, TypeScript, Kotlin, Go, Swift. |

## Consistency checks (all pass)

- Crate name `zlf-codeindex` used uniformly; no overlap with `zlf-storage`/`zlf-query` key prefixes (`code:` prefix reserved, `code_` node labels, `meta:capability:code_*` capability keys).
- CodeQuery AST (D6) is the single contract consumed by `zlf-prolog` predicates and JSON/HTTP; stage 3 owns its serialization.
- Invalidation (D8) is generation-scoped: delete/retract operate on a file generation, never a single symbol key.
- Scale targets (100K files / 1M symbols / 3M edges) are treated as a benchmark target, not a stage-1 correctness constraint.

## Limitations

- Self-review only: no independent reviewer was used, per the maintainer's
  instruction that this session's reviewers must not be subagents. Cross-stage
  consistency was re-checked manually; the risk of missed cross-cutting issues
  is higher than a dedicated review. Recorded as an accepted limitation.
