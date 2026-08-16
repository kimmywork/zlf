---
status: in_progress
scope_type: stage
created: 2026-07-15
parent_id: 2026-07-15-01-code-indexing
version: 1
---

# Stage 2 — Canonical Code Graph: Solution Design

## Goal

Persist language-neutral repository/file/module/type/function/variable/import entities and containment/definition-reference/call/import/inheritance/dependency edges with source provenance and certainty.

## Identity encoding

```
RepositoryId  = durable uuid minted at first discovery
FileId        = hash("file", RepositoryId, repo_rel_path)
SymbolId      = hash("symbol", RepositoryId, language, module, enclosing_path, kind, normalized_signature)
OccurrenceId  = hash("occ", SourceSymbolId, edge_kind, TargetSymbolId, range)
```

`simple_name` / `qualified_name` are attributes; same-simple-name definitions never merge. Revision/fingerprint/generation version the record without changing the logical ID.

## Persistence

- Nodes written through the existing storage writer as labeled graph nodes (`code_repository`, `code_file`, `code_module`, `code_symbol`, `code_contract`, `code_external`), with properties (name/kind/signature/fingerprint/revision).
- Occurrence edges written as ordinary typed edges with properties (range, provider, provider_version, certainty).
- The deduplicated adjacency projection lives under `code:adj:out:{sym}` / `code:adj:in:{sym}` (occurrence count + evidence summary), rebuildable from occurrence edges.

## Contracts

```rust
pub enum Certainty { Resolved, Specified, Declared, Inferred, Unresolved }
pub enum EdgeKind { Contains, Defines, References, Calls, Imports, Extends, Implements, DependsOn, Links }
pub struct CodeEdge { pub kind: EdgeKind, pub source: SymbolId, pub target: SymbolId, pub range: SourceRange, pub certainty: Certainty, pub provider: String, pub provider_version: String }
```

## Design decisions

- **D1 Occurrence-first**: every evidence item is an occurrence edge with independent identity; traversal uses the deduplicated projection.
- **D2 Revision**: one active revision per repository; revision change supersedes file-owned nodes/edges atomically while stable logical IDs persist.
- **D3 Cross-links**: contract/external-symbol nodes; versioned optional mapping manifests provide `specified` links with provenance.

## Verification

- Definition/reference/import/call fixtures assert source ranges and certainty.
- Unchanged re-import keeps identical IDs; overload/scope fixtures distinguish identities.
- Revision replacement leaves no stale records; full rebuild converges (oracle).
- Full gates.

## Risks

- Ambiguous references without a compiler → `inferred`/`unresolved`, never `resolved`.
- Over-eager dedup → projection rebuild equivalence test.
