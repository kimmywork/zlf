# Delivery record v1: Stage 3 Code retrieval

## Outcome

Accepted and delivered.

Symbol BM25 (Okapi BM25 with the confirmed `code_symbol` identifier-boundary
analyzer) plus bounded graph composition, a single typed `CodeQuery` AST shared
by zlf-Prolog predicates and JSON/HTTP, explicit budgets with exhaustion
metadata, and a deterministic static visualization IR rendering Mermaid and
PlantUML call/class/static-sequence/CFG fixtures.

## Components

- `src/retrieval/analyzer.rs` — `code_symbol` analyzer: normalized complete
  identifier + boundary subtokens (CamelCase, acronym transitions, snake_case,
  kebab-case, letter/digit boundaries). Golden subtoken tests. No
  ngram/suffix/fuzzy.
- `src/retrieval/ast.rs` — `CodeBudgets` (depth/visited/edges/paths/timeout),
  `SearchFilters` (repo/language/path/kind), `CodeQuery` enum
  (`search`/`callers`/`callees`/`path`/`cycle`/`expand`; serde `tag="op"`,
  snake_case) shared by Prolog and JSON, `Exhaustion` metadata, `QueryResult`.
- `src/retrieval/search.rs` — rebuildable derivative BM25 index over
  `code_symbol` nodes joined to their file nodes: exact lookup,
  boundary-subtoken lookup, name/kind/signature/doc field weights (doc is
  lower-weight), filters, deterministic ordering (score desc, id asc).
- `src/retrieval/executor.rs` + `executor/path.rs` — `TraversalGraph` built
  from the deduplicated `code_adj` projection (contract links opt-in per
  query), bounded BFS reachability (dedup), Top-N shortest simple paths
  (ordered by length then lexicographic), simple cycles, expand; every budget
  exhaustion is recorded (`depth`/`visited`/`edges`/`paths`/`timeout`).
- `src/retrieval/viz.rs` — bounded `VisIr` -> Mermaid (`flowchart
  LR/TD`/`sequenceDiagram`) and PlantUML (`@startuml` objects/participants);
  sequence/CFG labeled `static/approximate`; truncation notes when budgets
  were exceeded; deterministic alias ordering by sorted node id.
- `src/retrieval/mod.rs` — `CodeRetrieval` facade: `search`/`callers`/
  `callees`/`paths`/`cycles`/`expand` + `execute(&CodeQuery)` and
  `execute_json(&str)` producing one uniform JSON result shape
  (`op`/`answers`/`exhausted`).
- `src/retrieval/provider.rs` — `CodeQueryProvider: FactProvider` answering
  `code_search/3-5`, `code_callers/2-4`, `code_callees/2-4`, `code_path/3-5`,
  `code_cycle/2-3` (depth arg, rank arg, `Status` = `ok` |
  `exhausted(budget)`), wired into `zlf-query`'s query and proof composites.
- `crates/zlf-query/tests/code_retrieval_prolog.rs` — Prolog + JSON
  equivalence, exhaustion, ordinary joins, disabled-vector typed error.

## Evidence (fresh)

- `cargo test -p zlf-codeindex`: analyzer (8 unit), search 5, traversal 6,
  viz 5 — plus all prior suites (identity/graph/ingestion) still green.
- `crates/zlf-query/tests/code_retrieval_prolog.rs` 5/5 and
  `code_graph_prolog.rs` 2/2.
- Full gates: `cargo fmt --all`; `scripts/check-rust-size.py`;
  `cargo clippy --workspace --all-targets -- -D warnings -W clippy::too_many_lines`;
  `cargo test --workspace` — exit 0, 456 tests, 0 failures.

## Acceptance mapping

- Filters + finite top-k/candidate/depth budgets — `CodeBudgets`/
  `SearchFilters`/`CodeQuery` + `filters_narrow_the_corpus`,
  `depth_budget_exhaustion_is_explicit`.
- Deterministic Mermaid/PlantUML with approximation/truncation —
  `retrieval_viz.rs` (`%% truncated`, `' static/approximate`, fixture strings).
- Ordinary Prolog joins on canonical facts — `ordinary_prolog_joins_work_on_graph_facts`.
- Same AST for Prolog and JSON with equivalent ordered results + exhaustion —
  `json_and_prolog_compile_to_the_same_ast`, `code_search_and_traversal_predicates`.
- Caller/callee sets, shortest simple paths, Top-N deterministic ordering,
  cycles, contract opt-in, exhausted/truncated metadata —
  `retrieval_traversal.rs` (6 tests) + `exhaustion_is_explicit_through_predicates`.
- Exact lookup, boundary-subtoken lookup, BM25 ranking, expansion, provenance —
  `retrieval_search.rs`, `expand_returns_adjacent_symbols`,
  `inferred_edges_name_rule_range_and_certainty` (stage 2, retained).
- `code_search` symbol hits only — `search_returns_symbol_hits_only`.
- No embedding required — no vector dependency; `disabled_vector_returns_typed_error`.
- Disabled vector requests return the typed index-unavailable error —
  `disabled_vector_returns_typed_error`.

## Review

Self-review (user instruction: no subagents). Stage design already passed the
parent design review (`../review-feedback-design-v1.md`). Applied here: the
`code_symbol` BM25 is a self-contained derivative Okapi-BM25 index over the
persisted symbols (no Tantivy/`zlf-index` dependency) — the confirmed analyzer
contract is honored; Tantivy integration can be layered later without changing
the predicate/JSON surface. The `CodeQuery` AST is the single contract for both
Prolog and JSON.

## Notes and limitations

- The BM25 index is rebuilt per `CodeRetrieval` construction (per provider
  instantiation); incremental persistence of the derivative index is a scale
  follow-up for stage 4.
- Cross-file symbol resolution remains out of scope (stage-2 limitation):
  reachability/paths operate on the persisted `code_adj` projection with
  `calls`/`references` (and opt-in `links`).
- Prolog predicates surface exhaustion via the `Status` output argument
  (`exhausted(budget)`); the JSON API surfaces `exhausted: [...]` uniformly.

## Follow-ups (later stages)

- Stage 4 (code-benchmark): scale/mutation/resource evidence over ingestion +
  graph + retrieval; incremental BM25 index persistence; ownership-index and
  projection raw-key persistence.
- Optional: JSON/HTTP server endpoint mapping directly onto `CodeQuery` (the
  AST and `execute_json` are already in place).
