---
status: done
scope_type: stage
created: 2026-07-15
parent_id: 2026-07-10-02-roadmap-stage9
version: 1
---

# S1 — Stratified Negation

## Elevator pitch

Give rule authors a static guarantee: a program is accepted only if negation-as-failure is stratified, so negative recursion is never silently assigned two-valued semantics. Accepted programs execute through the existing WAM `\+/1` and table machinery; rejected programs fail atomically with structured diagnostics.

## Current-state facts (verified against code)

- `\+/1` is implemented as stdlib meta-call rules (`\+ (G) :- call(G), !, fail.` / `\+ (_)`), i.e. SLDNF on non-tabled goals — `builtins/stdlib.rs`.
- Tabled rule bodies currently **reject** `\+` outright — `tabling/evaluator.rs::validate_rules` `UNSUPPORTED` list.
- No static stratification analysis exists; a positive-only `RuleDependencyGraph` exists (`metadata/dependency_graph.rs`) but is unused for enforcement.
- Rules persist atomically as one RocksDB record each (`StorageRuleStore::add_compiled_rule`), and rule mutation already invalidates dependent predicates (`ZlfDatabase::store_rule` -> `invalidate_predicates`).

## Persona and scenario

- **As a rule author**, when I write `p(X) :- \+ q(X).` with `q` in a lower stratum, my program is accepted and answers match SLDNF/stratified-table semantics; when I write a negative cycle (`p :- \+ p.`), I get a structured diagnostic naming the cycle, and nothing is persisted.
- **As an operator**, the stratification metadata survives reopen, and removing a rule re-enables previously rejected programs without manual cleanup.

## Confirmed semantic decision (author, 2026-07-15)

Tabled negation is **enabled**: a negation inside a tabled rule may target a lower-stratum predicate. Evaluating `\+ (Goal)` where `Goal` resolves to a lower-stratum **tabled** predicate completes that table first (safe because lower strata are negation-free under stratification), then answers by absence. If the required table cannot be completed (incomplete state with no safe completion path), the evaluation **errors** — it never returns an unsound answer.

## Scope

- Signed (positive/negative) dependency extraction from compiled rule bodies.
- SCC/stratum computation over user-rule predicates; atomic rejection of non-stratified artifacts.
- Read-side analysis API (`analyze_rules`) plus write-time enforcement in the rule store.
- Persisted stratification metadata with mutation refresh and restart consistency.
- Lift the tabled-`\+` restriction under the completeness rule above.

## Non-goals

- No WFS, three-valued answers, delayed literals, or unfounded-set machinery (S10).
- No second evaluator: analysis is compile/store-time; execution stays on the existing WAM path.
- No stratification of provider/builtin predicates (they are treated as external lowest-stratum facts; see S1.1).
- No full Edinburgh conformance.

## Requirements

### S1.1 Signed dependency extraction

- For each compiled rule, extract body predicate references with polarity: a goal under an **odd** number of `\+` is negative, under an even number positive.
- Given `p :- \+ q.` the edge `p -> q` is negative; given `p :- q.` it is positive; given `p :- \+ \+ q.` it is positive.
- Extraction **descends through meta-call wrappers at every depth**, carrying the current `\+` parity: `call/1`, `once/1`, `,/2`, `;/2`, and `->/2` are transparent for analysis. A ground callable under `call/1` is analyzed as the wrapped goal (`p :- call(\+ q).` yields a negative edge `p -> q`; `p :- call(q).` yields a positive edge). Conjunction/disjunction/if-then components are analyzed per branch with the current parity (`p :- (\+ q ; r).` yields a negative edge to `q` and a positive edge to `r`).
- A meta-call whose argument is **non-ground** (`call(X)`) inside a stored rule is **rejected with a diagnostic** in this slice: dynamic dispatch cannot be stratified statically. Query-time `call/N` is unaffected (enforcement applies only to stored rule artifacts).
- Only user-rule predicates participate in edges. A predicate key that has **any** user-rule clause participates in edges regardless of provider answers; goals resolving to builtins, providers, introspection, or graph algorithms with **no user-rule clauses** contribute **no** edge (they are external/complete, so negating them is always safe and needs no stratum).
- Accepted negation arguments: a single callable or a `,`-conjunction (each conjunct counted at its own negation depth). Other control constructs under negation (`;`, `->`) are handled per-branch by the descent rule above; a `\+`-wrapped `call` with a non-ground argument is **rejected with a diagnostic** (same rule as top-level non-ground meta-calls).
- A negation over a predicate with no user-rule clauses but provider answers (e.g. `\+ node(X)`) is legal and contributes no edge (external fact base).

### S1.2 Strata computation and rejection

