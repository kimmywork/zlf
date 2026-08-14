use crate::parser::Term;

/// Structural pattern matching for delete patterns. `_` (and names starting
/// with `_`) match anything; named variables must match consistently within
/// the pattern. Stored terms are ground.
pub(crate) fn match_pattern(pattern: &Term, term: &Term) -> bool {
    match_pattern_with(pattern, term, &mut Vec::new())
}

fn match_pattern_with(pattern: &Term, term: &Term, bindings: &mut Vec<(String, Term)>) -> bool {
    match pattern {
        Term::Variable(name) => match_variable(name, term, bindings),
        Term::Compound { name, args } => match_compound(name, args, term, bindings),
        Term::List(items) => match_list(items, term, bindings),
        Term::Object(entries) => match_object(entries, term, bindings),
        other => other == term,
    }
}

fn match_variable(name: &str, term: &Term, bindings: &mut Vec<(String, Term)>) -> bool {
    if name == "_" || name.starts_with('_') {
        return true;
    }
    match bindings.iter().find(|(bound, _)| bound == name) {
        Some((_, bound)) => bound == term,
        None => {
            bindings.push((name.to_string(), term.clone()));
            true
        }
    }
}

fn match_compound(
    name: &str,
    args: &[Term],
    term: &Term,
    bindings: &mut Vec<(String, Term)>,
) -> bool {
    let Term::Compound {
        name: other,
        args: others,
    } = term
    else {
        return false;
    };
    if name != other || args.len() != others.len() {
        return false;
    }
    args.iter()
        .zip(others)
        .all(|(left, right)| match_pattern_with(left, right, bindings))
}

fn match_list(items: &[Term], term: &Term, bindings: &mut Vec<(String, Term)>) -> bool {
    let Term::List(others) = term else {
        return false;
    };
    if items.len() != others.len() {
        return false;
    }
    items
        .iter()
        .zip(others)
        .all(|(left, right)| match_pattern_with(left, right, bindings))
}

fn match_object(
    entries: &[(String, Term)],
    term: &Term,
    bindings: &mut Vec<(String, Term)>,
) -> bool {
    let Term::Object(others) = term else {
        return false;
    };
    if entries.len() != others.len() {
        return false;
    }
    entries
        .iter()
        .zip(others)
        .all(|((left_key, left), (right_key, right))| {
            left_key == right_key && match_pattern_with(left, right, bindings)
        })
}
