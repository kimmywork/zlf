# Delivery record v3: S2b Completion — early termination for all unbounded scans

## Outcome

Accepted and delivered (completes S2b).

Extended early termination to every unbounded provider scan:

- `Storage::get_nodes_by_label_bounded`, `get_edges_by_type_bounded`, `get_all_edges_bounded` (alongside the earlier `get_all_nodes_bounded`).
- `StorageFactProvider::facts_for_goal_bounded` now routes the unbound scan families — `node/1`, `edge/3`, `edge_id/4`, `label/2`, `property/3`, `P/1` label shortcut, `prop_*/2` property shortcut, `P/2` edge-type shortcut — through their bounded storage scans, with combined limits across multi-scan families (property). The bounded implementation is split into `providers/storage_bounded.rs` (size policy).

With this, `facts_for_goal_bounded` early-terminates for every unbounded storage scan; the default trait adapter remains the fallback for providers that do not override it, and the S3a post-hoc check is superseded by the `exceeded` flag.

## Evidence (fresh)

- `crates/zlf-prolog/tests/bounded_provider.rs` 7/7 (node scan, edge-type scan, proof limit, 5000-node stress, storage-level bounded scans).
- Full gates: fmt / rust-size / clippy `-D warnings` / `cargo test --workspace` exit 0.

## Follow-ups

- [ ] Lazy choice-point re-fetch (streaming cursor) remains evidence-gated: with bounded materialization + early termination, the memory bound is already achieved; a lazy cursor only matters if a single answer set at `limit` still exceeds memory.
