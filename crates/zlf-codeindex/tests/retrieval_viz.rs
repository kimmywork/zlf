//! Deterministic Mermaid / PlantUML fixtures from the bounded visualization
//! IR, with approximation and truncation metadata.

use zlf_codeindex::retrieval::viz::{call_graph_ir, sequence_ir, VisEdge, VisIr, VisKind, VisNode};

fn sample_ir(truncated: bool) -> VisIr {
    let nodes = vec![
        VisNode {
            id: "code:symbol:2".to_string(),
            label: "main".to_string(),
        },
        VisNode {
            id: "code:symbol:1".to_string(),
            label: "helper".to_string(),
        },
    ];
    let edges = vec![VisEdge {
        source: "code:symbol:2".to_string(),
        target: "code:symbol:1".to_string(),
        label: "calls".to_string(),
        certainty: Some("inferred".to_string()),
    }];
    call_graph_ir(nodes, edges, truncated)
}

#[test]
fn mermaid_call_graph_is_deterministic() {
    let a = sample_ir(false).render_mermaid();
    let b = sample_ir(false).render_mermaid();
    assert_eq!(a, b, "deterministic output");

    // Node aliases are assigned in sorted-id order; ids are deterministic.
    assert!(a.contains("flowchart LR"));
    assert!(a.contains("\"helper\""));
    assert!(a.contains("\"main\""));
    assert!(a.contains("-->"));
    assert!(!a.contains("truncated"));
}

#[test]
fn truncation_metadata_is_reported() {
    let mermaid = sample_ir(true).render_mermaid();
    assert!(mermaid.contains("%% truncated: budgets exceeded"));
    let plantuml = sample_ir(true).render_plantuml();
    assert!(plantuml.contains("' truncated: budgets exceeded"));
}

#[test]
fn plantuml_call_graph_fixture() {
    let out = sample_ir(false).render_plantuml();
    assert!(out.starts_with("@startuml\n"));
    assert!(out.contains("[\"helper\"] as N0"));
    assert!(out.contains("[\"main\"] as N1"));
    assert!(out.contains("N1 --> N0 : calls"));
    assert!(out.trim_end().ends_with("@enduml"));
}

#[test]
fn sequence_ir_is_static_approximate() {
    let ir = sequence_ir(
        &["code:symbol:1".to_string(), "code:symbol:2".to_string()],
        |id| format!("label-{id}"),
    );
    assert_eq!(ir.kind, VisKind::Sequence);
    assert!(
        ir.approximate,
        "sequence views are labeled static/approximate"
    );

    let mermaid = ir.render_mermaid();
    assert!(mermaid.starts_with("sequenceDiagram"));
    assert!(mermaid.contains("participant"));
    assert!(mermaid.contains("->>"));
    assert!(mermaid.contains("%% static/approximate"));

    let plantuml = ir.render_plantuml();
    assert!(plantuml.contains("participant"));
    assert!(plantuml.contains("' static/approximate"));
}

#[test]
fn empty_ir_renders() {
    let ir = VisIr {
        kind: VisKind::Cfg,
        nodes: Vec::new(),
        edges: Vec::new(),
        truncated: false,
        approximate: true,
    };
    assert!(ir.render_mermaid().contains("flowchart TD"));
    assert!(ir.render_plantuml().starts_with("@startuml"));
}
