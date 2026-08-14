# zlf

**Zenith Logic Foundry**

> *Forge Grounded Wisdom, Mapped To You.*
>
> 解答世间万物

zlf is a WAM-backed Prolog graph database for building AI-native knowledge bases. It stores graph facts persistently, evaluates queries and rules through a single Prolog runtime, and supports retrieval over the resulting knowledge graph.

## What it provides

- Persistent property-graph storage backed by RocksDB
- Prolog facts, rules, and queries executed by a single WAM runtime
- Durable logical facts (arity >= 3) and stratified negation with tabled negation
- BM25 retrieval, optional vector similarity, and temporal queries
- JSON-over-STDIO CLI, HTTP/SSE server, and interactive Prolog REPL
- Compiled-rule persistence and storage-backed fact writes

## Quick start

Build the CLI:

```bash
cargo build --release
```

Open a database in the Prolog REPL:

```bash
target/release/zlf repl ./zlf-db
```

## Documentation

The [usage guide](docs/usage-guide.md) is the directory page for the docs:

- [Build and configuration](docs/getting-started.md)
- Prolog: [basics](docs/prolog/prolog-basics.md), [storage & fact store](docs/prolog/prolog-storage.md), [tabling & negation](docs/prolog/prolog-negation-tabling.md)
- Database: [property-graph model](docs/database/graph-model.md), [retrieval](docs/database/retrieval.md)
- [IndexProfile](docs/index-profile.md)
- Interfaces: [REPL](docs/interfaces/repl.md), [JSON-over-STDIO](docs/interfaces/json-stdio.md), [HTTP server](docs/interfaces/http-server.md)
- Internals: [WAM runtime](docs/internals/wam.md), [RocksDB layout](docs/internals/rocksdb-layout.md), [index algorithms](docs/internals/index-algorithms.md)

Track and design records live under `docs/track/`; outdated material lives under `docs/archive/`.

## Architecture

```text
CLI / HTTP server / REPL
  -> WAM Prolog runtime
  -> storage-backed facts, compiled rules, and indexes
  -> RocksDB
```

## Development

```bash
cargo fmt --all
python3 scripts/check-rust-size.py
cargo clippy --workspace --all-targets -- -D warnings -W clippy::too_many_lines
cargo test --workspace
```

## License

MIT OR Apache-2.0
