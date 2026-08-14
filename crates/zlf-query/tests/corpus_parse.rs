use std::path::PathBuf;

/// Parse the S0 corpora: every block must parse and the required entry
/// classes must be present. Oracles are executed by S1/S2, not here.
struct NegationEntry {
    id: String,
    class: String,
    tabled: Vec<String>,
    rules: Vec<String>,
    queries: Vec<(String, usize)>,
}

struct ModeEntry {
    id: String,
    class: String,
    goal: String,
    args: Vec<String>,
}

fn corpus_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join("docs/track/2026-07-10-02-roadmap-stage9/research")
        .join(name)
}

#[allow(clippy::too_many_lines)]
fn parse_negation_corpus() -> Vec<NegationEntry> {
    let source = std::fs::read_to_string(corpus_path("negation-corpus.md")).unwrap();
    let mut entries = Vec::new();
    let mut current: Option<NegationEntry> = None;
    let mut pending_query: Option<String> = None;
    for line in source.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if trimmed == "%%END" {
            if let Some(entry) = current.take() {
                entries.push(entry);
            }
            pending_query = None;
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("%%ID ") {
            current = Some(NegationEntry {
                id: rest.to_string(),
                class: String::new(),
                tabled: Vec::new(),
                rules: Vec::new(),
                queries: Vec::new(),
            });
        } else if let Some(entry) = current.as_mut() {
            if let Some(rest) = trimmed.strip_prefix("%%CLASS ") {
                entry.class = rest.to_string();
            } else if let Some(rest) = trimmed.strip_prefix("%%TABLED ") {
                entry.tabled = rest.split(',').map(str::trim).map(str::to_string).collect();
            } else if let Some(rest) = trimmed.strip_prefix("%%EXPECT ") {
                if let Some(query) = pending_query.take() {
                    entry
                        .queries
                        .push((query, rest.parse().expect("expect count")));
                }
            } else if trimmed == "%%RULES" || trimmed == "%%QUERIES" {
                // section markers: nothing to do
            } else if trimmed.starts_with("%%") {
                // ignore other directives
            } else if trimmed.starts_with("?-") {
                pending_query = Some(trimmed.to_string());
            } else {
                entry.rules.push(trimmed.to_string());
            }
        }
    }
    assert!(!entries.is_empty(), "negation corpus has no entries");
    entries
}

#[allow(clippy::too_many_lines)]
fn parse_mode_corpus() -> Vec<ModeEntry> {
    let source = std::fs::read_to_string(corpus_path("mode-corpus.md")).unwrap();
    let mut entries = Vec::new();
    let mut current: Option<ModeEntry> = None;
    for line in source.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if trimmed == "%%END" {
            if let Some(entry) = current.take() {
                entries.push(entry);
            }
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("%%ID ") {
            current = Some(ModeEntry {
                id: rest.to_string(),
                class: String::new(),
                goal: String::new(),
                args: Vec::new(),
            });
        } else if let Some(entry) = current.as_mut() {
            if let Some(rest) = trimmed.strip_prefix("%%CLASS ") {
                entry.class = rest.to_string();
            } else if let Some(rest) = trimmed.strip_prefix("%%GOAL ") {
                entry.goal = rest.to_string();
            } else if let Some(rest) = trimmed.strip_prefix("%%ARGS ") {
                entry.args = rest.split(',').map(str::trim).map(str::to_string).collect();
            }
        }
    }
    assert!(!entries.is_empty(), "mode corpus has no entries");
    entries
}

#[test]
#[allow(clippy::too_many_lines)]
fn negation_corpus_parses_with_required_entries() {
    let entries = parse_negation_corpus();
    for entry in &entries {
        assert!(
            matches!(entry.class.as_str(), "accept" | "reject"),
            "entry {} has class {:?}",
            entry.id,
            entry.class
        );
        assert!(!entry.rules.is_empty(), "entry {} has no rules", entry.id);
        if entry.class == "reject" {
            assert!(
                entry.queries.is_empty(),
                "rejected entry {} must not carry queries",
                entry.id
            );
        }
    }
    let ids: Vec<&str> = entries.iter().map(|entry| entry.id.as_str()).collect();
    for required in [
        "neg-accept-1",
        "neg-reject-direct",
        "neg-reject-mutual",
        "neg-tabled",
        "neg-meta-call",
        "neg-meta-nonground",
        "neg-double",
        "neg-external",
    ] {
        assert!(ids.contains(&required), "missing required entry {required}");
    }
    let tabled = &entries
        .iter()
        .find(|entry| entry.id == "neg-tabled")
        .unwrap()
        .tabled;
    assert_eq!(tabled, &["q/1"]);
}

#[test]
fn mode_corpus_parses_with_all_binding_classes() {
    let entries = parse_mode_corpus();
    let mut classes = Vec::new();
    for entry in &entries {
        assert!(!entry.goal.is_empty(), "entry {} has no goal", entry.id);
        assert!(
            !entry.args.is_empty(),
            "entry {} has no arg classes",
            entry.id
        );
        classes.push(entry.class.as_str());
    }
    for required in ["proven-bound", "possibly-bound", "unknown"] {
        assert!(
            classes.contains(&required),
            "missing binding class {required}"
        );
    }
}

#[test]
fn result_contracts_note_exists() {
    let note = std::fs::read_to_string(corpus_path("result-contracts.md")).unwrap();
    for keyword in ["dedupe", "key order", "fixpoint", "S4"] {
        assert!(
            note.contains(keyword),
            "result-contracts.md missing keyword {keyword}"
        );
    }
}
