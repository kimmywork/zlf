# Delivery record v2: S2b Bounded Provider Iteration (early termination)

## Outcome

Accepted and delivered (S2b increment 1 — bounded provider iteration; the full lazy re-fetch cursor is deferred).

Delivered real early termination for provider answer materialization:

- `Storage::scan_prefix_bounded(prefix, limit) -> BoundedPrefixScan` — stops the RocksDB iterator after `limit` matches and reports whether more exist (true early stop, not truncate-after-the-fact).
- `Storage::get_all_nodes_bounded(limit)` — bounded node scan.
- `FactProvider::facts_for_goal_bounded(goal, limit)` — new trait method with a compatibility-adapter default; `StorageFactProvider` overrides it for the node/1 scan; `CompositeFactProvider` overrides it to aggregate with the remaining budget and short-circuit on exceedance.
- `WamExecutor` now resolves provider answers through the bounded method and returns the existing `ExternalAnswerLimit` error on exceedance. The reported `count` for early-terminated scans is `limit + 1` (the point of detection).

## Evidence (fresh)

- `crates/zlf-prolog/tests/bounded_provider.rs` 4/4 — typed error with `count == 11` for limit 10 (proving early termination, not full materialization of 20), plus a direct `get_all_nodes_bounded` early-stop test.
- Full gates: fmt / rust-size / clippy `-D warnings` / `cargo test --workspace` exit 0 (85 suites).

## Review

Design self-reviewed (user instruction: no subagents). Scope honesty preserved: this bounds materialization with early termination; the choice point still holds the (bounded) answer set. Full lazy re-fetch at the choice point remains deferred.

## Follow-ups

- [ ] S2b increment 2: lazy choice-point re-fetch (streaming cursor) so even the bounded answers are not held eagerly.
- [ ] Extend `get_*_bounded` to label/edge-type/all-edges scans.
- [ ] S3b: proof-node bound; S3c: memory metrics + stress tiers.
