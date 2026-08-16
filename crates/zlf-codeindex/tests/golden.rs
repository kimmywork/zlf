//! Golden parse fixtures: one committed snippet per language asserting
//! symbol kinds and names, plus a range assertion and an error-bound test.

use zlf_codeindex::parse::registry::{extract, parse};
use zlf_codeindex::{CodeSymbol, Language, SymbolKind};

fn pairs(lang: Language, src: &str) -> Vec<(SymbolKind, String)> {
    let tree = parse(lang, src.as_bytes()).expect("golden fixture must parse");
    extract(lang, &tree, src.as_bytes())
        .into_iter()
        .map(|s| (s.kind, s.name))
        .collect()
}

fn symbols(lang: Language, src: &str) -> Vec<CodeSymbol> {
    let tree = parse(lang, src.as_bytes()).expect("golden fixture must parse");
    extract(lang, &tree, src.as_bytes())
}

fn assert_has(got: &[(SymbolKind, String)], kind: SymbolKind, name: &str) {
    assert!(
        got.iter().any(|(k, n)| *k == kind && n == name),
        "expected ({kind:?}, {name:?}) in {got:#?}"
    );
}

#[test]
fn java_golden() {
    let src = "package com.example;\n\nimport java.util.List;\n\npublic class Greeter {\n    public String greet(String name) {\n        return \"hi\";\n    }\n}\n";
    let got = pairs(Language::Java, src);
    assert_has(&got, SymbolKind::Type, "Greeter");
    assert_has(&got, SymbolKind::Method, "greet");
    assert_has(&got, SymbolKind::Import, "java.util.List");
}

#[test]
fn c_golden() {
    let src = "#include <stdio.h>\n\nstruct Point {\n    int x;\n    int y;\n};\n\nint add(int a, int b) {\n    return a + b;\n}\n";
    let got = pairs(Language::C, src);
    assert_has(&got, SymbolKind::Type, "Point");
    assert_has(&got, SymbolKind::Function, "add");
    assert!(
        got.iter()
            .any(|(k, n)| *k == SymbolKind::Import && n.contains("stdio.h")),
        "expected an import containing stdio.h in {got:#?}"
    );
}

#[test]
fn cpp_golden() {
    let src = "#include <vector>\n\nnamespace demo {\nclass Widget {\npublic:\n    int size() { return 0; }\n};\n}\n";
    let got = pairs(Language::Cpp, src);
    assert_has(&got, SymbolKind::Module, "demo");
    assert_has(&got, SymbolKind::Type, "Widget");
    assert_has(&got, SymbolKind::Function, "size");
    assert!(
        got.iter()
            .any(|(k, n)| *k == SymbolKind::Import && n.contains("vector")),
        "expected an import containing vector in {got:#?}"
    );
}

#[test]
fn python_golden() {
    let src = "import os\nfrom pathlib import Path\n\n\nclass Animal:\n    def speak(self):\n        return \"hi\"\n";
    let got = pairs(Language::Python, src);
    assert_has(&got, SymbolKind::Import, "os");
    assert_has(&got, SymbolKind::Import, "pathlib");
    assert_has(&got, SymbolKind::Type, "Animal");
    assert_has(&got, SymbolKind::Function, "speak");
}

#[test]
fn python_ranges() {
    let src = "import os\n\n\nclass Animal:\n    def speak(self):\n        return \"hi\"\n";
    let syms = symbols(Language::Python, src);
    let class = syms
        .iter()
        .find(|s| s.kind == SymbolKind::Type && s.name == "Animal")
        .expect("Animal class");
    let speak = syms
        .iter()
        .find(|s| s.kind == SymbolKind::Function && s.name == "speak")
        .expect("speak method");
    assert_eq!(class.range.start.line, 4);
    assert_eq!(class.range.start.column, 1);
    assert_eq!(speak.range.start.line, 5);
    assert_eq!(speak.range.start.column, 5);
    assert!(class.range.byte_len() > 0);
}

#[test]
fn rust_golden() {
    let src = "mod inner;\n\nuse std::collections::HashMap;\n\npub struct Point {\n    x: f64,\n    y: f64,\n}\n\npub fn distance(a: Point, b: Point) -> f64 {\n    0.0\n}\n";
    let got = pairs(Language::Rust, src);
    assert_has(&got, SymbolKind::Module, "inner");
    assert_has(&got, SymbolKind::Import, "std::collections::HashMap");
    assert_has(&got, SymbolKind::Type, "Point");
    assert_has(&got, SymbolKind::Function, "distance");
}

