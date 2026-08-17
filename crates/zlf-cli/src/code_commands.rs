use std::path::{Path, PathBuf};
use std::time::Instant;

use anyhow::{Context, Result};
use zlf_codeindex::{
    discover, CodeBudgets, CodeGraph, CodeRetrieval, IndexLifecycle, QueryResult, SearchFilters,
};

use crate::cli::CodeSubcommand;

#[allow(clippy::too_many_lines)]
pub(crate) fn run_code(command: CodeSubcommand) -> Result<()> {
    match command {
        CodeSubcommand::Init {
            db,
            scan_root,
            repo,
        } => cmd_init(db, scan_root, repo),
        CodeSubcommand::Index {
            db,
            scan_root,
            repo,
        } => cmd_index(db, scan_root, repo),
        CodeSubcommand::Sync {
            db,
            scan_root,
            repo,
        } => cmd_sync(db, scan_root, repo),
        CodeSubcommand::Search {
            query,
            top_k,
            kind,
            lang,
            path_prefix,
            db,
            repo,
        } => cmd_search(query, top_k, kind, lang, path_prefix, db, repo),
        CodeSubcommand::Callers { symbol, depth, db } => cmd_callers(symbol, depth, db),
        CodeSubcommand::Callees { symbol, depth, db } => cmd_callees(symbol, depth, db),
        CodeSubcommand::Path {
            from,
            to,
            top_n,
            depth,
            db,
        } => cmd_path(from, to, top_n, depth, db),
        CodeSubcommand::Cycle { symbol, depth, db } => cmd_cycle(symbol, depth, db),
        CodeSubcommand::Expand {
            symbols,
            kinds,
            depth,
            db,
        } => cmd_expand(symbols, kinds, depth, db),
    }
}

fn code_root(db: &Option<String>) -> String {
    db.clone()
        .unwrap_or_else(|| zlf_config::ZlfConfig::load().db_path)
}

fn repo_id(repo: &Option<String>, scan_root: &str) -> String {
    repo.clone().unwrap_or_else(|| {
        use std::collections::hash_map::DefaultHasher;
        use std::hash::{Hash, Hasher};
        let mut h = DefaultHasher::new();
        scan_root.hash(&mut h);
        format!("code:{:016x}", h.finish())
    })
}

fn canonical_scan_root(raw: &Path) -> Result<PathBuf> {
    std::fs::canonicalize(raw)
        .with_context(|| format!("cannot resolve scan root: {}", raw.display()))
}

/// Build (or rebuild) the code index: import all discovered files then sync.
fn build_index(
    db_root: &str,
    rid: &str,
    scan_root: &Path,
) -> Result<(usize, usize, usize, usize, u128)> {
    let inventory = discover(scan_root, &Default::default());
    let code_root = format!("{db_root}/code-index");
    let mut life = IndexLifecycle::open(&code_root)?;
    let graph = CodeGraph::open(&code_root)?;
    let t = Instant::now();
    for f in &inventory.files {
        let abs = scan_root.join(&f.rel_path);
        let source = std::fs::read(&abs)?;
        life.import_file(f, &source, &[])?;
    }
    let stats = graph.sync(rid, &life)?;
    let elapsed = t.elapsed().as_millis();
    Ok((
        stats.added,
        stats.updated,
        stats.unchanged,
        stats.removed,
        elapsed,
    ))
}

fn cmd_init(db: Option<String>, scan_root: PathBuf, repo: Option<String>) -> Result<()> {
    let root = code_root(&db);
    let scan_str = scan_root.display().to_string();
    let rid = repo_id(&repo, &scan_str);
    let scan_root = canonical_scan_root(&scan_root)?;
    eprintln!("initializing code index at {root} for {rid}");
    let inv = discover(&scan_root, &Default::default());
    eprintln!(
        "discovered {} files, {} warnings",
        inv.files.len(),
        inv.warnings.len()
    );
    let (added, _updated, _unchanged, _removed, elapsed) = build_index(&root, &rid, &scan_root)?;
    let report = serde_json::json!({
        "repo_id": rid,
        "scan_root": scan_root.display().to_string(),
        "files": inv.files.len(),
        "added": added,
        "elapsed_ms": elapsed,
    });
    println!("{}", serde_json::to_string_pretty(&report)?);
    Ok(())
}

fn cmd_index(db: Option<String>, scan_root: PathBuf, repo: Option<String>) -> Result<()> {
    let root = code_root(&db);
    let scan_str = scan_root.display().to_string();
    let rid = repo_id(&repo, &scan_str);
    let scan_root = canonical_scan_root(&scan_root)?;
    eprintln!("full rebuild of code index at {root} for {rid}");
    let inv = discover(&scan_root, &Default::default());
    let (added, updated, unchanged, removed, elapsed) = build_index(&root, &rid, &scan_root)?;
    let report = serde_json::json!({
        "repo_id": rid, "files": inv.files.len(),
        "added": added, "updated": updated,
        "unchanged": unchanged, "removed": removed,
        "elapsed_ms": elapsed,
    });
    println!("{}", serde_json::to_string_pretty(&report)?);
    Ok(())
}

