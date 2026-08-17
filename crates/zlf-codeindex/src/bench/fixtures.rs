//! Independent correctness oracles: source ranges and relationships.
//!
//! Expected values are hand-written from the fixture source text (they are
//! not produced by the extractor), so the measured ratios are real
//! extraction-correctness evidence.

use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
pub struct RangeFixture {
    pub language: String,
    pub file: String,
    pub source: String,
    pub expected: Vec<ExpectedSymbol>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ExpectedSymbol {
    pub name: String,
    pub kind: String,
    pub start_line: usize,
    pub start_column: usize,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RelationshipFixture {
    pub file: String,
    pub source: String,
    pub edges: Vec<ExpectedEdge>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ExpectedEdge {
    pub source: String,
    pub kind: String,
    pub target: String,
}

/// Load the embedded correctness fixtures (hand-written oracles).
pub fn load_fixtures() -> (Vec<RangeFixture>, Vec<RelationshipFixture>) {
    let ranges: RangeFixtureFile =
        serde_json::from_str(include_str!("../../bench/fixtures/source_ranges.json"))
            .expect("range fixtures parse");
    let relationships: RelationshipFixtureFile =
        serde_json::from_str(include_str!("../../bench/fixtures/relationships.json"))
            .expect("relationship fixtures parse");
    (ranges.fixtures, relationships.fixtures)
}

#[derive(Debug, Deserialize)]
struct RangeFixtureFile {
    fixtures: Vec<RangeFixture>,
}

#[derive(Debug, Deserialize)]
struct RelationshipFixtureFile {
    fixtures: Vec<RelationshipFixture>,
}
