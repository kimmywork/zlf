//! Discovery: gitignore semantics, nested repos, binary/oversize/symlink
//! policies, and language detection.

use std::fs;
use zlf_codeindex::{discover, DiscoveryOptions, Language, WarningKind};

fn write(root: &std::path::Path, rel: &str, content: &[u8]) {
    let path = root.join(rel);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, content).unwrap();
}

#[test]
fn gitignore_semantics() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, ".gitignore", b"*.log\nbuild/\n");
    write(root, "src/lib.rs", b"pub fn f() {}\n");
    write(root, "src/a.log", b"junk\n");
    write(root, "build/generated.rs", b"pub fn g() {}\n");
    write(root, "notes.md", b"# notes\n");

    let inv = discover(root, &DiscoveryOptions::default());
    let rels: Vec<String> = inv
        .files
        .iter()
        .map(|f| f.rel_path.to_string_lossy().to_string())
        .collect();

    assert!(rels.contains(&"src/lib.rs".to_string()));
    assert!(rels.contains(&"notes.md".to_string()));
    assert!(!rels.iter().any(|r| r.contains("a.log")));
    assert!(!rels.iter().any(|r| r.contains("generated.rs")));

    let lib = inv
        .files
        .iter()
        .find(|f| f.rel_path == std::path::Path::new("src/lib.rs"))
        .unwrap();
    assert_eq!(lib.language, Some(Language::Rust));
}

#[test]
fn nested_repo_is_detected_and_excluded() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "top.rs", b"fn main() {}\n");
    fs::create_dir_all(root.join("sub/.git")).unwrap();
    write(root, "sub/inner.rs", b"fn inner() {}\n");

    let inv = discover(root, &DiscoveryOptions::default());

    assert_eq!(inv.repositories.len(), 2, "root + nested repo");
    assert!(
        inv.files
            .iter()
            .any(|f| f.rel_path == std::path::Path::new("top.rs")),
        "top-level file indexed"
    );
    assert!(
        !inv.files
            .iter()
            .any(|f| f.rel_path.to_string_lossy().contains("inner.rs")),
        "nested repo files excluded from parent walk"
    );
    assert!(
        inv.warnings
            .iter()
            .any(|w| w.kind == WarningKind::NestedRepository),
        "nested repo reported"
    );
}

#[test]
fn binary_and_oversize_are_excluded() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "data.bin", b"\x00\x01\x02\x03");
    write(root, "big.py", b"x = 1\n");

    let options = DiscoveryOptions {
        max_file_bytes: 4,
        ..Default::default()
    };
    let inv = discover(root, &options);

    assert!(
        inv.warnings.iter().any(|w| w.kind == WarningKind::Binary),
        "binary file reported"
    );
    assert!(
        inv.warnings.iter().any(|w| w.kind == WarningKind::Oversize),
        "oversize file reported"
    );
    assert!(inv.files.is_empty(), "no unsafe files indexed");
}

#[test]
fn symlinks_are_not_followed() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "real.rs", b"fn real() {}\n");
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(root.join("real.rs"), root.join("link.rs")).unwrap();
        let inv = discover(root, &DiscoveryOptions::default());
        assert!(
            inv.warnings.iter().any(|w| w.kind == WarningKind::Symlink),
            "symlink reported"
        );
        assert!(
            !inv.files
                .iter()
                .any(|f| f.rel_path == std::path::Path::new("link.rs")),
            "symlinked file not indexed"
        );
    }
}

#[test]
fn repository_identity_stable_from_path() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "a.rs", b"fn a() {}\n");
    let inv1 = discover(root, &DiscoveryOptions::default());
    let inv2 = discover(root, &DiscoveryOptions::default());
    assert_eq!(
        inv1.repositories, inv2.repositories,
        "identity stable across scans"
    );
    assert!(
        inv1.repositories[0].as_str().starts_with("repo:"),
        "durable internal id, no repo modification"
    );
    // No `.git` was created inside the repository.
    assert!(!root.join(".git").exists());
}
