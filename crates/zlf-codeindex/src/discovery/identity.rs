//! Repository identity derivation from git signals or canonical paths.

use super::RepositoryId;
use crate::blob::sha256_hex;
use std::fs;
use std::path::{Path, PathBuf};

pub(super) fn repository_id(root: &Path) -> RepositoryId {
    if let Some(remote) = git_origin_remote(root) {
        return RepositoryId(format!("repo:{}", sha256_hex(remote.as_bytes())));
    }
    let canonical = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    RepositoryId(format!(
        "repo:{}",
        sha256_hex(canonical.to_string_lossy().as_bytes())
    ))
}

/// Read the `origin` remote URL from a `.git` directory or worktree file.
fn git_origin_remote(root: &Path) -> Option<String> {
    let config_dir = resolve_config_dir(root)?;
    parse_origin_remote(&config_dir)
}

fn resolve_config_dir(root: &Path) -> Option<PathBuf> {
    let git_path = root.join(".git");
    if git_path.is_dir() {
        return Some(git_path);
    }
    if !git_path.is_file() {
        return None;
    }
    // Worktree/submodule: `.git` is a file pointing at the git dir.
    let content = fs::read_to_string(&git_path).ok()?;
    let dir = content
        .lines()
        .find_map(|l| l.strip_prefix("gitdir:"))?
        .trim();
    if dir.starts_with('.') {
        Some(root.join(dir))
    } else {
        Some(PathBuf::from(dir))
    }
}

fn parse_origin_remote(config_dir: &Path) -> Option<String> {
    let config = fs::read_to_string(config_dir.join("config")).ok()?;
    let mut in_origin = false;
    for line in config.lines() {
        let line = line.trim();
        if line.starts_with("[remote \"origin\"]") || line.starts_with("[remote 'origin']") {
            in_origin = true;
            continue;
        }
        if line.starts_with('[') {
            in_origin = false;
            continue;
        }
        if in_origin {
            if let Some(url) = line.strip_prefix("url") {
                let url = url.trim_start_matches('=').trim();
                if !url.is_empty() {
                    return Some(url.to_string());
                }
            }
        }
    }
    None
}
