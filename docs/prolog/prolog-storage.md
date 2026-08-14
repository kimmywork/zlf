# Prolog Storage: Graph Forms, Shortcuts, and the FactStore

Facts route to storage purely by syntax — never by current database content or write order.

## Canonical graph predicates

```prolog
node(Id).
node(Id, [Labels], { props... }).
label(Id, Label).
property(Id, Key, Value).
edge(Source, Type, Target).
edge(Source, Type, Target, { props... }).
```

`edge/4` is the only way to write a property-bearing edge.

## Shortcuts

```prolog
person(alice).             % label shortcut  -> label(alice, person)
knows(alice, bob).         % edge-type shortcut -> edge(alice, knows, bob)
prop_name(alice, Name).    % property shortcut -> property(alice, name, Name)
```

Writing `Label(Id)` to an existing node merges the label and preserves existing properties.

## Mutation and retraction

```prolog
? retract(person(alice)).
? retract(edge(alice, knows, bob)).
? retract(prop_title(alice, _)).
? retract(impart(zlf, _, _)).
```

`retract/1` removes the first match; `retractall/1` removes every match. Wildcards (`_`) and consistent named variables are supported.

## General logical facts (FactStore)

Unreserved ground facts of arity three or greater are durable logical facts in the general FactStore:

| Form | Owner | Meaning |
|---|---|---|
| `node(...)`, `label(...)`, `property(...)`, `edge(...)` | graph storage | canonical contracts |
| unreserved `P/1` | graph storage | label shortcut |
| unreserved `P/2` | graph storage | edge-type shortcut |
| unreserved ground `P/3+` | FactStore | first-class logical fact |

```prolog
impart(zlf, katurupi, tongtong).
? impart(zlf, From, To).
? retract(impart(zlf, katurupi, tongtong)).
? retractall(impart(zlf, _, _)).
```

Semantics:

- Facts are keyed by a canonical identity over the full ordered term tree. Re-applying an identical fact is a no-op; `a(b, b, d).` and `a(b, d, b).` are distinct, as are `a("x", y, z).` vs `a(x, y, z).` and `a(1, y, z).` vs `a(1.0, y, z).`
- Non-ground facts are rejected (variables are not durable fact values).
- `asserta/1` and `assertz/1` store logical facts by identity with no clause-order guarantee; iteration is canonical key order.
- Writing a logical fact whose `(name, arity)` collides with a builtin/index/graph predicate (`bm25/3`, `append/3`, `functor/3`, `call/3..8`, `edge_id/4`) or a canonical graph name at arity >= 3 (`node/4`) is rejected with a clear error.
- Property-bearing edges use only canonical `edge/4`. `knows(alice, bob, { since: 2024 }).` is a logical fact, never an edge.
