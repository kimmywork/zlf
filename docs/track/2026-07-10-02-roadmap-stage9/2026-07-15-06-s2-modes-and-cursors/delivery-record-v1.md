# Delivery record v1: S2a Modes

## Outcome

Accepted and delivered (increment S2a). S2b (provider cursors) is deferred to the next delivery.

Delivered: `:- mode(p(in, out, unknown)).` declarations persisted under `meta:mode:{name}/{arity}`, conservative ground-only `In` inference (never emits `Out`, degrades conflicts to `Unknown`), shared three-state `ArgumentMode` with `ModeOrigin`, `mode/3` introspection, three-state `explain` with per-argument origins, the `mode` reserved name (so the directive/introspection can never be shadowed by a stored fact), and the safety invariant (runtime pushdown stays literal-only; explain never reports a bound index for a free argument).

## Evidence (fresh)

- `crates/zlf-prolog/tests/modes.rs` 6/6 (parse spec, inference vectors)
- `crates/zlf-query/tests/modes_e2e.rs` 6/6 (declaration persist/reopen, inferred origin, arity mismatch, reserved fact rejection, explain origins, free-argument safety)
- `crates/zlf-query/tests/query_plan.rs` 4/4 (updated for the 3-state enum)
- Full gates: fmt / rust-size / clippy `-D warnings` / `cargo test --workspace` exit 0 (84 suites)

## Review

Design self-reviewed (user instruction: no subagents); see `review-feedback-design-v1.md`.

## Change note items

- `ArgumentMode` renamed `Bound`/`Free` → `In`/`Out`/`Unknown` (non-persisted explain API; `query_plan.rs` updated).
- `mode` added to reserved predicate names.

## Known limitations / follow-ups

- [ ] S2b: provider cursor/page API (next delivery in this stage).
- [ ] Inference is constants-only (ground-in-every-clause); "previously-bound variable" body-dataflow inference deferred.
- [ ] A user rule named `mode/3` could still shadow the introspection predicate (pre-existing: rule-store writes are not reserved-name-checked, matching `predicate/3` etc.). Fact-store writes of `mode/…` are rejected.
