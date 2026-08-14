# Delivery record v1: S0 Baselines and Contracts

## Outcome

Accepted and delivered.

Capability convention (enum + persisted per-database enable/disable + `capability/1` introspection), committed negation/mode corpora with a parsing test, a machine-readable long-running report harness (`run-stress.py`, env-gated ignored test, getrusage-based peak RSS), result-contract note, and a recorded disabled-feature baseline (`research/baselines/dcfd5f8.json`).

User-approved addition during implementation: proof mode now supports top-level tabled queries (shallow `ProofKind::Table` nodes) — a prior hang became correct answers; deep per-derivation provenance deferred to S3/S8. Recorded in `result-contracts.md`.

## Evidence (fresh)

- `cargo test -p zlf-query --test capabilities --test corpus_parse` — 3/3 + 3/3
- `scripts/run-stress.py` — report produced (wall 17-25ms, 30 answers, proof_nodes 30, peak_rss_kib 23120)
- `scripts/record-baseline.py` — `research/baselines/dcfd5f8.json`
- Full gates: fmt / rust-size / clippy `-D warnings` / `cargo test --workspace` exit 0

## Review

Requirements + design both passed independent review (see child `review-feedback-*` files). Re-review of fixes self-performed per user instruction (no subagents).

## Follow-ups

- [ ] Deep proof provenance inside the tabled fixpoint (S3/S8).
- [ ] Baseline refresh per commit is manual (`record-baseline.py`) — no CI hook in this slice.
