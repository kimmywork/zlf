//! zlf-Prolog `FactProvider` for the `code_*` retrieval predicates.
//!
//! The predicates compile to the shared `CodeQuery` AST and delegate to the
//! bounded executor; the WAM never performs the traversal itself.

use crate::retrieval::ast::{CodeBudgets, Exhaustion};
use crate::retrieval::CodeRetrieval;
use zlf_prolog::parser_ast::Term;
use zlf_prolog::wam::{FactProvider, PredicateKey, WamResult};
use zlf_storage::Storage;

/// A `FactProvider` answering `code_search`, `code_callers`, `code_callees`,
/// `code_path`, and `code_cycle` goals over the persisted code graph.
pub struct CodeQueryProvider<'a> {
    storage: &'a Storage,
}

impl<'a> CodeQueryProvider<'a> {
    pub fn new(storage: &'a Storage) -> Self {
        CodeQueryProvider { storage }
    }
}

impl FactProvider for CodeQueryProvider<'_> {
    fn facts_for(&self, _key: &PredicateKey) -> WamResult<Vec<Term>> {
        Ok(Vec::new())
    }

    fn facts_for_goal(&self, goal: &Term) -> WamResult<Vec<Term>> {
        let Term::Compound { name, args } = goal else {
            return Ok(Vec::new());
        };
        let retrieval = match CodeRetrieval::new(self.storage) {
            Ok(r) => r,
            Err(_) => return Ok(Vec::new()),
        };
        match (name.as_str(), args.len()) {
            ("code_search", 3) => search_facts(&retrieval, args, false, false),
            ("code_search", 4) => search_facts(&retrieval, args, true, false),
            ("code_search", 5) => search_facts(&retrieval, args, true, true),
            ("code_callers", 2) => reach_facts(&retrieval, args, true, false, false),
            ("code_callers", 3) => reach_facts(&retrieval, args, true, true, false),
            ("code_callers", 4) => reach_facts(&retrieval, args, true, true, true),
            ("code_callees", 2) => reach_facts(&retrieval, args, false, false, false),
            ("code_callees", 3) => reach_facts(&retrieval, args, false, true, false),
            ("code_callees", 4) => reach_facts(&retrieval, args, false, true, true),
            ("code_path", 3) => path_facts(&retrieval, args, false, false),
            ("code_path", 4) => path_facts(&retrieval, args, true, false),
            ("code_path", 5) => path_facts(&retrieval, args, true, true),
            ("code_cycle", 2) => cycle_facts(&retrieval, args, false),
            ("code_cycle", 3) => cycle_facts(&retrieval, args, true),
            _ => Ok(Vec::new()),
        }
    }
}

fn search_facts(
    retrieval: &CodeRetrieval<'_>,
    args: &[Term],
    with_score: bool,
    with_status: bool,
) -> WamResult<Vec<Term>> {
    let Some(query) = text_arg(&args[0]) else {
        return Ok(Vec::new());
    };
    let top_k = bound_usize(&args[1]).unwrap_or(10);
    let result = retrieval.search(&query, top_k, &Default::default(), 10_000);
    let mut facts = Vec::new();
    for hit in result.answers {
        let mut out_args = vec![
            args[0].clone(),
            Term::Integer(top_k as i64),
            Term::Atom(hit.symbol_id),
        ];
        if with_score {
            out_args.push(Term::Float(hit.score));
        }
        if with_status {
            out_args.push(status_term(&result.exhausted));
        }
        facts.push(compound("code_search", out_args));
    }
    Ok(facts)
}

fn reach_facts(
    retrieval: &CodeRetrieval<'_>,
    args: &[Term],
    outgoing: bool,
    with_depth: bool,
    with_status: bool,
) -> WamResult<Vec<Term>> {
    let Some(symbol) = text_arg(&args[0]) else {
        return Ok(Vec::new());
    };
    let mut budgets = CodeBudgets::default();
    if with_depth {
        budgets.depth = bound_usize(&args[2]).unwrap_or(budgets.depth);
    }
    let name = if outgoing {
        "code_callers"
    } else {
        "code_callees"
    };
    let result = if outgoing {
        retrieval.callers(&symbol, budgets)
    } else {
        retrieval.callees(&symbol, budgets)
    };
    let mut facts = Vec::new();
    for caller in result.answers {
        let mut out_args = vec![Term::Atom(symbol.clone()), Term::Atom(caller)];
        if with_depth {
            out_args.push(Term::Integer(budgets.depth as i64));
        }
        if with_status {
            out_args.push(status_term(&result.exhausted));
        }
        facts.push(compound(name, out_args));
    }
    Ok(facts)
}

fn path_facts(
    retrieval: &CodeRetrieval<'_>,
    args: &[Term],
    with_rank: bool,
    with_status: bool,
) -> WamResult<Vec<Term>> {
    let (Some(from), Some(to)) = (text_arg(&args[0]), text_arg(&args[1])) else {
        return Ok(Vec::new());
    };
    let result = retrieval.paths(&from, &to, 8, CodeBudgets::default(), false);
    let mut facts = Vec::new();
    for (i, path) in result.answers.iter().enumerate() {
        let mut out_args = vec![
            Term::Atom(from.clone()),
            Term::Atom(to.clone()),
            Term::List(path.iter().cloned().map(Term::Atom).collect()),
        ];
        if with_rank {
            out_args.push(Term::Integer((i + 1) as i64));
        }
        if with_status {
            out_args.push(status_term(&result.exhausted));
        }
        facts.push(compound("code_path", out_args));
    }
    Ok(facts)
}

fn cycle_facts(
    retrieval: &CodeRetrieval<'_>,
    args: &[Term],
    with_status: bool,
) -> WamResult<Vec<Term>> {
    let Some(symbol) = text_arg(&args[0]) else {
        return Ok(Vec::new());
    };
    let result = retrieval.cycles(&symbol, CodeBudgets::default());
    let mut facts = Vec::new();
    for cycle in result.answers {
        let mut out_args = vec![
            Term::Atom(symbol.clone()),
            Term::List(cycle.into_iter().map(Term::Atom).collect()),
        ];
        if with_status {
            out_args.push(status_term(&result.exhausted));
        }
        facts.push(compound("code_cycle", out_args));
    }
    Ok(facts)
}

fn status_term(exhausted: &[Exhaustion]) -> Term {
    match exhausted.first() {
        Some(e) => compound("exhausted", vec![Term::Atom(e.as_str().to_string())]),
        None => Term::Atom("ok".to_string()),
    }
}

fn compound(name: &str, args: Vec<Term>) -> Term {
    Term::Compound {
        name: name.to_string(),
        args,
    }
}

fn text_arg(term: &Term) -> Option<String> {
    match term {
        Term::Atom(s) => Some(s.clone()),
        Term::String(s) => Some(s.clone()),
        _ => None,
    }
}

fn bound_usize(term: &Term) -> Option<usize> {
    match term {
        Term::Integer(n) if *n >= 0 => Some(*n as usize),
        Term::Float(n) if *n >= 0.0 => Some(*n as usize),
        _ => None,
    }
}
