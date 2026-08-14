# Review Feedback Report — Implementation Phase

## Metadata

- **Reviewer**: independent subagent (read-only, static analysis + git-diff cross-check; did not run cargo to avoid build artifacts)
- **Phase reviewed**: implementation-execution
- **Artifacts inspected**: all new/changed source and test files listed in the review prompt (`fact_store.rs`, `fact_match.rs`, `fact_routing.rs`, `fact_store_provider.rs`, `fact_key.rs`, `fact_lowering.rs`, `storage_writer.rs`, `storage_retract.rs`, `dynamic.rs`, `predicate_registry.rs`, `introspection.rs`, `tabling/mod.rs`, `terms.rs`, `error.rs`, `zlf-query/{lib,proof,registry}.rs`, and the three test files)
- **Prior phases considered**: requirements-v1 (3 clarifications), solution-design-v1 (gate passed), review-feedback-design-v1 (incl. issue 1's revised resolution)
- **Review date**: 2026-07-15

## Summary

- **Total issues**: 5
- **Critical**: 0
- **Major**: 0
- **Minor**: 5
- **Fix-in-place**: 5 (2 fixed, 3 documented)
- **Roll-back**: 0
- **Verdict**: **PASSED** (no critical or major)

## Issues

### Issue 1: `term_to_fact_key` Logical arm missing reserved guard

| Field | Value |
|---|---|
| **Severity** | minor |
| **Type** | inconsistent |
| **Description** | The Logical arm produced a fact key for reserved ground P/3+ terms (`bm25(a,b,c)`), which can never be stored. Harmless in practice (writes rejected; queries error before refresh) but inconsistent with the router. |
| **Suggested fix** | Return `None` for reserved pairs; add regression test. |
| **Resolution** | fixed — `fact_key.rs` guard added; test `term_to_fact_key_returns_none_for_reserved_and_wildcard` in `fact_store_wam.rs`. |

### Issue 2: `identity_matches` false-branch untested

| Field | Value |
|---|---|
| **Severity** | minor |
| **Type** | missing |
| **Description** | The corruption test only exercised the deserialization-failure path, not the valid-term/wrong-identity path. |
| **Suggested fix** | Rewrite a record under a flipped identity suffix with a valid value and assert it is skipped. |
| **Resolution** | fixed — `mismatched_identity_record_is_skipped` in `fact_store.rs`. |

### Issue 3: Reserved-rejection error-type asymmetry (write vs retract)

| Field | Value |
|---|---|
| **Severity** | minor |
| **Type** | unclear |
| **Description** | Writes fail with `ReservedPredicate { name, arity }`; retract of the same form fails with `Provider("unsupported storage fact: ...")`. |
| **Suggested fix** | Either align both or document the distinction. |
| **Resolution** | documented — deliberate: writes name the reserved pair; retract keeps the pre-existing "unsupported retract fact form" semantics. Recorded in the delivery record. |

### Issue 4: Reserved-vs-ground error precedence undocumented

| Field | Value |
|---|---|
| **Severity** | minor |
| **Type** | unclear |
| **Description** | `route_fact_write` reports `ReservedPredicate` before `NonGroundFact` for non-ground reserved terms. |
| **Suggested fix** | Document precedence. |
| **Resolution** | fixed — comment added in `fact_routing.rs::logical`. |

### Issue 5: Pre-existing retractall error-swallow

| Field | Value |
|---|---|
| **Severity** | minor |
| **Type** | incorrect (pre-existing) |
| **Description** | `dynamic.rs` retractall maps `retract_fact_with` errors to `false` via `unwrap_or(false)` — pre-existing pattern from before this change. |
| **Suggested fix** | Propagate the error or track as follow-up. |
| **Resolution** | out of scope for this increment; recorded in the delivery record as follow-up. |

## Fix-in-place items

Issues 1, 2, 4 fixed in code + tests; issues 3, 5 documented. After fixes: `cargo fmt --all`, `python3 scripts/check-rust-size.py`, `cargo clippy --workspace --all-targets -- -D warnings -W clippy::too_many_lines`, and `cargo test --workspace` all pass (fresh evidence recorded in the delivery record).

## Roll-back items

None.

## Positive observations

Single choke-point routing realized as designed; identity scheme is shared between write, read, and invalidation surfaces with a dedicated agreement test; the length-prefixed key layout and adversarial-name tests make the R6 no-unrelated-scan guarantee structural; D9 JSON-seam routing closes a real pre-existing semantic trap; test coverage maps 1:1 onto the seven acceptance criteria.

## Open questions

None blocking. Follow-ups recorded in the delivery record: retractall error propagation (issue 5), optional error-type alignment for retract (issue 3).

## Impl review gate decision

**PASSED** — proceed to delivery-acceptance with fresh verification evidence.
