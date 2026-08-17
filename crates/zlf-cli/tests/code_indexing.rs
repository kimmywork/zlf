//! Code-indexing integration tests: CLI subcommands and HTTP/JSON protocol.
//!
//! These tests exercise the `zlf code` CLI commands and the `code_init` /
//! `code_sync` / `code_query` JSON-over-STDIO commands end-to-end, verifying
//! the wiring from entry point to `zlf-codeindex` engine.

#![allow(clippy::needless_borrow)]

use std::io::Write;
use std::process::Command;
use tempfile::TempDir;

/// Write a Python source file into a directory tree.
fn write_source(root: &std::path::Path, rel: &str, content: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, content).unwrap();
}

// ---------------------------------------------------------------------------
// JSON-over-STDIO helpers (follow the same pattern as integration_test.rs)
// ---------------------------------------------------------------------------

fn run_zlf_json(request: &str) -> (String, bool) {
    let mut child = Command::new("cargo")
        .args(["run", "-p", "zlf-cli"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("Failed to spawn zlf-cli");

    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(request.as_bytes()).unwrap();
        stdin.flush().unwrap();
    }
    let output = child.wait_with_output().unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    (stdout.trim().to_string(), output.status.success())
}

// ---------------------------------------------------------------------------
// CLI subcommand helpers
// ---------------------------------------------------------------------------

fn run_zlf_code<I, S>(args: I) -> (String, bool)
where
    I: IntoIterator<Item = S>,
    S: AsRef<std::ffi::OsStr>,
{
    let output = Command::new("cargo")
        .arg("run")
        .arg("-p")
        .arg("zlf-cli")
        .arg("--")
        .args(args)
        .output()
        .expect("spawn zlf code");
    (
        String::from_utf8_lossy(&output.stdout).trim().to_string(),
        output.status.success(),
    )
}

// ---------------------------------------------------------------------------
// HTTP/JSON protocol tests (code_init, code_sync, code_query)
// ---------------------------------------------------------------------------

#[test]
fn code_init_via_json() {
    let dir = TempDir::new().unwrap();
    let db = dir.path().join("db");
    let src = dir.path().join("src");
    write_source(&src, "main.py", "def hello():\n    return 'hi'\n");

    let req = serde_json::json!({
        "command": "code_init",
        "path": db.display().to_string(),
        "scan_root": src.display().to_string(),
    });
    let (stdout, ok) = run_zlf_json(&req.to_string());
    assert!(ok, "code_init should succeed: {stdout}");
    let resp: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(resp["type"], "success", "code_init response: {}", resp);
    assert_eq!(resp["data"]["op"], "code_index");
    assert!(resp["data"]["files"].as_u64().unwrap() >= 1);
}

#[test]
fn code_sync_incremental_via_json() {
    let dir = TempDir::new().unwrap();
    let db = dir.path().join("db");
    let src = dir.path().join("src");
    write_source(&src, "a.py", "def alpha():\n    pass\n");

    // Initial build.
    let req = serde_json::json!({
        "command": "code_init",
        "path": db.display().to_string(),
        "scan_root": src.display().to_string(),
    });
    run_zlf_json(&req.to_string());

    // Add a file and sync.
    write_source(&src, "b.py", "def beta():\n    pass\n");
    let req = serde_json::json!({
        "command": "code_sync",
        "path": db.display().to_string(),
        "scan_root": src.display().to_string(),
    });
    let (stdout, ok) = run_zlf_json(&req.to_string());
    assert!(ok, "code_sync should succeed: {stdout}");
    let resp: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(resp["type"], "success");
    assert_eq!(resp["data"]["op"], "code_sync");
    assert!(resp["data"]["added"].as_u64().unwrap() >= 1);
}

#[test]
fn code_query_after_init_via_json() {
    let dir = TempDir::new().unwrap();
    let db = dir.path().join("db");
    let src = dir.path().join("src");
    write_source(&src, "calc.py", "def calculate():\n    return 1\n");

    let init = serde_json::json!({
        "command": "code_init",
        "path": db.display().to_string(),
        "scan_root": src.display().to_string(),
    });
    let (stdout, ok) = run_zlf_json(&init.to_string());
    assert!(ok, "init failed: {stdout}");

    // BM25 symbol search.
    let query = serde_json::json!({
        "command": "code_query",
        "path": db.display().to_string(),
        "query": { "op": "search", "query": "calculate", "top_k": 5 },
    });
    let (stdout, ok) = run_zlf_json(&query.to_string());
    assert!(ok, "code_query should succeed: {stdout}");
    let resp: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(resp["type"], "success");
    let answers = resp["data"]["answers"].as_array().unwrap();
    assert!(!answers.is_empty(), "search should find calculate");
}

#[test]
fn cli_code_init() {
    let dir = TempDir::new().unwrap();
    let db = dir.path().join("db");
    let src = dir.path().join("src");
    write_source(&src, "main.py", "def hello():\n    pass\n");

    let (stdout, ok) = run_zlf_code([
        "code",
        "init",
        "--db",
        db.to_str().unwrap(),
        "--scan-root",
        src.to_str().unwrap(),
    ]);
    assert!(ok, "zlf code init should succeed: {stdout}");
    let resp: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    assert!(resp["files"].as_u64().unwrap() >= 1);
    assert!(resp["added"].as_u64().unwrap() >= 1);
}

#[test]
fn cli_code_sync_incremental() {
    let dir = TempDir::new().unwrap();
    let db = dir.path().join("db");
    let src = dir.path().join("src");
    write_source(&src, "a.py", "def a():\n    pass\n");

    // Initial build.
    run_zlf_code([
        "code",
        "init",
        "--db",
        db.to_str().unwrap(),
        "--scan-root",
        src.to_str().unwrap(),
    ]);

    // Add file and sync.
    write_source(&src, "b.py", "def b():\n    pass\n");
    let (stdout, ok) = run_zlf_code([
        "code",
        "sync",
        "--db",
        db.to_str().unwrap(),
        "--scan-root",
        src.to_str().unwrap(),
    ]);
    assert!(ok, "zlf code sync should succeed: {stdout}");
    let resp: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    assert!(resp["added"].as_u64().unwrap() >= 1);
}

#[allow(clippy::too_many_lines)]
#[test]
fn cli_code_search() {
    let dir = TempDir::new().unwrap();
    let db = dir.path().join("db");
    let src = dir.path().join("src");
    write_source(
        &src,
        "util.py",
        "def parse_json(text):\n    import json\n    return json.loads(text)\n",
    );

    run_zlf_code([
        "code",
        "init",
        "--db",
        db.to_str().unwrap(),
        "--scan-root",
        src.to_str().unwrap(),
    ]);

    let (stdout, ok) = run_zlf_code([
        "code",
        "search",
        "parse",
        "--db",
        db.to_str().unwrap(),
        "--top-k",
        "5",
    ]);
    assert!(ok, "zlf code search should succeed: {stdout}");
    let resp: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(resp["op"], "search");
    let answers = resp["answers"].as_array().unwrap();
    assert!(!answers.is_empty(), "search should find parse_json");
    assert!(answers[0]["symbol_id"]
        .as_str()
        .unwrap()
        .starts_with("code:symbol:"));
}

#[allow(clippy::too_many_lines)]
#[test]
fn cli_code_callers() {
    let dir = TempDir::new().unwrap();
    let db = dir.path().join("db");
    let src = dir.path().join("src");
    write_source(
        &src,
        "main.py",
        "def helper():\n    pass\n\ndef main():\n    helper()\n",
    );

    run_zlf_code([
        "code",
        "init",
        "--db",
        db.to_str().unwrap(),
        "--scan-root",
        src.to_str().unwrap(),
    ]);

    // Find helper's id via search.
    let (stdout, _) = run_zlf_code(["code", "search", "helper", "--db", db.to_str().unwrap()]);
    let resp: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    let helper_id = resp["answers"][0]["symbol_id"].as_str().unwrap();

    // Callers of helper.
    let (stdout, ok) = run_zlf_code([
        "code",
        "callers",
        helper_id,
        "--db",
        db.to_str().unwrap(),
        "--depth",
        "8",
    ]);
    assert!(ok, "callers should succeed: {stdout}");
    let resp: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(resp["op"], "callers");
    let symbols: Vec<&str> = resp["answers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["symbol_id"].as_str().unwrap())
        .collect();
    // main calls helper transitively.
    assert!(
        !symbols.is_empty(),
        "callers should list symbols reachable from helper"
    );
}

#[test]
fn cli_code_cycle() {
    let dir = TempDir::new().unwrap();
    let db = dir.path().join("db");
    let src = dir.path().join("src");
    write_source(
        &src,
        "mutual.py",
        "def x():\n    y()\n\ndef y():\n    x()\n",
    );

    run_zlf_code([
        "code",
        "init",
        "--db",
        db.to_str().unwrap(),
        "--scan-root",
        src.to_str().unwrap(),
    ]);

    // Find x's id.
    let (stdout, _) = run_zlf_code(["code", "search", "x", "--db", db.to_str().unwrap()]);
    let resp: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    let x_id = resp["answers"][0]["symbol_id"].as_str().unwrap();

    let (stdout, ok) = run_zlf_code(["code", "cycle", x_id, "--db", db.to_str().unwrap()]);
    assert!(ok, "cycle should succeed: {stdout}");
    let resp: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(resp["op"], "cycle");
    assert!(
        !resp["answers"].as_array().unwrap().is_empty(),
        "cycle between x and y should be detected"
    );
}

#[test]
fn cli_code_init_missing_scan_root_fails() {
    let dir = TempDir::new().unwrap();
    let db = dir.path().join("db");

    let (_, ok) = run_zlf_code([
        "code",
        "init",
        "--db",
        db.to_str().unwrap(),
        "--scan-root",
        "/nonexistent/scan/root",
    ]);
    assert!(!ok, "init with missing scan root should fail");
}

#[test]
fn cli_code_search_before_init_returns_empty() {
    let dir = TempDir::new().unwrap();
    let db = dir.path().join("db");

    // Searching before init: the graph opens empty, returns no results.
    let (stdout, ok) = run_zlf_code(["code", "search", "anything", "--db", db.to_str().unwrap()]);
    assert!(ok, "search before init should not crash");
    let resp: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    assert!(resp["answers"].as_array().unwrap().is_empty());
}
