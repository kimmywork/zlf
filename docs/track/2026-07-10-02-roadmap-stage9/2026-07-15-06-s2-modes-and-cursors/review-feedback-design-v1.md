# Review Feedback — S2 Design (self-performed)

## Metadata

- **Reviewer**: producer self-review (user instruction: no subagent reviews). Recorded limitation.
- **Phase reviewed**: solution-design (S2a modes; S2b cursors deferred)
- **Artifacts inspected**: S2 `requirements-v1.md`, `solution-design-v1.md`; code: `explain.rs`, `table.rs`, `fact_store.rs::is_reserved`, `raw.rs`, `introspection.rs`, `parser_helpers.rs::parse_directive`, `parser_expr.rs`
- **Review date**: 2026-07-15

## Findings (found during discovery, fixed before implementation)

1. **Directive syntax** `+`/`-`/`?` are not parseable rule terms → changed to atoms `in`/`out`/`unknown`.
2. **`mode` name collision**: `mode/3` introspection would collide with a stored `mode/3` logical fact → added `mode` to the reserved-name set.
3. **`ArgumentMode` rename** (`Bound`/`Free` → `In`/`Out`/`Unknown`) is a contained breaking change to the non-persisted explain API → noted in requirements + change note; `query_plan.rs` updated.
4. **`meta:mode:` prefix** passes `validate_raw_key` (only `meta:predicate:` is blocked) and is not scanned by `populate_registry` — no collision.
5. **Introspection `mode/3` indicator is an atom** (`'p/3'`), distinct from a string `"p/3"` — type-strict unification means callers must use the quoted-atom form.

## Verdict

**PASSED** (no critical/major). Ground-only `In` inference is sound by construction; runtime pushdown remains literal-only and untouched.

## Design gate decision

Proceed to implementation (S2I1 → S2I2). S2b (cursors) is a separate next delivery.