- Build the predicate dependency graph (SCCs over user-rule predicates). An SCC containing a negative internal edge is non-stratified.
- Given a stratified program, every predicate receives a stratum number: `0` for predicates with no negative edges, `max(child strata)+1` otherwise (negative edges must point strictly downward).
- Adding a rule artifact that makes the store non-stratified fails atomically: the artifact is **not persisted** and a structured diagnostic is returned naming the negative cycle's predicate keys and the offending rule.
- Given the store is stratified, every accepted artifact persists exactly as today.

### S1.3 Diagnostics shape

- Diagnostics are structured (typed error / analysis report), listing at minimum: the predicates in each negative cycle, the clause identifiers involved, and which requirement (S1.2) failed.
- The read-side `analyze_rules` API returns the full strata assignment plus violations for the current store without rejecting anything.

### S1.4 Persistence, mutation, restart

- Signed dependencies and strata are persisted with the rule artifacts (or in a separately versioned metadata key space) and survive reopen.
- Rule removal recomputes affected dependencies and invalidates dependent tables through the existing `invalidate_predicates` path.
- Reopening a database yields the same strata assignment as before close.

### S1.5 Tabled negation (per confirmed decision)

- `\+` is removed from the tabled-rule `UNSUPPORTED` list.
- A negated goal targeting a lower-stratum tabled predicate forces completion of that table before answering by absence. The concrete failure trigger for the completion gate is: the target table is already in an `Incomplete` state with no safe completion path (e.g. left incomplete by a prior limit/interrupt). In that case the evaluation **errors** — it never returns an unsound answer.
- Given `p :- \+ q.` with `q` tabled and complete, `?- p.` succeeds iff `q` has no answers.
- Non-tabled negation keeps current SLDNF behavior.

### S1.6 Non-regression

- Programs without negation compile, persist, and answer exactly as before (workspace gates + S0 baseline).
- In non-tabled contexts, `\+/1` over builtin/provider goals behaves exactly as today (unchanged SLDNF).
- In tabled contexts, `\+/1` over external/builtin goals is newly permitted and follows the same SLDNF path (no stratum edge needed).
- Tabled programs without `\+` behave as today.

## Acceptance criteria (Given/When/Then)

1. Given `p :- \+ q.` and `q.` in the store, when queried, then `p` fails and `\+ p` succeeds.
2. Given an attempt to add `p :- \+ p.`, then the write fails with a diagnostic naming the `p` cycle and no artifact is persisted.
3. Given `p :- \+ q.` and an attempt to add `q :- p.` (mutual negative cycle), then the write fails with a diagnostic naming both predicates.
4. Given a stratified store, when reopened, then strata and negation behavior are identical to before close.
5. Given `p :- \+ q.` where `q` is a tabled lower-stratum predicate, when queried, then `q`'s table is complete before `p` answers and the answer matches absence semantics. Given the same program where `q`'s table was left `Incomplete` (seeded by a prior limit), when queried, then the evaluation errors instead of answering.
6. Given a store where adding rule `X` was rejected because it formed a negative cycle with existing rule `Y`, when `Y` is removed, then re-adding `X` succeeds (metadata recomputation).
7. Given the S0 negation corpus, then every accepted example answers as documented and every rejected example fails with a diagnostic.
8. Given `p :- call(\+ q).` with `q` in a lower stratum, when stored, then the negative edge `p -> q` is extracted (corpus vector); given `p :- call(X).` (non-ground meta-call), when stored, then the write fails with a diagnostic naming the meta-call.

## Verification plan

- Unit: polarity extraction vectors (odd/even depth, conjunctions, meta-call wrappers `call/once/;/->` at every depth, ground vs non-ground `call` arguments, external goals).
- Unit: SCC/strata assignment on small graphs incl. mutual cycles.
- Integration: rule-store atomic rejection; restart; mutation refresh; table invalidation on rule removal.
- WAM integration: non-tabled NAF unchanged; tabled negation completion-gate and absence answers.
- Facade: `analyze_rules` report shape through `ZlfDatabase`.
- Gates: workspace fmt/size/clippy/test; S0 disabled-feature baseline unchanged.

## Risks and rollback

- **Write-time rejection may surface pre-existing unstratified programs** → diagnostics must name the cycle; mitigation is the analysis API (inspect before writing). Rollback: remove enforcement, keep analysis.
- **Tabled negation completeness gate** is new evaluator behavior → isolated behind the stratification guarantee; rollback: restore the `UNSUPPORTED` rejection.
- **Analysis cost** on every rule add is O(rules) → acceptable; if it becomes a bottleneck, cache strata with incremental invalidation (design note).

## Open questions

- Exact metadata key layout (inside `CompiledRuleArtifact` vs separate `strat:` prefix) — design decision, versioned either way.
