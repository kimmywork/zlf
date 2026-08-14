# Delivery record v1: S1 Stratified Negation

## Outcome

Accepted and delivered.

Signed dependency extraction (parity-carrying walker through `call/once/,/;/->`, non-ground meta-call rejection), Tarjan SCC + strata over user-rule predicates with external-predicate edge dropping, **atomic** rejection of non-stratified rule artifacts with structured cycle diagnostics, paired `strat:` metadata written in the same batch as the rule record (removal deletes both), `ZlfDatabase::analyze_rules` facade, and the tabled-negation lift: negated lower-stratum tabled goals are completed first (completion gate errors on `Evaluating`/`Failed` tables — never unsound).

Implementation-time discovery: the pest rule grammar could not parse `\+`/`;`/`->` bodies, so negation syntax was previously query-only. `parse_rule` now falls back to the expression parser only when the pest path fails — ordinary rule parsing unchanged.

## Evidence (fresh)

- `crates/zlf-prolog/tests/stratification.rs` 12/12 (extraction vectors, strata, atomic rejection, metadata pairs, removal, reload)
- `crates/zlf-prolog/tests/stratified_tabling.rs` 5/5 (absence semantics, completion gate error vector, double negation, non-negation regression, mutation-builtin rejection)
- `crates/zlf-query/tests/stratification_e2e.rs` 5/5 (NAF over lower stratum, atomic rejection + diagnostics, remove-then-re-add, reopen, non-ground meta-call)
- Updated `tests/tabling.rs` (old `\+`-rejection test rewritten to assert the new supported semantics)
- Full gates: fmt / rust-size / clippy `-D warnings` / `cargo test --workspace` exit 0 (82 suites)

## Review

Requirements + design passed independent review (child `review-feedback-*` files; parent `review-feedback-requirements-v1.md`). Re-review of fixes self-performed per user instruction.

## Known limitations / follow-ups

- [ ] Deep proof provenance inside the tabled fixpoint (S3/S8).
- [ ] `\+`/`;` precedence in the expression parser is pre-existing query behavior (bare `\+ a ; b` parses as `\+(a;b)`); disjunction around negation uses explicit parens. Unchanged by this slice, documented.
- [ ] Strata caching if per-add analysis ever shows a profile cost.
- [ ] Existing databases with pre-S1 unstratified rules are not migrated (enforcement applies to new writes; `analyze_rules` exposes them).
