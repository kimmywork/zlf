use std::collections::{HashMap, HashSet};

use zlf_prolog::Term;

use crate::PrologRule;

/// Build a query plan from a list of body terms.
/// A single term is the query directly. Multiple terms get a wrapper rule.
pub fn query_plan(terms: &[Term]) -> (Term, Option<PrologRule>) {
    if terms.len() == 1 {
        return (terms[0].clone(), None);
    }
    let vars = query_variables(terms);
    let head = Term::Compound {
        name: "__query".to_string(),
        args: vars
            .iter()
            .map(|name| Term::Variable(name.clone()))
            .collect(),
    };
    (
        head.clone(),
        Some(PrologRule {
            head,
            body: terms.to_vec(),
        }),
    )
}

fn query_variables(terms: &[Term]) -> Vec<String> {
    let mut vars = Vec::new();
    for term in terms {
        collect_variables(term, &mut vars);
    }
    vars
}

fn collect_variables(term: &Term, vars: &mut Vec<String>) {
    match term {
        Term::Variable(name) if name != "_" && !vars.contains(name) => vars.push(name.clone()),
        Term::Compound { args, .. } | Term::List(args) => {
            for arg in args {
                collect_variables(arg, vars);
            }
        }
        Term::Object(entries) => {
            for (_, value) in entries {
                collect_variables(value, vars);
            }
        }
        _ => {}
    }
}

/// Convert a binding map to a JSON object value.
pub fn solution_to_json(solution: HashMap<String, Term>) -> serde_json::Value {
    serde_json::Value::Object(
        solution
            .into_iter()
            .filter(|(name, _)| name != "_")
            .map(|(name, term)| (name, term_to_json(&term)))
            .collect(),
    )
}

fn term_to_json(term: &Term) -> serde_json::Value {
    match term {
        Term::Variable(name) => serde_json::json!({ "variable": name }),
        Term::Atom(name) | Term::String(name) => serde_json::json!(name),
        Term::Integer(number) => serde_json::json!(number),
        Term::Float(number) => serde_json::json!(number),
        Term::Compound { name, args } => serde_json::json!({
            "name": name,
            "args": args.iter().map(term_to_json).collect::<Vec<_>>()
        }),
        Term::List(items) => serde_json::json!(items.iter().map(term_to_json).collect::<Vec<_>>()),
        Term::Object(entries) => serde_json::Value::Object(
            entries
                .iter()
                .map(|(key, value)| (key.clone(), term_to_json(value)))
                .collect(),
        ),
    }
}

/// Deduplicate solutions at the term level, before JSON rendering. The key is
/// the canonical serialization of the (non-`_`) bindings as `Term`s, so
/// distinct terms that render to identical JSON (Atom `x` vs String `"x"`)
/// survive while genuinely duplicate solutions collapse.
pub fn dedupe_solutions(
    solutions: Vec<std::collections::HashMap<String, Term>>,
) -> Vec<std::collections::HashMap<String, Term>> {
    let mut seen = HashSet::new();
    solutions
        .into_iter()
        .filter(|row| {
            let bindings: std::collections::BTreeMap<_, _> = row
                .iter()
                .filter(|(name, _)| name.as_str() != "_")
                .map(|(name, term)| (name.clone(), term.clone()))
                .collect();
            seen.insert(serde_json::to_string(&bindings).unwrap_or_default())
        })
        .collect()
}

pub fn lock_error(error: impl std::fmt::Display) -> zlf_core::ZlfError {
    zlf_core::ZlfError::Internal(error.to_string())
}
