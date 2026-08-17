use zlf_codeindex::{CodeGraph, CodeRetrieval, IndexLifecycle};

use crate::protocol::Response;

fn open_code_root(db_path: &str) -> Result<(IndexLifecycle, CodeGraph), String> {
    let code_root = format!("{db_path}/code-index");
    let life = IndexLifecycle::open(&code_root).map_err(|e| e.to_string())?;
    let graph = CodeGraph::open(&code_root).map_err(|e| e.to_string())?;
    Ok((life, graph))
}

fn canonical_root(scan_root: &str) -> Result<std::path::PathBuf, String> {
    std::fs::canonicalize(std::path::Path::new(scan_root))
        .map_err(|e| format!("invalid scan root: {e}"))
}

fn import_inventory(
    life: &mut IndexLifecycle,
    scan_root: &std::path::Path,
    inventory: &zlf_codeindex::DiscoveryInventory,
) -> Vec<String> {
    let mut warnings = Vec::new();
    for f in &inventory.files {
        let abs = scan_root.join(&f.rel_path);
        match std::fs::read(&abs) {
            Ok(src) => {
                let _ = life.import_file(f, &src, &[]);
            }
            Err(e) => warnings.push(format!("{}: {}", f.rel_path.display(), e)),
        }
    }
    warnings
}

/// Build (or rebuild) a code index: discover → import → sync.
#[allow(clippy::too_many_lines)]
fn build_code_index(db_path: &str, scan_root: &str, repo_id: Option<&str>, full: bool) -> Response {
    let rid = repo_id
        .map(String::from)
        .unwrap_or_else(|| format!("code:{db_path}"));
    let canonical = match canonical_root(scan_root) {
        Ok(p) => p,
        Err(e) => {
            return Response::Error {
                code: "INVALID_SCAN_ROOT".into(),
                message: e,
            }
        }
    };
    let inventory = zlf_codeindex::discover(&canonical, &Default::default());
    let (mut life, graph) = match open_code_root(db_path) {
        Ok(v) => v,
        Err(e) => {
            return Response::Error {
                code: "CODE_OPEN_FAILED".into(),
                message: e,
            }
        }
    };
    let warnings = import_inventory(&mut life, &canonical, &inventory);
    match graph.sync(&rid, &life) {
        Ok(stats) => Response::Success {
            data: serde_json::json!({
                "op": if full { "code_index" } else { "code_sync" },
                "repo_id": rid,
                "files": inventory.files.len(),
                "added": stats.added,
                "updated": stats.updated,
                "unchanged": stats.unchanged,
                "removed": stats.removed,
                "warnings": warnings,
            }),
        },
        Err(e) => Response::Error {
            code: "CODE_SYNC_FAILED".into(),
            message: e.to_string(),
        },
    }
}

/// Execute a CodeQuery JSON request against the code graph.
fn handle_code_query(db_path: &str, query: &serde_json::Value) -> Response {
    let code_root = format!("{db_path}/code-index");
    let graph = match CodeGraph::open(&code_root) {
        Ok(g) => g,
        Err(e) => {
            return Response::Error {
                code: "CODE_OPEN_FAILED".into(),
                message: e.to_string(),
            }
        }
    };
    let retrieval = match CodeRetrieval::new(graph.storage()) {
        Ok(r) => r,
        Err(e) => {
            return Response::Error {
                code: "CODE_RETRIEVAL_FAILED".into(),
                message: e.to_string(),
            }
        }
    };
    match retrieval.execute_json(&query.to_string()) {
        Ok(result) => Response::Success { data: result },
        Err(e) => Response::Error {
            code: "CODE_QUERY_FAILED".into(),
            message: e.to_string(),
        },
    }
}

/// Dispatch code_init / code_index / code_sync / code_query requests.
/// Uses the request's optional `path` field, falling back to `default_db`.
#[allow(clippy::too_many_lines)]
pub(crate) async fn handle_code_request(
    request: &crate::protocol::Request,
    default_db: &str,
) -> Option<Response> {
    match request {
        crate::protocol::Request::CodeInit {
            path,
            scan_root,
            repo_id,
        } => {
            let db = path.as_deref().unwrap_or(default_db);
            Some(build_code_index(db, scan_root, repo_id.as_deref(), true))
        }
        crate::protocol::Request::CodeIndex {
            path,
            scan_root,
            repo_id,
        } => {
            let db = path.as_deref().unwrap_or(default_db);
            Some(build_code_index(db, scan_root, repo_id.as_deref(), true))
        }
        crate::protocol::Request::CodeSync {
            path,
            scan_root,
            repo_id,
        } => {
            let db = path.as_deref().unwrap_or(default_db);
            Some(build_code_index(db, scan_root, repo_id.as_deref(), false))
        }
        crate::protocol::Request::CodeQuery { path, query } => {
            let db = path.as_deref().unwrap_or(default_db);
            Some(handle_code_query(db, query))
        }
        _ => None,
    }
}
