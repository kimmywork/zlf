# Review Feedback v1 — S0/S1 Child Requirements

## Metadata

- **Reviewer**: independent subagent (focused, read-only). A first broader review attempt stalled and was interrupted without a report (recorded limitation); the focused reviewer's report is authoritative.
- **Phase reviewed**: requirement-discovery (S0 `2026-07-15-04-s0-baselines-and-contracts`, S1 `2026-07-15-05-s1-stratified-negation`)
- **Artifacts inspected**: both child `requirements-v1.md` docs, parent `requirements-v1.md` (R1–R11), parent `solution-design-v1.md`, `plan-v1.md` (S0/S1), parent `review-feedback-design-v1.md`; code facts checked against `stdlib.rs`, `tabling/evaluator.rs`, `metadata/dependency_graph.rs`, `storage/rule_store.rs`
- **Review date**: 2026-07-15

## Summary

- **Total issues**: 8 (1 major, 7 minor)
- **Critical**: 0
- **Roll-back**: 0
- **Initial verdict**: FAILED (1 major)
- **Re-review verdict**: **PASSED** (all 8 fixed in place; focused re-review verified each fix and found no new contradictions)

## Issues and resolutions

### Issue 1 (major, missing): signed-dependency extraction did not descend through meta-call wrappers

`call/1`, `once/1`, `;/2`, `->/2` at top level were treated as builtins ("no edge"), silently dropping positive/negative edges (`p :- call(\+ q).` would be miscertified). **Fixed**: S1.1 now mandates parity-carrying descent through all meta-call wrappers at every depth; ground callables analyzed through wrappers; non-ground meta-calls in stored rules rejected with a diagnostic (query-time `call/N` unaffected — verified no stored rules in tests use non-ground `call`). Corpus vectors added (S0 AC2, S1 AC8).

### Issue 2 (minor, unclear): AC6 implied removing a rule that was never persisted — reworded to "remove the existing rule Y, then re-adding X succeeds".

### Issue 3 (minor, unclear): "`\+` over builtin/provider behaves as today" had no referent for tabled bodies — S1.6 split into non-tabled (unchanged SLDNF) and tabled (newly permitted, same SLDNF path).

### Issue 4 (minor, unclear): completion-gate error branch had no concrete trigger — S1.5 names it (lower-stratum table left `Incomplete` with no safe completion path) and AC5 adds the seeded-Incomplete error vector.

### Issue 5 (minor, inconsistent): S0 report schema lacked proof-node counts — added with rationale (parent R3 / design C).

### Issue 6 (minor, unclear): hybrid predicate (user rules + provider answers) ambiguity — S1.1 now states any user-rule clause makes the predicate participate in edges.

### Issue 7 (minor, inconsistent): S0↔S1 corpus cross-reference temporally coupled — S0 AC2 now pins S1's confirmed decision text verbatim.

### Issue 8 (note): S1.4's reliance on `ZlfDatabase::store_rule -> invalidate_predicates` was outside the review's file set; producer verified the path exists (`zlf-query/src/lib.rs`); final confirmation scheduled for the S1 design review.

## Design gate decision

Requirements accepted. Proceed to child solution designs (S0 then S1), each with its own independent design review before implementation.
