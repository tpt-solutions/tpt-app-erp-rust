//! K12: lot and batch trace tree (shared-kit.md).
//!
//! The server answers a trace request with the lineage already built. This module only lays that
//! tree out for reading; it never works out which lot went where.

use tpt_appfront::prelude::UITree;

/// One node of the trace as the server sent it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TraceNode {
    pub id: String,
    /// The record kind, for example "lot", "batch" or "shipment".
    pub kind: String,
    pub label: String,
    pub children: Vec<TraceNode>,
}

/// One line of the laid-out tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TraceRow {
    /// 1 for the root, 2 for its children, and so on. Matches the `aria-level` a tree would use.
    pub level: usize,
    pub id: String,
    pub text: String,
}

/// The rows of the tree in reading order (each node before its children).
pub fn rows(root: &TraceNode) -> Vec<TraceRow> {
    let mut out = Vec::new();
    collect(root, 1, &mut out);
    out
}

fn collect(node: &TraceNode, level: usize, out: &mut Vec<TraceRow>) {
    out.push(TraceRow {
        level,
        id: node.id.clone(),
        text: format!("{}{}: {}", "  ".repeat(level - 1), node.kind, node.label),
    });
    for child in &node.children {
        collect(child, level + 1, out);
    }
}

/// The trace as text rows. Each row is indented by its level.
pub fn view<Msg: Clone + 'static>(root: &TraceNode) -> UITree<Msg> {
    let lines = rows(root);
    UITree::container(|c| {
        c.heading(2, "Trace".to_string());
        for row in &lines {
            c.text(row.text.clone())
                .aria("level", row.level.to_string());
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(id: &str, kind: &str, children: Vec<TraceNode>) -> TraceNode {
        TraceNode {
            id: id.into(),
            kind: kind.into(),
            label: format!("{id}-label"),
            children,
        }
    }

    #[test]
    fn rows_are_in_reading_order_with_levels() {
        let tree = node(
            "ingredient",
            "lot",
            vec![node(
                "batch",
                "batch",
                vec![node("pack", "lot", vec![node("ship", "shipment", vec![])])],
            )],
        );
        let lines = rows(&tree);
        let ids: Vec<&str> = lines.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(ids, ["ingredient", "batch", "pack", "ship"]);
        let levels: Vec<usize> = lines.iter().map(|r| r.level).collect();
        assert_eq!(levels, [1, 2, 3, 4]);
    }

    #[test]
    fn a_single_lot_with_no_lineage_is_one_row() {
        let lines = rows(&node("only", "lot", vec![]));
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].text, "lot: only-label");
    }
}
