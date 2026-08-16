//! Bounded static-analysis visualization IR -> Mermaid / PlantUML.

use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VisKind {
    CallGraph,
    ClassGraph,
    Sequence,
    Cfg,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VisNode {
    pub id: String,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VisEdge {
    pub source: String,
    pub target: String,
    pub label: String,
    pub certainty: Option<String>,
}

/// Bounded visualization IR with truncation/approximation metadata.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VisIr {
    pub kind: VisKind,
    pub nodes: Vec<VisNode>,
    pub edges: Vec<VisEdge>,
    pub truncated: bool,
    pub approximate: bool,
}

impl VisIr {
    pub fn render_mermaid(&self) -> String {
        let mut out = match self.kind {
            VisKind::CallGraph => self.mermaid_flow("flowchart LR"),
            VisKind::ClassGraph => self.mermaid_flow("flowchart TD"),
            VisKind::Sequence => self.mermaid_sequence(),
            VisKind::Cfg => self.mermaid_flow("flowchart TD"),
        };
        out.push_str(&self.mermaid_notes());
        out
    }

    pub fn render_plantuml(&self) -> String {
        let mut out = match self.kind {
            VisKind::CallGraph => self.plantuml_flow("-->"),
            VisKind::ClassGraph => self.plantuml_flow("-->"),
            VisKind::Sequence => self.plantuml_sequence(),
            VisKind::Cfg => self.plantuml_flow("-->"),
        };
        out.push_str(&self.plantuml_notes());
        out
    }

    fn mermaid_flow(&self, header: &str) -> String {
        let aliases = aliases(&self.nodes);
        let mut out = String::from(header);
        out.push('\n');
        for node in &self.nodes {
            out.push_str(&format!("  {}[\"{}\"]\n", aliases[&node.id], node.label));
        }
        for edge in sorted_edges(&self.edges) {
            out.push_str(&format!(
                "  {} --> {}\n",
                aliases[&edge.source], aliases[&edge.target]
            ));
        }
        out
    }

    fn mermaid_sequence(&self) -> String {
        let aliases = aliases(&self.nodes);
        let mut out = String::from("sequenceDiagram\n");
        for node in &self.nodes {
            out.push_str(&format!(
                "  participant {} as {}\n",
                aliases[&node.id], node.label
            ));
        }
        for edge in sorted_edges(&self.edges) {
            out.push_str(&format!(
                "  {}->>{}: {}\n",
                aliases[&edge.source], aliases[&edge.target], edge.label
            ));
        }
        out
    }

    fn plantuml_flow(&self, arrow: &str) -> String {
        let aliases = aliases(&self.nodes);
        let mut out = String::from("@startuml\n");
        for node in &self.nodes {
            out.push_str(&format!(
                "  [\"{}\"] as {}\n",
                node.label, aliases[&node.id]
            ));
        }
        for edge in sorted_edges(&self.edges) {
            out.push_str(&format!(
                "  {} {} {} : {}\n",
                aliases[&edge.source], arrow, aliases[&edge.target], edge.label
            ));
        }
        out.push_str("@enduml\n");
        out
    }

    fn plantuml_sequence(&self) -> String {
        let aliases = aliases(&self.nodes);
        let mut out = String::from("@startuml\n");
        for node in &self.nodes {
            out.push_str(&format!(
                "  participant \"{}\" as {}\n",
                node.label, aliases[&node.id]
            ));
        }
        for edge in sorted_edges(&self.edges) {
            out.push_str(&format!(
                "  {} -> {} : {}\n",
                aliases[&edge.source], aliases[&edge.target], edge.label
            ));
        }
        out.push_str("@enduml\n");
        out
    }

    fn mermaid_notes(&self) -> String {
        let mut notes = String::new();
        if self.approximate {
            notes.push_str("%% static/approximate\n");
        }
        if self.truncated {
            notes.push_str("%% truncated: budgets exceeded\n");
        }
        notes
    }

    fn plantuml_notes(&self) -> String {
        let mut notes = String::new();
        if self.approximate {
            notes.push_str("' static/approximate\n");
        }
        if self.truncated {
            notes.push_str("' truncated: budgets exceeded\n");
        }
        notes
    }
}

fn aliases(nodes: &[VisNode]) -> BTreeMap<String, String> {
    let mut sorted: Vec<&VisNode> = nodes.iter().collect();
    sorted.sort_by(|a, b| a.id.cmp(&b.id));
    sorted
        .into_iter()
        .enumerate()
        .map(|(i, n)| (n.id.clone(), format!("N{i}")))
        .collect()
}

fn sorted_edges(edges: &[VisEdge]) -> Vec<&VisEdge> {
    let mut sorted: Vec<&VisEdge> = edges.iter().collect();
    sorted.sort_by(|a, b| (&a.source, &a.target, &a.label).cmp(&(&b.source, &b.target, &b.label)));
    sorted
}

/// Build a deterministic call-graph IR from traversed edges.
pub fn call_graph_ir(nodes: Vec<VisNode>, edges: Vec<VisEdge>, truncated: bool) -> VisIr {
    VisIr {
        kind: VisKind::CallGraph,
        nodes,
        edges,
        truncated,
        approximate: false,
    }
}

/// Build a static-sequence IR along a path (labeled static/approximate).
pub fn sequence_ir(path: &[String], label_of: impl Fn(&str) -> String) -> VisIr {
    let mut nodes = Vec::new();
    let mut edges = Vec::new();
    for (i, id) in path.iter().enumerate() {
        nodes.push(VisNode {
            id: id.clone(),
            label: label_of(id),
        });
        if i > 0 {
            edges.push(VisEdge {
                source: path[i - 1].clone(),
                target: id.clone(),
                label: "call".to_string(),
                certainty: None,
            });
        }
    }
    VisIr {
        kind: VisKind::Sequence,
        nodes,
        edges,
        truncated: false,
        approximate: true,
    }
}
