//! The welcome keeps its layout while the check runs: only the model's own line comes and goes
//! (temper/docs/design/client/pages/README.md).
#![expect(
    clippy::disallowed_methods,
    clippy::arithmetic_side_effects,
    reason = "tests compare semantic nodes by their positions in a small fixture tree"
)]
use super::{
    fixtures as f,
    model_check::{failed, fed, row, rows},
};
use skein_ui::{NodeId, Role};
use temper_client_domain as d;
use temper_client_protocol_wire::v1 as v;

/// Every node of the page but the model's line in the status pane, with what varies by delivery cleared.
fn without_models_line(view: &crate::View) -> Box<[skein_ui::Node]> {
    let nodes = view.tree().nodes();
    let pane = nodes
        .iter()
        .position(|node| {
            node.role == Role::Complementary && node.styles.as_slice().contains(&crate::look::WELCOME_STATUS)
        })
        .expect("welcome's side pane");
    let end = pane + usize::try_from(nodes[pane].size).expect("pane size");
    let start = nodes
        .iter()
        .enumerate()
        .skip(pane)
        .take(end - pane)
        .find_map(|(at, node)| {
            (node.role == Role::Paragraph
                && node.name.as_deref().is_some_and(|name| name.starts_with(b"Claude subscription")))
            .then_some(at)
        })
        .expect("Model's line after Forge's line");
    let removed = u32::try_from(end - start).expect("Model's nodes");
    nodes
        .iter()
        .enumerate()
        .filter_map(|(at, node)| {
            if (start..end).contains(&at) {
                return None;
            }
            let mut node = node.clone();
            // Allocation ids and write revisions vary with deliveries; every node's structure, content and
            // controls are compared.
            node.id = NodeId(0);
            if let Some(value) = &mut node.value {
                value.written = 0;
            }
            if at < start && at + usize::try_from(node.size).expect("node size") >= end {
                node.size -= removed;
            }
            Some(node)
        })
        .collect()
}

#[test]
fn the_welcomes_layout_doesnt_change_for_the_check() {
    let (mut root, trials, _) = fed(d::WayKind::Program);
    let views = |root: &d::Domain| [f::page_view(root), f::browser_page_view(root)];
    let before = views(&root).map(|view| without_models_line(&view));
    let states = [
        ("running its first step", row(v::TrialStep::Starts, v::TrialState::Running)),
        ("running its last", row(v::TrialStep::Answers, v::TrialState::Running)),
        ("answered", row(v::TrialStep::Answers, v::TrialState::Answered(v::TrialAnswered { seconds: 1 }))),
        ("stopped", row(v::TrialStep::Starts, failed(v::TrialWhy::Waited))),
    ];
    for (phase, state) in states {
        rows(&mut root, trials, &[state]);
        for (view, expected) in views(&root).iter().zip(&before) {
            let nodes = without_models_line(view);
            assert_eq!(nodes.len(), expected.len(), "{phase}: same nodes");
            for (at, (node, expected)) in nodes.iter().zip(expected).enumerate() {
                assert_eq!(node, expected, "{phase}: node {at}");
            }
        }
    }
}
