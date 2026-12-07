//! Reading and following a log (skein/docs/design/ui/web/patches.md, 1).

use skein_ui::NodeId;

use super::{Event, Op};

pub(super) trait Scroll {
    fn top(&self) -> i32;
    fn height(&self) -> i32;
    fn viewport(&self) -> i32;
    fn set_top(&self, top: i32);
}

pub(super) fn measure(host: &impl Scroll, node: NodeId) -> Event {
    Event::Scrolled { node, top: host.top(), height: host.height(), viewport: host.viewport() }
}

pub(super) fn to_end(host: &impl Scroll) {
    // CSSOM clamps scrollTop to the current range. Don't read scrollHeight
    // to compute an out-of-range position the browser will clamp anyway.
    host.set_top(i32::MAX);
}

pub(super) enum Turn<'a> {
    Now(&'a Op),
    FinishWrites { requested_focus: Option<NodeId> },
    Follow(NodeId),
    Restore(NodeId),
    Measure(NodeId),
}

// A tree's focus request (Focus and Reveal) sees dialogs already shown.
// Capture and incidental focus and movement keep their places in the turn;
// follow and restore see the completed DOM, and measurements come last.
pub(super) fn replay(ops: &[Op], mut run: impl FnMut(Turn<'_>)) {
    let mut request = None;
    let mut first_move = ops.len();
    let mut first_measure = ops.len();
    for (at, op) in ops.iter().enumerate() {
        if request.is_some_and(|(focus, _)| at == focus + 1) {
            continue; // The Reveal half of the request.
        }
        if let Op::Focus { node } = op
            && let Some(Op::Reveal { node: target }) = ops.get(at + 1)
            && node == target
        {
            request = Some((at, *node));
        } else if let Op::ScrollEnd { .. } | Op::PutView { .. } = op {
            first_move = first_move.min(at);
        } else if let Op::Measure { .. } = op {
            first_measure = first_measure.min(at);
        } else {
            run(Turn::Now(op));
        }
    }
    run(Turn::FinishWrites { requested_focus: request.map(|(_, node)| node) });
    if let Some((at, _)) = request {
        run(Turn::Now(&ops[at]));
        run(Turn::Now(&ops[at + 1]));
    }
    for op in &ops[first_move..] {
        if let Op::ScrollEnd { node } = op {
            run(Turn::Follow(*node));
        } else if let Op::PutView { node } = op {
            run(Turn::Restore(*node));
        }
    }
    for op in &ops[first_measure..] {
        if let Op::Measure { node } = op {
            run(Turn::Measure(*node));
        }
    }
}

#[cfg(test)]
#[path = "../tests/page/scroll.rs"]
mod tests;
