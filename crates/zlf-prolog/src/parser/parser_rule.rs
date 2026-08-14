use pest::Parser;
use zlf_core::{Result, ZlfError};

use super::{PrologParser, PrologRule, Rule};

impl PrologParser {
    #[allow(clippy::too_many_lines)]
    pub fn parse_rule(input: &str) -> Result<PrologRule> {
        // Primary path: the pest grammar. Fallback: the expression parser,
        // which additionally supports `\+`, `;`, `->`, and parenthesized
        // bodies that the rule grammar does not (needed by stratified
        // negation). The fallback only runs when the primary path fails, so
        // ordinary rule parsing is unchanged.
        match PrologParser::parse(Rule::rule, input) {
            Ok(pairs) => Self::build_rule_from_pairs(pairs),
            Err(_) => Self::parse_rule_expr(input),
        }
    }

    fn parse_rule_expr(input: &str) -> Result<PrologRule> {
        let trimmed = input.trim().trim_end_matches('.').trim();
        let (head_text, body_text) = trimmed
            .split_once(":-")
            .ok_or_else(|| ZlfError::SyntaxError(0, "Invalid rule format".to_string()))?;
        let head = Self::parse_fact(&format!("{}.", head_text.trim()))?.head;
        let body = crate::parser_expr::parse_body_terms(body_text)?;
        Ok(PrologRule { head, body })
    }

    #[allow(clippy::too_many_lines)]
    fn build_rule_from_pairs(pairs: pest::iterators::Pairs<Rule>) -> Result<PrologRule> {
        let mut head = None;
        let mut body = Vec::new();

        for pair in pairs {
            match pair.as_rule() {
                Rule::rule => {
                    for inner in pair.into_inner() {
                        match inner.as_rule() {
                            Rule::term => {
                                if head.is_none() {
                                    head = Some(Self::build_term(vec![inner])?);
                                }
                            }
                            Rule::body => {
                                // Parse body terms
                                for body_inner in inner.into_inner() {
                                    match body_inner.as_rule() {
                                        Rule::term => {
                                            body.push(Self::build_term(vec![body_inner])?);
                                        }
                                        _ => {}
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                }
                _ => {}
            }
        }

        match head {
            Some(h) => Ok(PrologRule { head: h, body }),
            None => Err(ZlfError::SyntaxError(0, "Invalid rule format".to_string())),
        }
    }
}