#[test]
fn javascript_golden() {
    let src = "import { x } from \"./mod.js\";\n\nexport class Greeter {\n    greet(name) {\n        return \"hi\";\n    }\n}\n\nexport function hello() {\n    return 1;\n}\n";
    let got = pairs(Language::JavaScript, src);
    assert_has(&got, SymbolKind::Import, "./mod.js");
    assert_has(&got, SymbolKind::Type, "Greeter");
    assert_has(&got, SymbolKind::Method, "greet");
    assert_has(&got, SymbolKind::Function, "hello");
}

#[test]
fn typescript_golden() {
    let src = "import { x } from \"./mod\";\n\ninterface Shape {\n    area(): number;\n}\n\ntype Point = { x: number; y: number };\n\nenum Color { Red, Green }\n\nclass Circle {\n    draw(): void {}\n}\n";
    let got = pairs(Language::TypeScript, src);
    assert_has(&got, SymbolKind::Import, "./mod");
    assert_has(&got, SymbolKind::Type, "Shape");
    assert_has(&got, SymbolKind::Type, "Point");
    assert_has(&got, SymbolKind::Type, "Color");
    assert_has(&got, SymbolKind::Type, "Circle");
    assert_has(&got, SymbolKind::Method, "draw");
}

#[test]
fn kotlin_golden() {
    let src = "package demo\n\nimport kotlin.math.PI\n\nclass Greeter {\n    fun greet(name: String): String {\n        return \"hi\"\n    }\n}\n";
    let got = pairs(Language::Kotlin, src);
    assert_has(&got, SymbolKind::Type, "Greeter");
    assert_has(&got, SymbolKind::Function, "greet");
    assert!(
        got.iter()
            .any(|(k, n)| *k == SymbolKind::Import && n.contains("kotlin")),
        "expected an import containing kotlin in {got:#?}"
    );
}

#[test]
fn go_golden() {
    let src = "package main\n\nimport \"fmt\"\n\ntype Point struct {\n    X int\n    Y int\n}\n\nfunc Add(a, b int) int {\n    return a + b\n}\n";
    let got = pairs(Language::Go, src);
    assert_has(&got, SymbolKind::Type, "Point");
    assert_has(&got, SymbolKind::Function, "Add");
    assert_has(&got, SymbolKind::Import, "fmt");
}

#[test]
fn swift_golden() {
    let src = "import Foundation\n\nstruct Point {\n    var x: Double\n    var y: Double\n}\n\nclass Greeter {\n    func greet() -> String {\n        return \"hi\"\n    }\n}\n";
    let got = pairs(Language::Swift, src);
    assert_has(&got, SymbolKind::Type, "Point");
    assert_has(&got, SymbolKind::Type, "Greeter");
    assert_has(&got, SymbolKind::Function, "greet");
    assert!(
        got.iter()
            .any(|(k, n)| *k == SymbolKind::Import && n.contains("Foundation")),
        "expected an import containing Foundation in {got:#?}"
    );
}

#[test]
fn every_language_has_a_golden_parse() {
    // A minimal but valid program per language must parse without errors.
    let snippets: [(Language, &str); 10] = [
        (Language::Java, "class A {}\n"),
        (Language::C, "int main(void) { return 0; }\n"),
        (Language::Cpp, "int main() { return 0; }\n"),
        (Language::Python, "x = 1\n"),
        (Language::Rust, "fn main() {}\n"),
        (Language::JavaScript, "const x = 1;\n"),
        (Language::TypeScript, "const x: number = 1;\n"),
        (Language::Kotlin, "fun main() {}\n"),
        (Language::Go, "package main\nfunc main() {}\n"),
        (Language::Swift, "let x = 1\n"),
    ];
    for (lang, src) in snippets {
        assert!(
            parse(lang, src.as_bytes()).is_ok(),
            "{} minimal program should parse",
            lang.name()
        );
    }
}

#[test]
fn parse_error_is_bounded() {
    let broken = "fn main() {\n    let x = ;\n";
    let err = parse(Language::Rust, broken.as_bytes()).expect_err("broken code must error");
    assert!(!err.diagnostics.is_empty());
    assert!(err.diagnostics.len() <= zlf_codeindex::MAX_DIAGNOSTICS);
}
