//! Blob store: dedupe, reopen checksum validation, GC, idempotence.

use std::collections::HashSet;
use std::fs;
use zlf_codeindex::{BlobId, BlobStore};

fn temp() -> tempfile::TempDir {
    tempfile::tempdir().expect("tempdir")
}

#[test]
fn dedupe_and_roundtrip() {
    let dir = temp();
    let store = BlobStore::open(dir.path().join("blobs")).unwrap();

    let a = store.put(b"hello world").unwrap();
    let b = store.put(b"hello world").unwrap();
    let c = store.put(b"different").unwrap();

    assert_eq!(a, b, "same content -> same id (dedupe)");
    assert_ne!(a, c);

    assert_eq!(store.get(&a).unwrap(), b"hello world");
    assert_eq!(store.get(&c).unwrap(), b"different");
    assert_eq!(store.put(b"hello world").unwrap(), a, "re-put is a no-op");
}

#[test]
fn reopen_checksum_validation() {
    let dir = temp();
    let blobs_dir = dir.path().join("blobs");
    let id = {
        let store = BlobStore::open(&blobs_dir).unwrap();
        store.put(b"some source bytes").unwrap()
    };
    assert_eq!(BlobId::from_content(b"some source bytes"), id);

    // Corrupt the stored bytes in place.
    let hex = id.hex();
    let path = blobs_dir.join(&hex[..2]).join(&hex[2..]);
    fs::write(&path, b"corrupted compressed bytes").unwrap();

    let store = BlobStore::open(&blobs_dir).unwrap();
    assert!(
        store.get(&id).is_err(),
        "reopen must fail checksum validation"
    );
}

#[test]
fn gc_keeps_referenced_blobs() {
    let dir = temp();
    let store = BlobStore::open(dir.path().join("blobs")).unwrap();

    let keep = store.put(b"keep me").unwrap();
    let drop = store.put(b"drop me").unwrap();
    let also_keep = store.put(b"also keep").unwrap();

    let mut live = HashSet::new();
    live.insert(keep);
    live.insert(also_keep);

    let removed = store.collect_garbage(&live).unwrap();
    assert_eq!(removed, 1);
    assert!(!store.contains(&drop), "unreferenced blob removed");
    assert!(store.contains(&keep));
    assert!(store.contains(&also_keep));
}

#[test]
fn key_format_is_stable() {
    let id = BlobId::from_content(b"abc");
    assert!(id.key().starts_with("code:blob:"));
    assert_eq!(id.hex().len(), 64);
    assert_eq!(BlobId::from_hex(&id.hex()), Some(id));
}
