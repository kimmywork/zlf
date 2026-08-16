---
status: in_progress
scope_type: stage
created: 2026-07-15
parent_id: 2026-07-15-01-code-indexing
version: 1
---

# Stage 3 — Code Retrieval: Solution Design

## Goal

Symbol BM25 + bounded graph composition; `CodeQuery` AST shared by zlf-Prolog predicates and JSON/HTTP; static visualization IR → Mermaid/PlantUML.

## Components

| Component | Location | Responsibility |
|---|---|---|
| Symbol analyzer | `src/bm25/analyzer.rs` | `code_symbol` identifier-boundary subtokenization |
| Symbol schema | `src/bm25/schema.rs` | Tantivy fields: name, qualified_name, kind, signature, doc (low weight) |
| `CodeQuery` AST | `src/query/ast.rs` | Search/Callers/Callees/Path/Cycle/Expand + budgets |
| Executor | `src/query/executor.rs` | bounded traversal over the adjacency projection |
| Provider | `src/provider.rs` | `CodeIndexProvider: FactProvider` for `code_*` predicates |
| Visualization | `src/viz.rs` | bounded `VisIr` → Mermaid/PlantUML renderers |

## Contracts

```rust
pub struct CodeBudgets { pub depth: usize, pub visited_symbols: usize, pub traversed_edges: usize, pub path_count: usize, pub timeout_ms: u64 }
pub enum CodeQuery {
    Search { query: String, top_k: usize, filters: Filters, candidate_budget: usize },
    Callers { symbol: SymbolId, budgets: CodeBudgets },
    Callees { symbol: SymbolId, budgets: CodeBudgets },
    Path { from: SymbolId, to: SymbolId, top_n: usize, budgets: CodeBudgets },
    Cycle { symbol: SymbolId, budgets: CodeBudgets },
    Expand { candidates: Vec<SymbolId>, edge_kinds: Vec<EdgeKind>, budgets: CodeBudgets },
}
```

## Design decisions

- **D1 One AST**: `code_search/code_callers/code_callees/code_path/code_cycle` predicates and JSON/HTTP requests compile to the same `CodeQuery`; results carry generation watermark + exhaustion/truncation metadata.
- **D2 Analyzer**: store complete normalized identifier + boundary subtokens; matching is boundary-subtoken only (no ngram/suffix/fuzzy). Adjacent-subtoken shingles may rank, never change matching.
- **D3 Reachability vs paths**: reachable sets deduplicate symbols; paths are Top-N shortest simple paths with deterministic ordering; cycles/SCCs separate.
- **D4 Provider**: `CodeIndexProvider` answers `code_*` predicates via the executor; the WAM composes bounded results but never does the traversal itself. No vector index required by default; disabled vector requests return the shared typed error.
- **D5 Visualization**: bounded `VisIr` (nodes/edges + provenance/certainty + budgets) → Mermaid + PlantUML (call/class/static-sequence/CFG), labeled static/approximate with truncation.

## Verification

- Symbol lookup + boundary-subtoken + BM25 ranking fixtures.
- Caller/callee sets, shortest paths, Top-N ordering, cycle reporting, contract-edge opt-in, exhaustion metadata.
- `code_search` returns symbol hits only (no file-scope result).
- Deterministic Mermaid + PlantUML fixtures.
- Full gates.

## Risks

- Unbounded traversal → mandatory budgets + exhaustion metadata.
- Analyzer drift → golden subtokenization fixtures (the confirmed contract).
