//! Deterministic generated-corpus generator for reproducible benchmarks.

/// Scale tiers: smoke is the fast deterministic gate; larger tiers are opt-in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CorpusTier {
    Smoke,
    Mid,
    Target,
}

impl CorpusTier {
    pub fn file_count(self) -> usize {
        match self {
            CorpusTier::Smoke => 1_000,
            CorpusTier::Mid => 10_000,
            CorpusTier::Target => 100_000,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            CorpusTier::Smoke => "smoke",
            CorpusTier::Mid => "mid",
            CorpusTier::Target => "target",
        }
    }

    /// Resolve the tier from `ZLF_BENCH_TIER` (smoke/mid/target).
    pub fn from_env() -> Option<CorpusTier> {
        match std::env::var("ZLF_BENCH_TIER").ok()?.as_str() {
            "smoke" => Some(CorpusTier::Smoke),
            "mid" => Some(CorpusTier::Mid),
            "target" => Some(CorpusTier::Target),
            _ => None,
        }
    }
}

/// One generated source file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CorpusFile {
    pub rel_path: String,
    pub source: String,
}

/// A deterministic xorshift64 PRNG (no external dependency).
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Rng(seed.max(1))
    }

    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
}

const FILES_PER_MODULE: usize = 8;

/// Generate a deterministic Python corpus: module/fn chains plus imports.
pub fn generate_corpus(tier: CorpusTier, seed: u64) -> Vec<CorpusFile> {
    let mut rng = Rng::new(seed);
    (0..tier.file_count())
        .map(|i| {
            let module = i / FILES_PER_MODULE;
            let fns = 2 + (rng.next_u64() % 3) as usize;
            let mut source = String::new();
            if rng.next_u64().is_multiple_of(4) {
                source.push_str("import os\n\n");
            }
            for k in 0..fns {
                let name = format!("fn_{module}_{i}_{k}");
                source.push_str(&format!("def {name}():\n"));
                if k > 0 {
                    let prev = format!("fn_{module}_{i}_{}", k - 1);
                    source.push_str(&format!("    {prev}()\n"));
                }
                source.push_str("    pass\n\n");
            }
            CorpusFile {
                rel_path: format!("src/mod{module}/file{i}.py"),
                source,
            }
        })
        .collect()
}

/// Deterministic corpus identity for manifests and report datasets.
pub fn corpus_name(tier: CorpusTier, seed: u64) -> String {
    format!("generated-python-{}-{}", tier.name(), seed)
}

/// Content checksum over sorted `(rel_path, source)` pairs (frozen evidence).
pub fn corpus_checksum(corpus: &[CorpusFile]) -> String {
    use crate::blob::sha256_hex;
    let mut joined = Vec::new();
    for file in corpus {
        joined.extend_from_slice(file.rel_path.as_bytes());
        joined.push(0);
        joined.extend_from_slice(file.source.as_bytes());
        joined.push(0);
    }
    sha256_hex(&joined)
}