fn cmd_sync(db: Option<String>, scan_root: PathBuf, repo: Option<String>) -> Result<()> {
    let root = code_root(&db);
    let scan_str = scan_root.display().to_string();
    let rid = repo_id(&repo, &scan_str);
    let scan_root = canonical_scan_root(&scan_root)?;
    eprintln!("syncing code index at {root} for {rid}");
    let inv = discover(&scan_root, &Default::default());
    let (added, updated, unchanged, removed, elapsed) = build_index(&root, &rid, &scan_root)?;
    let report = serde_json::json!({
        "repo_id": rid, "files": inv.files.len(),
        "added": added, "updated": updated,
        "unchanged": unchanged, "removed": removed,
        "elapsed_ms": elapsed,
    });
    println!("{}", serde_json::to_string_pretty(&report)?);
    Ok(())
}

fn cmd_search(
    query: String,
    top_k: usize,
    kind: Option<String>,
    lang: Option<String>,
    path_prefix: Option<String>,
    db: Option<String>,
    repo: Option<String>,
) -> Result<()> {
    let root = code_root(&db);
    let graph = CodeGraph::open(format!("{root}/code-index"))
        .context("open code graph (run `zlf code init` first)")?;
    let retrieval = CodeRetrieval::new(graph.storage())?;
    let filters = SearchFilters {
        repo,
        language: lang,
        path_prefix,
        kinds: kind.map(|k| vec![k]).unwrap_or_default(),
    };
    let result = retrieval.search(&query, top_k, &filters, 1_000);
    print_search(&result);
    Ok(())
}

fn cmd_callers(symbol: String, depth: usize, db: Option<String>) -> Result<()> {
    let root = code_root(&db);
    let graph = CodeGraph::open(format!("{root}/code-index")).context("open code graph")?;
    let retrieval = CodeRetrieval::new(graph.storage())?;
    let budgets = CodeBudgets {
        depth,
        ..Default::default()
    };
    let result = retrieval.callers(&symbol, budgets);
    print_reach("callers", &result);
    Ok(())
}

fn cmd_callees(symbol: String, depth: usize, db: Option<String>) -> Result<()> {
    let root = code_root(&db);
    let graph = CodeGraph::open(format!("{root}/code-index")).context("open code graph")?;
    let retrieval = CodeRetrieval::new(graph.storage())?;
    let budgets = CodeBudgets {
        depth,
        ..Default::default()
    };
    let result = retrieval.callees(&symbol, budgets);
    print_reach("callees", &result);
    Ok(())
}

fn cmd_path(
    from: String,
    to: String,
    top_n: usize,
    depth: usize,
    db: Option<String>,
) -> Result<()> {
    let root = code_root(&db);
    let graph = CodeGraph::open(format!("{root}/code-index")).context("open code graph")?;
    let retrieval = CodeRetrieval::new(graph.storage())?;
    let budgets = CodeBudgets {
        depth,
        ..Default::default()
    };
    let result = retrieval.paths(&from, &to, top_n, budgets, false);
    print_result(serde_json::json!({
        "op": "path",
        "answers": result.answers.iter().map(|p| serde_json::json!({"path": p})).collect::<Vec<_>>(),
        "exhausted": exhaustion_json(&result.exhausted),
    }));
    Ok(())
}

fn cmd_cycle(symbol: String, depth: usize, db: Option<String>) -> Result<()> {
    let root = code_root(&db);
    let graph = CodeGraph::open(format!("{root}/code-index")).context("open code graph")?;
    let retrieval = CodeRetrieval::new(graph.storage())?;
    let budgets = CodeBudgets {
        depth,
        ..Default::default()
    };
    let result = retrieval.cycles(&symbol, budgets);
    print_result(serde_json::json!({
        "op": "cycle",
        "answers": result.answers.iter().map(|c| serde_json::json!({"cycle": c})).collect::<Vec<_>>(),
        "exhausted": exhaustion_json(&result.exhausted),
    }));
    Ok(())
}

fn cmd_expand(symbols: String, kinds: String, depth: usize, db: Option<String>) -> Result<()> {
    let root = code_root(&db);
    let graph = CodeGraph::open(format!("{root}/code-index")).context("open code graph")?;
    let retrieval = CodeRetrieval::new(graph.storage())?;
    let budgets = CodeBudgets {
        depth,
        ..Default::default()
    };
    let sym_list: Vec<String> = symbols.split(',').map(|s| s.trim().to_string()).collect();
    let kind_list: Vec<&str> = kinds.split(',').map(str::trim).collect();
    let result = retrieval.expand(&sym_list, &kind_list, budgets);
    print_result(serde_json::json!({
        "op": "expand",
        "answers": result.answers.iter().map(|s| serde_json::json!({"symbol": s})).collect::<Vec<_>>(),
        "exhausted": exhaustion_json(&result.exhausted),
    }));
    Ok(())
}

fn print_search(result: &QueryResult<zlf_codeindex::retrieval::search::Hit>) {
    print_result(serde_json::json!({
        "op": "search",
        "answers": result.answers.iter().map(|h| serde_json::json!({
            "symbol_id": h.symbol_id, "score": h.score
        })).collect::<Vec<_>>(),
        "exhausted": exhaustion_json(&result.exhausted),
    }));
}

fn print_reach(op: &str, result: &QueryResult<String>) {
    print_result(serde_json::json!({
        "op": op,
        "answers": result.answers.iter().map(|s| serde_json::json!({"symbol": s})).collect::<Vec<_>>(),
        "exhausted": exhaustion_json(&result.exhausted),
    }));
}

fn print_result(value: serde_json::Value) {
    println!("{}", serde_json::to_string_pretty(&value).unwrap());
}

fn exhaustion_json(exhausted: &[zlf_codeindex::Exhaustion]) -> Vec<serde_json::Value> {
    exhausted
        .iter()
        .map(|e| serde_json::json!(e.as_str()))
        .collect()
}
