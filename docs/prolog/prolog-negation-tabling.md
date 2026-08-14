# Prolog: Tabling and Stratified Negation

## Tabling

zlf implements deterministic positive two-level tabling. A tabled predicate's answers are computed to a fixpoint once, cached in a table, and persisted to RocksDB. Declare tabled predicates at the runtime level (`declare_tabled`); in the REPL a tabled predicate is one registered as such through the query facade. Left-recursive rules such as transitive closure terminate and produce the complete reachable set.

Tables support selective invalidation: mutating a fact, rule, or table that a table depends on marks it stale and recomputes only the affected tables (with a full-recompute fallback).

## Stratified negation

zlf provides negation-as-failure (`\+/1`) with a static stratification guarantee over **stored rules**:

- Dependency extraction builds signed (positive/negative) edges between user-rule predicates, descending through meta-call wrappers (`call/1`, `once/1`, `,/2`, `;/2`, `->/2`) and flipping polarity at each `\+`.
- Predicates are grouped into SCCs and assigned strata. A negative edge inside an SCC is a negative cycle: the rule write is **rejected atomically** with a structured diagnostic naming the cycle. Nothing is persisted.
- Accepted stratified programs execute through the existing WAM `\+/1` and table machinery.

```prolog
p(X) :- \+ q(X).
q(a).
? p(a).   % fails (q(a) holds)
? p(b).   % succeeds (q(b) absent)
```

Tabled negation is supported: negating a lower-stratum tabled goal completes that table first, then answers by absence. If the required table is left `Evaluating`/`Failed` (e.g. by a prior interrupted run), evaluation errors instead of returning an unsound answer.

```prolog
q(X) :- edge(X, kind, a).
p(X) :- \+ q(X).
```

Rules with a non-ground meta-call (`p(X) :- call(Y).`) are rejected — dynamic dispatch cannot be stratified statically. Query-time `call/N` is unaffected.

`ZlfDatabase::analyze_rules()` returns the current strata assignment and any violations read-only, without rejecting writes.
