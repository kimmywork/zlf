---
status: done
scope_type: stage
created: 2026-07-15
parent_id: 2026-07-10-02-roadmap-stage9
version: 1
---

# S0 — Baselines and Semantic Contracts

## Elevator pitch

Before any advanced mechanism is selected, build the reproducible measurement and contract foundation the parent track's evidence gates depend on: a feature-availability convention, semantic corpora, a long-running harness with a machine-readable report schema, and disabled-feature performance baselines.

## Persona and scenario

- **As a runtime maintainer**, I need per-commit ordinary-query baselines and a machine-readable stress report, so that S2/S3/S4 decisions (cursors, limits, GC, delta maintenance) are made from measured evidence instead of roadmap assumptions.
- **As a rule author**, I need accepted/rejected example corpora for negation and mode analysis, so slice oracles and diagnostics are defined before implementation.
- **As an operator**, I need to know which optional capabilities a database has enabled, so behavior differences between deployments are never silent.

## Scope

- Feature-availability/introspection convention for optional modules (disabled by default).
- Curated semantic corpora: positive/negative recursion and mode-binding patterns.
- Long-running memory/performance harness + machine-readable report schema (seeded from the delivered NCBI stress suite).
- Disabled-feature ordinary-query performance baseline recorded per commit.
- Freeze the existing deterministic result-ordering/dedupe contracts as the oracle for later slices.

## Non-goals

- No runtime mechanism selection (no GC, no virtual addresses, no cursors) in this slice.
- No new execution semantics: S0 changes nothing about how queries answer.
- No 7x24-hour soak yet (later tiers after short deterministic tiers pass).

## Requirements

### S0.1 Feature-availability convention

- Optional capabilities are disabled by default and independently enabled per database/session.
- Enabled capabilities are visible through the existing introspection surface (registry/`current_*` predicates), not through out-of-band configuration alone.
- Given no capability is enabled, ordinary queries behave byte-for-byte as before (S0.3 baseline guards this).

### S0.2 Semantic corpora

- Negative-recursion corpus: accepted stratified programs, rejected non-stratified programs (negative cycles), and NAF-with-tabling cases, each with expected outcome. This corpus is S1's oracle input.
- Mode-binding corpus: goal call sites with proven-bound, possibly-bound, and unknown arguments, with the correct conservative classification. This corpus is S2's oracle input.
- Corpora live under `docs/track/2026-07-10-02-roadmap-stage9/research/` and are committed.

### S0.3 Long-running harness and report schema

- A runner produces a machine-readable report recording: commit, dataset, limits, wall time, peak RSS, table metrics, provider answer counts, **proof-node counts**, and fallback counts (proof-node counts are collected because parent R3 and design C require table/proof/provider coverage; the S3 slice consumes them).
- Short deterministic tiers pass before any soak tier is allowed.
- The harness starts from the delivered NCBI stress-suite components; it must not require Ollama or wiki data.

### S0.4 Disabled-feature baseline

- A benchmark records ordinary-query performance with all optional capabilities disabled, per commit, as the regression floor for R11 ("no material ordinary-query overhead when disabled").

## Acceptance criteria

1. Given a fresh database, the introspection surface reports no optional capabilities enabled.
2. The committed negation corpus includes at least: one accepted stratified program with negation over a lower-stratum predicate; one rejected direct negative recursion; one rejected mutual negative recursion; one NAF-over-tabled case per S1's confirmed decision — pinned here: *tabled negation is enabled; a negated lower-stratum tabled goal forces completion of its table first, errors (never unsound) if the table is left Incomplete* (`2026-07-15-05-s1-stratified-negation/requirements-v1.md`, "Confirmed semantic decision"); one meta-call vector (`p :- call(\+ q).` extracted as a negative edge) and one rejected non-ground meta-call vector (`p :- call(X).`).
3. The mode-binding corpus includes at least one call site per binding class (proven-bound, possibly-bound, unknown).
4. Running the harness on a pinned small workload produces a report file matching the schema; the report is machine-parseable and includes peak RSS.
5. A disabled-feature baseline run records wall time and RSS and can be diffed against future commits.

## Verification plan

- Corpus documents are validated by a small test that parses every example (no oracle execution yet — S1/S2 own oracles).
- Harness: run against the existing stress-suite fixture; assert report schema fields.
- Baseline: script records numbers; no assertions on absolute values (noise), only on schema and reproducibility across two consecutive runs.

## Risks and rollback

- Benchmark noise → pin allocator/iteration counts; report variance, not a single number.
- Scope creep into S2/S3 mechanisms → any mechanism work requires its own child track; this slice only measures.
- Rollback: S0 artifacts are standalone; deleting them removes no runtime behavior.

## Open questions

- None. (Harness report schema details are design-level.)
