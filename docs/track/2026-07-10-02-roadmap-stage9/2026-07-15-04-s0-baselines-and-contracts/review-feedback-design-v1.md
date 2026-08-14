# Review Feedback — S0 Design

## Metadata

- **Reviewer**: independent subagent (focused, read-only) for the primary pass; re-verification of fixes self-performed by the producer (user instruction: no further subagent reviews).
- **Phase reviewed**: solution-design (S0 child)
- **Artifacts inspected**: S0 `solution-design-v1.md`, S0 `requirements-v1.md`, parent `requirements-v1.md` (R3/R11); code: `tabling/store.rs`, `raw.rs`, `providers/introspection.rs`
- **Review date**: 2026-07-15

## Summary

- **Total issues**: 2 minor, 0 critical/major
- **Verdict**: **PASSED** (all minor fixed in place)

## Issues

### Issue 1 (minor, missing): result-ordering/dedupe contract drop
S0 scope listed freezing the result contracts; the design omitted it. **Fixed**: new decision D5 + `research/result-contracts.md` deliverable, included in S0I2.

### Issue 2 (minor, unclear): "exactly two places" unverified
**Fixed**: construction sites confirmed by grep (production: `zlf-query/src/lib.rs`, `src/proof.rs`; test: `zlf-prolog/tests/iso_dynamic.rs`) and wording updated.

## Verified-correct (no issue)

- `IntrospectionProvider::new(registry, rules)` has no storage; constructor extension is needed and sufficient; `capability/1` collides with nothing.
- `meta:capability:` passes `validate_raw_key`.
- All 5 S0 acceptance criteria map to design decisions/verification.

## Design gate decision

**PASSED** — proceed to implementation (S0I1 → S0I3).
