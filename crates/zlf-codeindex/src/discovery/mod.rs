//! Zero-configuration scan-root bootstrap: discovery, policies, identity.

mod identity;
mod inspect;

use crate::language::Language;
use identity::repository_id;
use inspect::inspect_file;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// Default per-file size ceiling before a file is treated as oversized.
pub const DEFAULT_MAX_FILE_BYTES: u64 = 1_048_576;

/// Explicit, bounded discovery policies.
#[derive(Debug, Clone)]
pub struct DiscoveryOptions {
    pub max_file_bytes: u64,
    pub follow_symlinks: bool,
    pub respect_gitignore: bool,
}

impl Default for DiscoveryOptions {
    fn default() -> Self {
        DiscoveryOptions {
            max_file_bytes: DEFAULT_MAX_FILE_BYTES,
            follow_symlinks: false,
            respect_gitignore: true,
        }
    }
}

/// A durable internal repository identity, derived without modifying the repo.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct RepositoryId(pub String);

impl RepositoryId {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// A discovered source file, relative to the scan root.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileRef {
    pub rel_path: PathBuf,
    pub language: Option<Language>,
    pub size_bytes: u64,
}

/// Categorised, bounded discovery warning.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WarningKind {
    Binary,
    Oversize,
    Symlink,
    UnsupportedLanguage,
    InvalidUtf8,
    NestedRepository,
    IoError,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveryWarning {
    pub kind: WarningKind,
    pub path: PathBuf,
    pub message: String,
}

/// The inspectable result of a scan: repositories, files, and warnings.
#[derive(Debug, Clone)]
pub struct DiscoveryInventory {
    pub repositories: Vec<RepositoryId>,
    pub files: Vec<FileRef>,
    pub warnings: Vec<DiscoveryWarning>,
}

/// Scan `root` with the given policies. Requires no manifest.
pub fn discover(root: &Path, options: &DiscoveryOptions) -> DiscoveryInventory {
    let root = absolute(root);
    let mut inventory = DiscoveryInventory {
        repositories: vec![repository_id(&root)],
        files: Vec::new(),
        warnings: Vec::new(),
    };

    let nested: Arc<Mutex<Vec<PathBuf>>> = Arc::new(Mutex::new(Vec::new()));
    let walker = build_walker(&root, options, nested.clone());
    collect_entries(&root, options, walker, &mut inventory);
    record_nested_repos(&mut inventory, &nested);

    inventory.files.sort_by(|a, b| a.rel_path.cmp(&b.rel_path));
    inventory
}

/// Configure the single-threaded ignore walker, pruning nested repositories.
fn build_walker(
    root: &Path,
    options: &DiscoveryOptions,
    nested: Arc<Mutex<Vec<PathBuf>>>,
) -> ignore::Walk {
    let mut builder = ignore::WalkBuilder::new(root);
    builder.hidden(true); // skip dotfiles (`.git`, `.gitignore`, ...)
    builder.git_ignore(options.respect_gitignore);
    builder.git_global(options.respect_gitignore);
    builder.git_exclude(options.respect_gitignore);
    builder.require_git(false);
    builder.follow_links(options.follow_symlinks);
    builder.threads(1); // deterministic single-threaded walk for stable output

    let root = root.to_path_buf();
    builder.filter_entry(move |entry| {
        let p = entry.path();
        if p == root.as_path() {
            return true;
        }
        let is_dir = entry.file_type().map(|t| t.is_dir()).unwrap_or(false);
        if is_dir && p.join(".git").exists() {
            nested.lock().unwrap().push(p.to_path_buf());
            return false;
        }
        true
    });
    builder.build()
}

fn collect_entries(
    root: &Path,
    options: &DiscoveryOptions,
    walker: ignore::Walk,
    inventory: &mut DiscoveryInventory,
) {
    for result in walker {
        let entry = match result {
            Ok(entry) => entry,
            Err(err) => {
                inventory.warnings.push(DiscoveryWarning {
                    kind: WarningKind::IoError,
                    path: root.to_path_buf(),
                    message: err.to_string(),
                });
                continue;
            }
        };

        let Some(ft) = entry.file_type() else {
            continue;
        };
        if ft.is_symlink() {
            inventory.warnings.push(DiscoveryWarning {
                kind: WarningKind::Symlink,
                path: entry.path().to_path_buf(),
                message: "symlink not followed".to_string(),
            });
            continue;
        }
        if !ft.is_file() {
            continue;
        }
        if let Some(file_ref) = inspect_file(entry.path(), root, options, &mut inventory.warnings) {
            inventory.files.push(file_ref);
        }
    }
}

fn record_nested_repos(inventory: &mut DiscoveryInventory, nested: &Mutex<Vec<PathBuf>>) {
    for nested_root in nested.lock().unwrap().iter() {
        inventory.repositories.push(repository_id(nested_root));
        inventory.warnings.push(DiscoveryWarning {
            kind: WarningKind::NestedRepository,
            path: nested_root.clone(),
            message: "nested repository detected and excluded from parent walk".to_string(),
        });
    }
}

fn absolute(path: &Path) -> PathBuf {
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .map(|cwd| cwd.join(path))
            .unwrap_or_else(|_| path.to_path_buf())
    }
}
