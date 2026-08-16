//! Language identity and zero-configuration detection.

use serde::{Deserialize, Serialize};
use std::path::Path;

/// The ten languages supported at the syntax/symbol contract level.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    Java,
    C,
    Cpp,
    Python,
    Rust,
    JavaScript,
    TypeScript,
    Kotlin,
    Go,
    Swift,
}

impl Language {
    pub const ALL: [Language; 10] = [
        Language::Java,
        Language::C,
        Language::Cpp,
        Language::Python,
        Language::Rust,
        Language::JavaScript,
        Language::TypeScript,
        Language::Kotlin,
        Language::Go,
        Language::Swift,
    ];

    /// Stable identifier used in persisted records.
    pub fn name(self) -> &'static str {
        match self {
            Language::Java => "java",
            Language::C => "c",
            Language::Cpp => "cpp",
            Language::Python => "python",
            Language::Rust => "rust",
            Language::JavaScript => "javascript",
            Language::TypeScript => "typescript",
            Language::Kotlin => "kotlin",
            Language::Go => "go",
            Language::Swift => "swift",
        }
    }

    /// Lowercase file extensions that map to this language.
    pub fn extensions(self) -> &'static [&'static str] {
        match self {
            Language::Java => &["java"],
            Language::C => &["c", "h"],
            Language::Cpp => &["cpp", "cc", "cxx", "c++", "hpp", "hh", "hxx", "h++"],
            Language::Python => &["py", "pyi", "pyw"],
            Language::Rust => &["rs"],
            Language::JavaScript => &["js", "jsx", "mjs", "cjs"],
            Language::TypeScript => &["ts", "tsx", "mts", "cts"],
            Language::Kotlin => &["kt", "kts"],
            Language::Go => &["go"],
            Language::Swift => &["swift"],
        }
    }

    /// Resolve a language from a file extension, if the extension is known.
    pub fn from_extension(ext: &str) -> Option<Language> {
        let ext = ext.trim_start_matches('.').to_ascii_lowercase();
        Language::ALL
            .iter()
            .copied()
            .find(|lang| lang.extensions().contains(&ext.as_str()))
    }

    /// Detect a language from a path and an optional file-head sample.
    ///
    /// Extension takes priority; a shebang in the head is used for
    /// extensionless scripts (`python`, `node`).
    pub fn detect(path: &Path, head: &[u8]) -> Option<Language> {
        if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
            if let Some(lang) = Language::from_extension(ext) {
                return Some(lang);
            }
        }
        let first_line = head.split(|&b| b == b'\n').next().unwrap_or(&[]);
        if first_line.starts_with(b"#!") {
            let line = String::from_utf8_lossy(first_line).to_ascii_lowercase();
            if line.contains("python") {
                return Some(Language::Python);
            }
            if line.contains("node") {
                return Some(Language::JavaScript);
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn extension_detection() {
        assert_eq!(Language::from_extension("rs"), Some(Language::Rust));
        assert_eq!(Language::from_extension(".py"), Some(Language::Python));
        // Ambiguous C headers default to C; C++ headers are explicit.
        assert_eq!(Language::from_extension("h"), Some(Language::C));
        assert_eq!(Language::from_extension("hpp"), Some(Language::Cpp));
    }

    #[test]
    fn shebang_detection() {
        let path = PathBuf::from("script");
        assert_eq!(
            Language::detect(&path, b"#!/usr/bin/env python3\nprint(1)\n"),
            Some(Language::Python)
        );
        assert_eq!(
            Language::detect(&path, b"#!/usr/bin/env node\nconsole.log(1)\n"),
            Some(Language::JavaScript)
        );
        assert_eq!(Language::detect(&path, b"plain text\n"), None);
    }

    #[test]
    fn every_language_has_extensions() {
        for lang in Language::ALL {
            assert!(
                !lang.extensions().is_empty(),
                "{} has no extensions",
                lang.name()
            );
        }
    }
}
