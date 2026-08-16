//! The `code_symbol` analyzer: normalized complete identifiers plus
//! identifier-boundary subtokens. Splits CamelCase, acronym transitions,
//! snake_case, kebab-case, and letter/digit boundaries. No ngram/suffix/fuzzy.

/// Split an identifier into boundary subtokens.
///
/// Examples: `ServiceDispatcher` -> `service`, `dispatcher`;
/// `HTTPRequest` -> `http`, `request`; `parse_file` -> `parse`, `file`;
/// `kebab-case-name` -> `kebab`, `case`, `name`; `var2value` -> `var`,
/// `2`, `value` (digit transitions split too, `2` retained as a token).
pub fn subtokens(identifier: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let chars: Vec<(usize, char)> = identifier.chars().enumerate().collect();

    for (i, &(_, c)) in chars.iter().enumerate() {
        let prev = i
            .checked_sub(1)
            .and_then(|j| chars.get(j))
            .map(|&(_, ch)| ch);
        let next = chars.get(i + 1).map(|&(_, ch)| ch);
        if c == '_' || c == '-' || c == ' ' || c == '.' || c == ':' {
            push(&mut tokens, &mut current);
            continue;
        }
        if let Some(p) = prev {
            let boundary = boundary(p, c, next);
            if boundary {
                push(&mut tokens, &mut current);
            }
        }
        current.push(c);
    }
    push(&mut tokens, &mut current);
    tokens
}

fn boundary(prev: char, c: char, next: Option<char>) -> bool {
    if prev.is_ascii_digit() != c.is_ascii_digit() {
        return true;
    }
    if prev.is_lowercase() && c.is_uppercase() {
        return true;
    }
    // Acronym transition: `HTTPRequest` splits before `R` of `Request`
    // (uppercase followed by lowercase preceded by uppercase).
    prev.is_uppercase() && c.is_uppercase() && next.is_some_and(|n| n.is_lowercase())
}

fn push(tokens: &mut Vec<String>, current: &mut String) {
    if !current.is_empty() {
        tokens.push(current.to_ascii_lowercase());
        current.clear();
    }
}

/// Normalize a query phrase into the subtoken bag used for matching.
pub fn query_tokens(query: &str) -> Vec<String> {
    query.split_whitespace().flat_map(subtokens).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn toks(id: &str) -> Vec<String> {
        subtokens(id)
    }

    #[test]
    fn camel_case_splits() {
        assert_eq!(toks("ServiceDispatcher"), ["service", "dispatcher"]);
        assert_eq!(toks("parseFile"), ["parse", "file"]);
        assert_eq!(toks("getURL"), ["get", "url"]);
    }

    #[test]
    fn acronym_transitions() {
        assert_eq!(toks("HTTPRequest"), ["http", "request"]);
        assert_eq!(toks("XMLParser"), ["xml", "parser"]);
    }

    #[test]
    fn snake_kebab_and_digits() {
        assert_eq!(toks("parse_file"), ["parse", "file"]);
        assert_eq!(toks("kebab-case-name"), ["kebab", "case", "name"]);
        assert_eq!(toks("var2value"), ["var", "2", "value"]);
        assert_eq!(toks("value2"), ["value", "2"]);
    }

    #[test]
    fn complete_identifier_is_retained() {
        assert_eq!(toks("main"), ["main"]);
        assert_eq!(toks("already_lower"), ["already", "lower"]);
    }

    #[test]
    fn empty_and_separators() {
        assert!(toks("").is_empty());
        assert!(toks("_").is_empty());
    }
}
