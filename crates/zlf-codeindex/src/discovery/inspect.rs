//! File inspection: size/binary/encoding policy and language detection.

use super::{DiscoveryOptions, DiscoveryWarning, FileRef, WarningKind};
use crate::language::Language;
use std::fs;
use std::io::Read;
use std::path::Path;

/// Bytes read from the head of a file for language/binary/encoding sniffing.
const HEAD_BYTES: usize = 8192;

pub(super) fn inspect_file(
    path: &Path,
    root: &Path,
    options: &DiscoveryOptions,
    warnings: &mut Vec<DiscoveryWarning>,
) -> Option<FileRef> {
    let metadata = fs::metadata(path).ok()?;
    let size_bytes = metadata.len();
    if size_bytes > options.max_file_bytes {
        warnings.push(DiscoveryWarning {
            kind: WarningKind::Oversize,
            path: path.to_path_buf(),
            message: format!(
                "{size_bytes} bytes exceeds limit {}",
                options.max_file_bytes
            ),
        });
        return None;
    }

    let head = read_head(path, size_bytes, warnings)?;

    if head.contains(&0) {
        warnings.push(DiscoveryWarning {
            kind: WarningKind::Binary,
            path: path.to_path_buf(),
            message: "binary file excluded".to_string(),
        });
        return None;
    }

    let language = warn_policies(path, &head, warnings);
    let rel_path = path.strip_prefix(root).unwrap_or(path).to_path_buf();
    Some(FileRef {
        rel_path,
        language,
        size_bytes,
    })
}

fn warn_policies(
    path: &Path,
    head: &[u8],
    warnings: &mut Vec<DiscoveryWarning>,
) -> Option<Language> {
    if std::str::from_utf8(head).is_err() {
        warnings.push(DiscoveryWarning {
            kind: WarningKind::InvalidUtf8,
            path: path.to_path_buf(),
            message: "non-UTF-8 encoding (indexed lossily)".to_string(),
        });
    }
    let language = Language::detect(path, head);
    if language.is_none() {
        warnings.push(DiscoveryWarning {
            kind: WarningKind::UnsupportedLanguage,
            path: path.to_path_buf(),
            message: "no supported language".to_string(),
        });
    }
    language
}

fn read_head(
    path: &Path,
    size_bytes: u64,
    warnings: &mut Vec<DiscoveryWarning>,
) -> Option<Vec<u8>> {
    let mut head = vec![0u8; HEAD_BYTES.min(size_bytes as usize)];
    if head.is_empty() {
        return Some(head);
    }
    match fs::File::open(path).and_then(|mut f| f.read_exact(&mut head)) {
        Ok(()) => Some(head),
        Err(_) => {
            warnings.push(DiscoveryWarning {
                kind: WarningKind::IoError,
                path: path.to_path_buf(),
                message: "could not read file head".to_string(),
            });
            None
        }
    }
}
