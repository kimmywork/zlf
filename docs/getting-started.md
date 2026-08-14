# Build and Configuration

## Build

```bash
git clone <repository-url>
cd zlf
cargo build --release
```

The executable is `target/release/zlf`.

## Quick start

Open (or create) a database in the Prolog REPL:

```bash
target/release/zlf repl ./example-db
```

The REPL accepts facts, rules, directives, and queries:

```prolog
node(alice, [person], { name: "Alice", title: "Engineer" }).
node(bob, [person], { name: "Bob", title: "Engineer" }).
knows(alice, bob).

friend(X, Y) :- person(X), person(Y), knows(X, Y).

? person(X).
? property(alice, name, Name).
? friend(alice, Who).
```

Exit with `:quit`, `:exit`, or Ctrl-D. `:help` prints examples. A successful ground query has no variable bindings and prints as `[{}]`.

## Configuration

Configuration is loaded from `./zlf.json`, then `~/.zlf/config.json`, then environment overrides. The default:

```json
{
  "db_path": "./zlf-db",
  "embedding": {
    "enabled": false,
    "index_engine": "exact",
    "provider": "ollama",
    "api_endpoint": "http://localhost:11434",
    "api_key": null,
    "model": "bge-m3:latest",
    "dimension": 1024
  }
}
```

Embedding is disabled by default. Enable it only for semantic-retrieval workloads:

```json
{
  "db_path": "./zlf-db",
  "embedding": {
    "enabled": true,
    "index_engine": "hnsw",
    "provider": "ollama",
    "api_endpoint": "http://localhost:11434",
    "model": "bge-m3:latest",
    "dimension": 1024
  }
}
```

`index_engine` is `exact` or `hnsw`. HNSW always keeps exact RocksDB vectors as source of truth and fallback.

Environment overrides:

```bash
ZLF_DB_PATH=./zlf-db
ZLF_EMBED_ENABLED=true
ZLF_VECTOR_INDEX_ENGINE=hnsw
ZLF_EMBED_PROVIDER=ollama
ZLF_EMBED_ENDPOINT=http://localhost:11434
OLLAMA_ENDPOINT=http://localhost:11434
ZLF_EMBED_MODEL=bge-m3:latest
ZLF_EMBED_DIMENSION=1024
ZLF_EMBED_API_KEY=...
```
