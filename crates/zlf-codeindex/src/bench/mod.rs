//! Benchmark support: corpus generation, correctness fixtures, and reports.

pub mod corpus;
pub mod fixtures;
pub mod manifest;
pub mod report;
pub mod verify;

pub use corpus::{corpus_checksum, corpus_name, generate_corpus, CorpusFile, CorpusTier};
pub use fixtures::{
    load_fixtures, ExpectedEdge, ExpectedSymbol, RangeFixture, RelationshipFixture,
};
pub use manifest::{load_manifest, BenchManifest, GeneratedRepo, PublicRepos};
pub use report::{BenchReport, Correctness, QueryQuality};
