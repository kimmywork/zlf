use clap::{Parser, Subcommand};
use std::path::PathBuf;

#[derive(Debug, Parser)]
#[command(name = "zlf", about = "zlf graph database CLI")]
pub(crate) struct Cli {
    #[command(subcommand)]
    pub(crate) command: Option<CliCommand>,
}

#[derive(Debug, Subcommand)]
pub(crate) enum CliCommand {
    /// Read JSON-over-STDIO requests, one request per line.
    Stdio,
    /// Start the Prolog REPL.
    Repl {
        /// Optional database path. Defaults to config/env db_path.
        db_path: Option<String>,
    },
    /// Start the HTTP server.
    Serve {
        /// HTTP port.
        #[arg(default_value_t = 8520)]
        port: u16,
    },
    /// Code indexing: ingest repositories and query the code graph.
    #[command(subcommand)]
    Code(CodeSubcommand),
}

#[derive(Debug, Subcommand)]
pub(crate) enum CodeSubcommand {
    /// Initialize a code index and perform a full build from a scan root.
    Init {
        /// Database path. Defaults to config/env db_path.
        #[arg(long)]
        db: Option<String>,
        /// Root directory to scan.
        #[arg(long)]
        scan_root: PathBuf,
        /// Repository identifier (default: derived from scan_root).
        #[arg(long)]
        repo: Option<String>,
    },
    /// Full rebuild: re-import every file from the scan root.
    Index {
        #[arg(long)]
        db: Option<String>,
        #[arg(long)]
        scan_root: PathBuf,
        #[arg(long)]
        repo: Option<String>,
    },
    /// Incremental sync: only changed/deleted files are updated.
    Sync {
        #[arg(long)]
        db: Option<String>,
        #[arg(long)]
        scan_root: PathBuf,
        #[arg(long)]
        repo: Option<String>,
    },
    /// BM25 symbol search.
    Search {
        /// Search query (boundary-subtoken matched).
        query: String,
        #[arg(long, default_value_t = 10)]
        top_k: usize,
        /// Filter by symbol kind (function, type, method, etc.).
        #[arg(long)]
        kind: Option<String>,
        /// Filter by language (python, rust, java, etc.).
        #[arg(long)]
        lang: Option<String>,
        /// Filter by path prefix.
        #[arg(long)]
        path_prefix: Option<String>,
        #[arg(long)]
        db: Option<String>,
        #[arg(long)]
        repo: Option<String>,
    },
    /// Reachable callers of a symbol (transitive, deduplicated).
    Callers {
        /// Symbol id.
        symbol: String,
        #[arg(long, default_value_t = 32)]
        depth: usize,
        #[arg(long)]
        db: Option<String>,
    },
    /// Reachable callees of a symbol (transitive, deduplicated).
    Callees {
        symbol: String,
        #[arg(long, default_value_t = 32)]
        depth: usize,
        #[arg(long)]
        db: Option<String>,
    },
    /// Top-N shortest simple paths between two symbols.
    Path {
        from: String,
        to: String,
        #[arg(long, default_value_t = 8)]
        top_n: usize,
        #[arg(long, default_value_t = 32)]
        depth: usize,
        #[arg(long)]
        db: Option<String>,
    },
    /// Simple cycles containing a symbol.
    Cycle {
        symbol: String,
        #[arg(long, default_value_t = 32)]
        depth: usize,
        #[arg(long)]
        db: Option<String>,
    },
    /// Expand to adjacent symbols of given edge kinds.
    Expand {
        /// One or more symbol ids (comma-separated).
        symbols: String,
        /// Edge kinds to traverse (comma-separated: calls,references,imports,extends,implements,links).
        #[arg(long, default_value = "calls,references,imports,extends,implements")]
        kinds: String,
        #[arg(long, default_value_t = 32)]
        depth: usize,
        #[arg(long)]
        db: Option<String>,
    },
}
