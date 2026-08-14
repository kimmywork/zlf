# Review Feedback Report — Design Phase

## Metadata

- **Reviewer**: independent subagent (fresh context, read-only, focused checklist). A first review attempt (broader 15-file scope) was interrupted after it failed to settle within three goal rounds; no report was produced by it (recorded limitation). The focused reviewer's report is authoritative for this gate.
- **Phase reviewed**: solution-design
- **Artifacts inspected**: `solution-design-v1.md`, `requirements-v1.md` (incl. Contract clarifications), and the following code: `fact_lowering.rs`, `fact_key.rs`, `dynamic.rs`, `control.rs`, `providers/storage.rs`, `zlf-query/src/lib.rs`, `zlf-query/src/table.rs`, `zlf-storage/src/raw.rs`. Additional claims were cross-checked by the producer against `rule_store.rs`, `tabling/reverse.rs`, `bulk_pack/compiler.rs`, `bulk_pack/loader.rs`, `wam/metadata/proof.rs`.
- **Prior phases considered**: requirements-v1 (including the three contract clarifications confirmed with the author)
- **Review date**: 2026-07-15

## Summary

- **Total issues**: 4
- **Critical**: 0
- **Major**: 0
- **Minor**: 4
- **Fix-in-place**: 4
- **Roll-back**: 0
- **Verdict**: **PASSED** (no critical/major; all 4 minor issues fixed in place)

## Verified-correct claims (no issue)

- `dispatch_call` order: program → builtin → provider (`control.rs:47-68`); rule-shadows-provider claim accurate.
- D9 premise: `query_prolog` routes every `Query::RuleDef` to `store_rule` (`lib.rs:112-115`); a bare P/3 fact stored that way is not removable by `retract/1` today.
- D6 invalidation invariant: `collect_mutation_predicates` skips predicate-level invalidation only when `retract` has a precise fact key (`table.rs:181-183`); ground-only `FactKey::Logical` prevents stale tables for wildcard patterns.
- Key layout: `fact:` not in `validate_raw_key`'s blocked list (`raw.rs:72-81`); length-prefix scheme is collision-free for `scan_prefix`.
- P/3 edge-arm removal complete across write and fact-key surfaces; the delete surface gains a `Logical` route (D4) instead of removing anything.

## Issues

### Issue 1: `label/2` write routing misdescribed as "unchanged"

| Field | Value |
|---|---|
| **Origin phase** | solution-design |
| **Severity** | minor |
| **Type** | inconsistent |
| **Description** | D3 listed `label/2` as an unchanged graph-storage write form, but `lower_fact` has no `label` arm — `label(a, b).` falls through the P/2 shortcut arm and creates an edge with `edge_type == "label"`. |
| **Evidence** | `fact_lowering.rs:30-45` vs `fact_key.rs:53-56,120-127` |
| **Suggested fix** | Reject `label/2` writes as reserved (clarification 2 reserves canonical names at any arity); keep `retract(label(a,b))` as label delete. |
| **Resolution** | fix-in-place, then **revised during implementation**: the "reserved at any arity" rule broke the tabling test suite, which writes `edge(a,b).` as an edge-type shortcut. Final rule: the reserved check applies only to the logical branch (`N >= 3`); P/1 and P/2 shortcuts (including canonical-name shortcuts) keep pre-existing behavior. D3 documents this refinement. |

### Issue 2: Logical identity not pinned to a single shared function

| Field | Value |
|---|---|
| **Origin phase** | solution-design |
| **Severity** | minor |
| **Type** | unclear |
| **Description** | D6's "identity is the same as at write time" only holds if `term_to_fact_key`'s Logical arm and `put_fact` share normalization + hash; not specified. Divergence would silently skip fact-level table invalidation. |
| **Evidence** | `table.rs:38-43`; design D6 |
| **Suggested fix** | One `pub(crate) fn logical_identity` in `fact_store.rs` called by both, with an equality unit test. |
| **Resolution** | fix-in-place — D6 and interface sketch updated. |

### Issue 3: Two retract classifiers with unspecified relationship

| Field | Value |
|---|---|
| **Origin phase** | solution-design |
| **Severity** | minor |
| **Type** | unclear |
| **Description** | D4 said `DeletePattern::Logical` while the interface sketch introduced `route_retract` — two classifiers for the same surface. |
| **Evidence** | design D4 vs contract-first interfaces |
| **Suggested fix** | `route_retract` is the sole entry point; delegates to `term_to_delete_pattern` for graph forms; `DeletePattern` stays graph-only. |
| **Resolution** | fix-in-place — D4, components table, and interface sketch updated. |

### Issue 4: Component enumeration completeness

| Field | Value |
|---|---|
| **Origin phase** | solution-design |
| **Severity** | minor |
| **Type** | scope |
| **Description** | Deliverable table could omit a `lower_fact` caller or composite builder not visible in the reviewed files. |
| **Evidence** | `zlf-query/src/lib.rs:14,31,204-210` |
| **Suggested fix** | Grep all call sites and record them in the design. |
| **Resolution** | fix-in-place — "Verified call surfaces" paragraph added: exactly two `lower_fact` callers (storage_writer, bulk_pack compiler) and exactly two production composite builders (zlf-query lib.rs, proof.rs). |

## Fix-in-place items

All four fixed directly in `solution-design-v1.md` by the producer; each fix was re-read and confirmed to address its issue without introducing new inconsistencies.

## Roll-back items

None.

## Positive observations

The design is contract-first, reuses repository conventions (FNV `stable_id`, bincode, raw key API, `scan_prefix`), keeps routing purely syntactic, and correctly identified subtle pre-existing traps (JSON-mode fact-to-rule routing, bulk-pack bypass, label/2 fall-through) that a shallower design would have missed.

## Open questions

None. Deferred items (per-argument index, caller-variable retract instantiation, bulk-pack logical facts, JSON-mode graph-form alignment) have explicit revisit conditions.

## Design gate decision

**PASSED** — no critical or major issues; minor issues resolved in place. Proceed to implementation (I1 → I4) per the design's task increments.
