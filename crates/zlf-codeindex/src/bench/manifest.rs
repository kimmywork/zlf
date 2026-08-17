//! Frozen corpus manifest: reproducible generated corpora with recorded
//! generator version, license, file count, and content checksums.

use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
pub struct BenchManifest {
    pub schema_version: u32,
    pub generated: Vec<GeneratedRepo>,
    pub public_repos: PublicRepos,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GeneratedRepo {
    pub dataset: String,
    pub tier: String,
    pub seed: u64,
    pub files: usize,
    pub license: String,
    pub generator_version: String,
    pub content_checksum: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PublicRepos {
    pub policy: String,
    pub entries: Vec<String>,
}

/// Load the frozen manifest embedded in the crate.
pub fn load_manifest() -> BenchManifest {
    serde_json::from_str(include_str!("../../bench/frozen-repos.json"))
        .expect("frozen-repos.json parses")
}

impl BenchManifest {
    /// The frozen entry for a generated corpus, if recorded.
    pub fn generated_for(&self, dataset: &str) -> Option<&GeneratedRepo> {
        self.generated.iter().find(|g| g.dataset == dataset)
    }
}
