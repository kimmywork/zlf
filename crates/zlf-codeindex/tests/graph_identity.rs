//! Identity: stability across unchanged re-imports and distinction across
//! repositories, languages, scopes, and overloads.

use zlf_codeindex::graph::identity::{
    contract_id, external_id, file_id, module_id, occurrence_id, symbol_id,
};
use zlf_codeindex::symbol::{SourcePosition, SourceRange};

fn range(start: usize, end: usize) -> SourceRange {
    SourceRange {
        start: SourcePosition {
            byte: start,
            line: 1,
            column: 1,
        },
        end: SourcePosition {
            byte: end,
            line: 1,
            column: end - start,
        },
    }
}

#[test]
fn file_ids_are_stable_and_distinct() {
    let a = file_id("repo", "src/lib.rs");
    assert_eq!(
        a,
        file_id("repo", "src/lib.rs"),
        "unchanged re-import stable"
    );
    assert_ne!(a, file_id("repo", "src/main.rs"), "path distinguishes");
    assert_ne!(
        file_id("repo", "x.rs"),
        file_id("other", "x.rs"),
        "repo distinguishes"
    );
    assert!(a.starts_with("code:file:"));
    assert!(a.len() <= 255, "node id within storage limit");
    assert_eq!(
        module_id("repo", "src/lib.rs"),
        module_id("repo", "src/lib.rs")
    );
}

#[allow(clippy::too_many_lines)]
#[test]
fn symbol_ids_distinguish_scope_kind_name_and_overload() {
    let base = symbol_id("repo", "src/lib.rs", "", "function", "main", "");
    assert_eq!(
        base,
        symbol_id("repo", "src/lib.rs", "", "function", "main", "")
    );

    assert_ne!(
        base,
        symbol_id("repo", "src/lib.rs", "", "function", "other", ""),
        "name distinguishes"
    );
    assert_ne!(
        base,
        symbol_id("repo", "src/lib.rs", "", "type", "main", ""),
        "kind distinguishes"
    );
    assert_ne!(
        base,
        symbol_id("repo", "src/lib.rs", "C", "function", "main", ""),
        "enclosing scope distinguishes"
    );
    assert_ne!(
        base,
        symbol_id("repo", "other.rs", "", "function", "main", ""),
        "module distinguishes"
    );
    assert_ne!(
        base,
        symbol_id("repo", "src/lib.rs", "", "function", "main", "1"),
        "overload discriminator distinguishes"
    );
    assert_ne!(
        symbol_id("repoA", "m.rs", "", "function", "f", ""),
        symbol_id("repoB", "m.rs", "", "function", "f", ""),
        "repository distinguishes"
    );
    assert!(base.starts_with("code:symbol:"));
}

#[test]
fn occurrence_ids_are_per_evidence() {
    let s = symbol_id("r", "m", "", "function", "f", "");
    let t = symbol_id("r", "m", "", "function", "g", "");
    let r1 = range(0, 4);
    let r2 = range(10, 14);

    let o1 = occurrence_id(&s, "calls", &t, Some(&r1));
    assert_eq!(
        o1,
        occurrence_id(&s, "calls", &t, Some(&r1)),
        "same evidence stable"
    );
    assert_ne!(
        o1,
        occurrence_id(&s, "calls", &t, Some(&r2)),
        "range distinguishes"
    );
    assert_ne!(
        occurrence_id(&s, "calls", &t, None),
        occurrence_id(&s, "references", &t, None),
        "kind distinguishes"
    );
    assert_ne!(
        o1,
        occurrence_id(&t, "calls", &s, Some(&r1)),
        "direction distinguishes"
    );
    assert!(o1.starts_with("code:occ:"));
}

#[test]
fn contract_and_external_ids() {
    let c1 = contract_id("acme-api");
    assert_eq!(c1, contract_id("acme-api"));
    assert_ne!(c1, contract_id("other-api"));
    assert!(c1.starts_with("code:contract:"));
    assert!(external_id("repo", "os").starts_with("code:external:"));
    assert_ne!(external_id("repo", "os"), external_id("repo", "sys"));
}
