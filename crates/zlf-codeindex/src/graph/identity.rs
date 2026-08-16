//! Stable, content-derived code-graph identities.

use crate::blob::sha256_hex;
use crate::symbol::SourceRange;

fn hash(namespace: &str, parts: &[&str]) -> String {
    let mut joined = String::new();
    for (i, part) in parts.iter().enumerate() {
        if i > 0 {
            joined.push('\u{1f}');
        }
        joined.push_str(part);
    }
    let hex = sha256_hex(joined.as_bytes());
    format!("code:{namespace}:{hex}")
}

/// File node identity: stable across unchanged re-imports.
pub fn file_id(repo_id: &str, rel_path: &str) -> String {
    hash("file", &[repo_id, rel_path])
}

/// Per-file module node identity (module scope of one file).
pub fn module_id(repo_id: &str, rel_path: &str) -> String {
    hash("module", &[repo_id, rel_path])
}

/// Symbol definition identity. Scope + kind + name + signature distinguish
/// repositories, languages, scopes, and (with the overload index) overloads.
pub fn symbol_id(
    repo_id: &str,
    module: &str,
    enclosing: &str,
    kind: &str,
    name: &str,
    signature: &str,
) -> String {
    hash(
        "symbol",
        &[repo_id, module, enclosing, kind, name, signature],
    )
}

/// Occurrence edge identity: independent per evidence item.
pub fn occurrence_id(
    source: &str,
    kind: &str,
    target: &str,
    range: Option<&SourceRange>,
) -> String {
    let range_key = range.map(|r| format!("{}-{}", r.start.byte, r.end.byte));
    hash(
        "occ",
        &[source, kind, target, range_key.as_deref().unwrap_or("")],
    )
}

/// Contract node identity (cross-repo/language shared contract).
pub fn contract_id(name: &str) -> String {
    hash("contract", &[name])
}

/// Unresolved external symbol node identity.
pub fn external_id(repo_id: &str, name: &str) -> String {
    hash("external", &[repo_id, name])
}

/// Adjacency projection edge identity (deduplicated (source, kind, target)).
pub fn adjacency_id(source: &str, kind: &str, target: &str) -> String {
    hash("adj", &[source, kind, target])
}

/// Adjacency projection key suffix used for persistence decisions.
pub fn adjacency_key(source: &str, kind: &str, target: &str) -> String {
    format!("{source}|{kind}|{target}")
}
