---
status: done
scope_type: stage
created: 2026-07-15
parent_id: 2026-07-10-02-roadmap-stage9
version: 1
---

# S4 — Delta Table Maintenance

## Elevator pitch

Make tabled-answer maintenance cheaper than full recomputation for the common case (fact inserts), while preserving the full-recompute fallback for the hard case (deletes and rule changes). Answer correctness and determinism never regress.

## Current-state facts (verified against code)

- Tabling already does **semi-naive** fixpoint evaluation (`tabling/fixpoint.rs`: `rule_variants`, `renamed_delta`, fingerprint-deduped `insert_new_answers`).
- Tables persist under `table:meta`/`table:answer` (`RocksTableBackend`) and reload on reopen.
- **Selective invalidation** already exists: `invalidate_facts`/`invalidate_predicates`/`invalidate_rules` mark only affected tables `Stale` (via `table:revdep:*` reverse dependencies). On the next query, a `Stale` table **fully recomputes from scratch** (`cached_rows` only serves `Complete`; `evaluate_tabled` → `begin` → `compute_fixpoint`).
- Mutation events exist (`MutationEvent::FactInserted`/`FactDeleted` + outbox), so insert vs delete is already distinguishable at the storage layer.

The missing piece: on a fact **insert**, the affected table recomputes from scratch instead of resuming from its persisted complete answers plus the inserted delta.

## Scope

Increment **S4a — insert-delta incremental maintenance** (this delivery):

- On invalidation caused by fact **inserts** only, the affected table resumes from its persisted complete answers seeded with the inserted facts, propagating only newly-derived answers (semi-naive), and publishes the updated table.
- Deletes and rule changes keep the existing full-recompute fallback (no provenance/support counts yet — that is S4b).

Increment **S4b — delete support maintenance** (next):

- Maintain support/provenance counts per derived answer; on delete, remove only unsupported answers; full recompute when provenance is absent or the rule shape is unsupported.

## Non-goals

- No support/provenance tracking in S4a (delete still falls back).
- No change to answer ordering, dedupe, or restart safety.
- No persistence-format migration: incremental state is derived from existing complete-answer records.

## Requirements

### S4a.1 Insert classification

- `TableManager` gains an insert-aware invalidation entry: `invalidate_facts` distinguishes `FactInserted` from `FactDeleted` (and rule changes from both), so an affected table can choose the incremental path only for inserts.

### S4a.2 Incremental resume

- Given a `Stale` table invalidated by inserts, its next evaluation loads the persisted complete answers as the base, seeds the inserted facts, runs the semi-naive fixpoint from that base, and publishes the merged table.
- Oracle-equivalence: the resulting answers are identical to a full recompute over the same rules + facts + inserts, with identical deterministic ordering.
- If the table has no persisted base (first evaluation) or the invalidation was a delete/rule change, the full-recompute path runs unchanged.

### S4a.3 Metrics

- Report `delta_resumes` vs `full_recomputes` in `TableMetricsSnapshot`, so the benefit is measurable and the fallback is observable.

## Acceptance criteria (Given/When/Then)

1. Given a tabled transitive-closure table over N edges, when one new edge is inserted, then re-querying returns the same answer set as a fresh full recompute, and the metric records a delta resume.
2. Given the same table, when an edge is deleted, then re-querying returns the same answer set as a fresh full recompute, and the metric records a full recompute.
3. Given a table invalidated by a rule change, then re-querying full-recomputes (not delta resume).
4. Given a persisted table, when reopened and re-queried after an insert, then answers are identical to a full recompute.
5. Given the workspace suite, then all existing tabling tests pass unchanged (answer ordering/dedupe preserved).

## Verification plan

- Differential: for a corpus of rules + inserts/deletes, compare incremental answers against a fresh full recompute (oracle).
- Persistence/restart: incremental resume after reopen.
- Metrics: assert delta_resumes and full_recomputes counters.
- Full gates + S0 baseline.

## Risks and rollback

- **Unsound incremental resume** → differential oracle tests must pass for every corpus entry; any mismatch falls back to full recompute.
- **Delete correctness** → explicitly out of S4a (full recompute); S4b adds support counts.
- **Rollback** → remove the incremental resume branch; the existing full-recompute path is unchanged.
