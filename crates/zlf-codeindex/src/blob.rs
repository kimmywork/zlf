//! Content-addressed, zstd-compressed blob store.

use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::fmt::Write as _;
use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

const COMPRESSION_LEVEL: i32 = 3;

/// SHA-256 hex of raw bytes (source fingerprints and repository identity).
pub fn sha256_hex(data: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(data);
    hex(&hasher.finalize())
}

fn hex(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        let _ = write!(&mut s, "{b:02x}");
    }
    s
}

fn decode_hex(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) {
        return None;
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok())
        .collect()
}

/// A content-addressed blob identity: SHA-256 of the raw (uncompressed) bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BlobId([u8; 32]);

impl BlobId {
    /// Identity of the given raw content.
    pub fn from_content(content: &[u8]) -> Self {
        let mut hasher = Sha256::new();
        hasher.update(content);
        BlobId(hasher.finalize().into())
    }

    /// Parse a hex identity (from persistence or diagnostics).
    pub fn from_hex(hex_str: &str) -> Option<Self> {
        let bytes = decode_hex(hex_str)?;
        let arr: [u8; 32] = bytes.try_into().ok()?;
        Some(BlobId(arr))
    }

    /// Lowercase hex representation.
    pub fn hex(&self) -> String {
        hex(&self.0)
    }

    /// Stable key used when integrated with the graph store.
    pub fn key(&self) -> String {
        format!("code:blob:{}", self.hex())
    }
}

/// On-disk content-addressed blob store: `root/<aa>/<rest>` zstd files.
///
/// Publications are atomic (temp file + rename); reads verify the SHA-256 of
/// the decompressed bytes. Garbage collection removes unreferenced blobs.
pub struct BlobStore {
    root: PathBuf,
}

impl BlobStore {
    pub fn open(root: impl Into<PathBuf>) -> io::Result<Self> {
        let root = root.into();
        fs::create_dir_all(&root)?;
        Ok(BlobStore { root })
    }

    /// Store content (deduplicated) and return its identity.
    pub fn put(&self, content: &[u8]) -> io::Result<BlobId> {
        let id = BlobId::from_content(content);
        let path = self.path_for(&id);
        if path.exists() {
            return Ok(id);
        }
        let compressed =
            zstd::stream::encode_all(content, COMPRESSION_LEVEL).map_err(io::Error::other)?;
        atomic_write(&path, &compressed)?;
        Ok(id)
    }

    /// Read a blob and verify its identity (reopen checksum validation).
    pub fn get(&self, id: &BlobId) -> io::Result<Vec<u8>> {
        let compressed = fs::read(self.path_for(id))?;
        let content = zstd::stream::decode_all(&compressed[..]).map_err(io::Error::other)?;
        if &BlobId::from_content(&content) != id {
            return Err(io::Error::new(
                ErrorKind::InvalidData,
                format!("blob checksum mismatch for {}", id.hex()),
            ));
        }
        Ok(content)
    }

    /// Whether a blob exists on disk.
    pub fn contains(&self, id: &BlobId) -> bool {
        self.path_for(id).exists()
    }

    /// Remove every blob not in `live` (generation-safe garbage collection).
    pub fn collect_garbage(&self, live: &HashSet<BlobId>) -> io::Result<usize> {
        let mut removed = 0;
        for shard in fs::read_dir(&self.root)? {
            let shard_path = shard?.path();
            if !shard_path.is_dir() {
                continue;
            }
            let Some(shard_name) = shard_path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            for entry in fs::read_dir(&shard_path)? {
                let path = entry?.path();
                let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                    continue;
                };
                let hex_id = format!("{shard_name}{name}");
                if let Some(id) = BlobId::from_hex(&hex_id) {
                    if !live.contains(&id) {
                        fs::remove_file(&path)?;
                        removed += 1;
                    }
                }
            }
        }
        Ok(removed)
    }

    /// All blob ids present on disk.
    pub fn all_ids(&self) -> io::Result<Vec<BlobId>> {
        let mut ids = Vec::new();
        for shard in fs::read_dir(&self.root)? {
            let shard_path = shard?.path();
            if !shard_path.is_dir() {
                continue;
            }
            let Some(shard_name) = shard_path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            for entry in fs::read_dir(&shard_path)? {
                let path = entry?.path();
                if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                    let hex_id = format!("{shard_name}{name}");
                    if let Some(id) = BlobId::from_hex(&hex_id) {
                        ids.push(id);
                    }
                }
            }
        }
        Ok(ids)
    }

    fn path_for(&self, id: &BlobId) -> PathBuf {
        let h = id.hex();
        self.root.join(&h[..2]).join(&h[2..])
    }
}

fn atomic_write(path: &Path, data: &[u8]) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, data)?;
    fs::rename(&tmp, path)
}
