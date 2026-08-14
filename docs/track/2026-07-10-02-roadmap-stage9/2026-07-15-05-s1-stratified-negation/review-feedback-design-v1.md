# Review Feedback — S1 Design

## Metadata

- **Reviewer**: independent subagent (focused, read-only) for the primary pass; re-verification of fixes self-performed by the producer (user instruction: no further subagent reviews).
- **Phase reviewed**: solution-design (S1 child)
- **Artifacts inspected**: S1 `solution-design-v1.md`, S1 `requirements-v1.md`, parent `requirements-v1.md` (R1/R9/R11); code: `tabling/evaluator.rs`, `tabling/store.rs`, `tabling/scc.rs`, `storage/rule_store.rs`, `raw.rs`, `providers/introspection.rs`, `builtins/stdlib.rs`, `engine/error.rs`
- **Review date**: 2026-07-15

## Summary

- **Total issues**: 7 minor, 0 critical/major
- **Verdict**: **PASSED** (all minor fixed in place)

## Issues

### Issue 1 (minor, inconsistent): materialization walker would descend wrappers outside `\+` subtrees, changing behavior of tabled programs without `\+`
**Fixed**: D6 now keeps the existing top-level positive loop byte-for-byte; wrapper descent (`call/once/;/->`) is confined to `\+` subtrees.

### Issue 2 (minor, unclear): completion-gate mechanism underspecified (`evaluate_tabled` never inspects prior state)
**Fixed**: D6 specifies an explicit `table_manager.lookup` pre-check — `Evaluating`/`Failed` → error; `Stale`/absent → normal recompute.

### Issue 3 (minor, missing): `NegativeCycle` derives unspecified (WamError requires Debug+PartialEq+Eq)
**Fixed**: derives added (`Debug, Clone, PartialEq, Eq, Serialize, Deserialize`).

### Issue 4 (minor, unclear): `strat:rule:{clause_id}` collides across duplicate identical rules (shared stable clause id, distinct nanos storage keys)
**Fixed**: D4 keys strat records by the rule's unique storage key (`strat:{rule-storage-key}`), pairing one-to-one.

### Issue 5 (minor, unclear): put_raw/delete_raw → batch conversions not explicit
**Fixed**: D4 states the conversions for `add_compiled_rule` and both removal methods.

### Issue 6 (minor, scope): `rule_store.rs` size headroom (~34/300 lines)
**Fixed**: D7 moves enforcement/batch helpers into `strata.rs`, keeping the rule_store delta ~15 lines.

### Issue 7 (minor, incorrect): `->`/2 described with an else branch
**Fixed**: D1 corrected to condition/then (arity 2).

## Verified-correct (no issue)

- Walker matches stdlib shapes; non-ground `call` rejection cannot hit system rules (they are never stored).
- Strata formula correct; multiple violations reported.
- `write_raw_batch` exists; `strat:`/`meta:capability:` prefixes unblocked.
- Tabled-lift claims accurate (`nested_table_facts` top-level only; `answer_runtime` excludes tabled rules, so unmaterialized tabled goals would fail and NAF would wrongly succeed without the lift).
- All 8 S1 acceptance criteria covered; no WFS drift; no contradiction with parent R1/R9/R11.

## Design gate decision

**PASSED** — proceed to implementation (S1I1 → S1I3).
