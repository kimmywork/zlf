# Delivery record v2: S3b Bounded Proof Capture

## Outcome

Accepted and delivered (increment S3b).

Proof capture is now bounded: `WamRuntime::set_proof_node_limit` (default `1_000_000`) caps the number of proof nodes recorded during `query_all_with_*_with_proof`. Exceeding it fails with a typed `WamError::ProofLimit { limit }` — never silent truncation. The limit threads into the executor, is applied to `ProofState::enabled()` before execution, and is enforced at both node-recording entry points (`ProofState::enter` for rule clauses, `ProofState::record_leaf` for builtin/external leaves), which now return `WamResult`.

## Evidence (fresh)

- `crates/zlf-prolog/tests/bounded_provider.rs` 5/5 (now includes `proof_node_limit_errors_with_typed_outcome` over a recursive rule).
- Full gates: fmt / rust-size / clippy `-D warnings` / `cargo test --workspace` exit 0 (85 suites).

## Review

Design self-reviewed (user instruction: no subagents).

## Follow-ups

- [ ] S3c: memory metrics (peak materialized answers / proof nodes) surfaced + stress tiers via the S0 harness.
- [ ] S2b inc.2: lazy choice-point re-fetch (streaming cursor); extend `get_*_bounded` to label/edge-type/all-edges scans.
