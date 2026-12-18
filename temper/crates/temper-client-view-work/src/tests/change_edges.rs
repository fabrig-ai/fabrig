//! What a change's panel draws at the edges of its life: an ended change, a closed pull, a rejected gate, a
//! failed CI (temper/docs/design/client/forge/README.md, 2).
use super::change::{contains, draw, joined, parts, repair, styled};
use super::fixtures as f;
use crate::look;
use skein_lib::List;
use temper_client_protocol_wire::v1 as w;

fn gate_rows(tree: &skein_ui::Tree) -> List<Box<[u8]>> {
    let rows = styled(tree, look::GATE);
    let mut texts = List::with_capacity(u32::try_from(rows.len()).unwrap());
    for index in &rows {
        texts.push(f::node_text(tree, *index)).unwrap();
    }
    texts
}

#[test]
fn an_ended_change_draws_its_ended_line_with_no_step_current() {
    let tree = draw(parts(w::Step::Ended));
    assert!(contains(&tree, "Change ended."));
    assert!(styled(&tree, look::STEP_CURRENT).is_empty());
    assert!(styled(&tree, look::STEP_DONE).is_empty());
}

#[test]
fn a_closed_pull_holds_the_panel_at_the_step_it_was_held_at() {
    for (step, current, held) in [
        (w::Step::Checking, 2, "Held while checking: "),
        (w::Step::Gating, 3, "Held while gating: "),
        (w::Step::First, 4, "Held while first in the queue: "),
    ] {
        let mut parts = parts(step);
        parts.hold = Some(w::Hold::Closed);
        parts.ci = w::Ci::Passed;
        let tree = draw(parts);
        let notice = styled(&tree, look::CHANGE_HOLD);
        assert_eq!(notice.len(), 1);
        assert_eq!(
            f::node_text(&tree, notice[0]).as_ref(),
            joined(&[held.as_bytes(), b"its pull request was closed on the forge."]).as_ref()
        );
        let steps = styled(&tree, look::STEP_CURRENT);
        assert_eq!(steps.len(), 1);
        assert_eq!(styled(&tree, look::STEP_DONE).len(), current, "{held}");
        assert_eq!(gate_rows(&tree).as_slice()[0].as_ref(), b"CI at its headPassed");
    }
}

#[test]
fn a_repair_names_what_asked_for_it_beside_the_gate_that_says_so() {
    for (reason, ci, verdict, line, row) in [
        (
            w::Reason::Gate(w::GateReason { gate: 1 }),
            w::Ci::Passed,
            w::Verdict::Changes,
            "Repairing: gate 1 asked for changes.",
            "Gate 1 · review · blockingChanges asked",
        ),
        (
            w::Reason::Ci,
            w::Ci::Failed,
            w::Verdict::Pending,
            "Repairing: CI failed at its head.",
            "CI at its headFailed",
        ),
    ] {
        let mut parts = parts(repair(reason));
        parts.ci = ci;
        parts.runs = Some(31);
        parts.gates = List::with_capacity(1);
        parts.gates.push(w::Gate { number: 1, kind: w::GateKind::Review, blocks: true, verdict }).unwrap();
        let tree = draw(parts);
        assert!(contains(&tree, line), "{line}");
        let mut found = false;
        for text in gate_rows(&tree).as_slice() {
            found |= text.as_ref() == row.as_bytes();
        }
        assert!(found, "{row}");
        assert!(f::find(&tree, skein_ui::Role::Link, b"Task 31").is_some(), "the repair's task is linked");
        assert!(contains(&tree, "Repairs 1 of 2"));
    }
}
