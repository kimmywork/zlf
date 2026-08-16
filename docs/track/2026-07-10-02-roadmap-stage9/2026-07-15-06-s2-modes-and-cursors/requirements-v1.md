---
status: done
scope_type: stage
created: 2026-07-15
parent_id: 2026-07-10-02-roadmap-stage9
version: 1
---

# S2 — Modes and Storage Cursors

## Elevator pitch

Give rule authors a way to declare predicate argument modes and expose a conservative inferred mode for every predicate, so query plans and introspection show which arguments are proven inputs — and so a bound storage access path is never selected from an argument that is merely *possibly* bound.

## Current-state facts (verified against code)

- `zlf-query/src/explain.rs` already computes a per-call-site two-state `ArgumentMode` (`Bound`/`Free`) and maps it to an `AccessPath`, but it is **informational only** (`explain_prolog` returns a `QueryPlan`; it does not drive execution).
- Runtime bound pushdown lives in the provider: `StorageFactProvider::facts_for_bound_goal` pushes down only when an argument is a **literal atom/string** (`atom(id).is_some()`), so today's execution is already safe (pushdown never happens on a variable).
- There is no persisted mode declaration and no cross-clause inference; `ArgumentMode` has no `Out`/`Unknown` states and no origin.
- The parent design (section B) requires `ArgumentMode = In | Out | Unknown`, `PredicateMode { predicate, arguments, origin: Declared | Inferred }`, conservative inference, and provider cursor/page contracts.

## Persona and scenario

- **As a rule author**, I can declare `:- mode(p(+,-,?)).` and have my declared modes persist, survive reopen, and show up in introspection and `explain`.
- **As a maintainer**, I get a conservative inferred mode for every stored predicate so I can see, before optimizing, which arguments are safe inputs.

## Scope

Increment **S2a — Modes** (this delivery):

- Mode declaration directive + persisted artifact.
- Three-state `ArgumentMode` (`In` / `Out` / `Unknown`) with `origin` (`Declared` / `Inferred`).
- Conservative inference over stored rules: `In` **only** when the argument is a constant in every clause; everything else `Unknown` (inference never emits `Out`).
- Introspection and `explain` integration.
- Safety invariant, expressed and tested: a bound access path is only ever reported/selected for an `In` (or literal-constant) argument — never for `Unknown`/`Out`.

Increment **S2b — Cursors** (separate delivery, next):

- Provider cursor/page API for large answer streams; migrate at least one storage scan; keep `facts_for -> Vec<Term>` as a compatibility adapter.

## Non-goals

- No inferred `Out` (unsound to infer without full dataflow); declared `Out` is allowed.
- No "previously-bound variable" body-dataflow inference in this increment (deferred; a later child may add it with a proof of soundness).
- No change to current runtime pushdown behavior (it stays literal-constant-only, already safe).
- No GC / arenas / proof limits (S3).

## Requirements

### S2a.1 Mode declarations

- Directive syntax: `:- mode(p(in, out, unknown)).` — `in`/`out`/`unknown` are atoms (the symbols `+`/`-`/`?` are not parseable rule terms); arity inferred from the argument list.
- Declarations are persisted per database (a new `meta:mode:{name}/{arity}` key family) and survive reopen.
- Re-declaring a predicate replaces its declaration. A declaration whose arity contradicts a stored rule is a clear error at write time.
- The predicate name `mode` (any arity) is **reserved**: writing `mode(...)` as a logical fact is rejected, so the `mode/3` introspection predicate and the `mode/1` directive can never be shadowed by a stored fact.

### S2a.2 Conservative inference

- For every user-rule predicate, infer an argument `In` iff the argument is a constant (non-variable) in **every** clause head; otherwise `Unknown`.
- Declared modes override inference per argument; undeclared arguments use the inferred value.
- Conflicting clauses (constant vs variable at the same position) degrade that argument to `Unknown` — never `In`.

### S2a.3 Safety invariant

- An access path may be reported as bound-index only for an argument that is `In` (declared or inferred) or a literal constant at the call site.
- A test proves that a variable-only argument (inferred `Unknown`) is never assigned a bound access path in `explain`, and that runtime pushdown never selects a bound path from a variable (existing literal-only behavior, now regression-covered).

### S2a.4 Introspection and explain

- New introspection predicate `mode/3` (`mode(Name/Arity, Args, Origin)`) lists declared and inferred modes.
- `explain_prolog` `ArgumentMode` becomes three-state and each `PlannedGoal` carries the mode **origin**.
- Compatibility note: `ArgumentMode` (`Bound`/`Free`) is an internal, non-persisted explain type; renaming to `In`/`Out`/`Unknown` (call-site bound maps to `In`, free maps to `Unknown`) is a contained breaking change to the explain API and its test, recorded in the change note.

### S2a.5 Mutation and restart

- Mode declarations survive reopen; rule add/remove recomputes inferred modes through the existing registry-refresh path.
- Adding a rule that changes an inferred `In` to `Unknown` is reflected immediately (no stale `In`).

## Acceptance criteria (Given/When/Then)

1. Given `:- mode(p(in, out, unknown)).`, when the database reopens, then `mode/3` reports `p/2` with `[In, Out, Unknown]` and origin `Declared`.
2. Given rules `p(X, c).` and `p(Y, c).`, when inferred, then `p/2` argument 1 is `In` (constant) and argument 0 is `Unknown`.
3. Given rules `p(X, c).` and `p(d, c).`, when inferred, then argument 0 is `Unknown` (conflict degrades, never `In`).
4. Given `? edge(X, knows, Y).` with all-variable arguments, then `explain` reports no bound-index access path for the free arguments, and argument modes are `Unknown` (not `In`).
5. Given `? edge(alice, knows, Y).`, then `explain` reports `OutgoingEdges` with the first argument `In`-originating (literal constant) and the plan remains the same shape as before for bound literals.
6. Given a declared mode and a rule whose arity contradicts it, then the write fails with a clear error.
7. Given the workspace suite, then ordinary query results and the S0 baseline are unchanged.

## Verification plan

- Unit: inference vectors (constant vs variable vs conflict), declaration parse/serialize/replace, arity-mismatch error.
- Storage: declaration persistence + reopen; inference recomputation on rule add/remove.
- Facade: `mode/3` rows; `explain_prolog` three-state modes + origin.
- Regression: runtime pushdown remains literal-only; full workspace gates; S0 baseline.

## Risks and rollback

- **Unsafe inference** → inference is constants-only by construction; any extension to body dataflow requires its own proof and review.
- **Declaration/rule arity drift** → write-time error; re-declare to fix.
- **Rollback** → mode metadata is additive and isolated (`meta:mode:`); deleting it restores prior behavior with no runtime impact.

## Open questions

- Cursor API shape (S2b) is deferred; decide its page/cursor contract in the S2b requirements.
