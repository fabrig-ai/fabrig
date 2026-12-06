//! Navigation effects before and after the DOM patches (temper/docs/design/client/web/addresses.md, 1).
use crate::host::Viewport;
use jig_client::thread::{Reading, Thread, window::End};
use skein_ui::{Node, Role, Tree};
use skein_ui_web::page::Op;

#[cfg(target_arch = "wasm32")]
pub(crate) mod web;

/// The selected Tasks document, not the full task page or the census.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct TaskFrame {
    pub selection: (u32, u64),
    pub content: Content,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Content {
    Pending,
    NoTurns,
    Turns(Turns),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Turns {
    oldest: u64,
    loaded: u64,
    live_edge: bool,
    reading_older: bool,
}

impl Content {
    pub fn transcript(thread: &Thread) -> Self {
        let rows = &thread.lines.rows;
        let oldest = rows.len().checked_sub(1).and_then(|at| rows.get(at));
        match oldest {
            Some(row) => Self::Turns(Turns {
                oldest: row.source.position,
                loaded: thread.loaded,
                live_edge: thread.lines.edges.reaches(End::Before),
                reading_older: matches!(thread.reading, Some(Reading::Older)),
            }),
            None if thread.reading.is_some() => Self::Pending,
            None => Self::NoTurns,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Motion {
    None,
    OpenTail,
    MaintainTail,
    FollowTail,
    HoldTurn,
}

pub(crate) struct Tasks {
    opening: bool,
    painted: Option<TaskFrame>,
    earlier: bool,
    reset: bool,
}

impl Default for Tasks {
    fn default() -> Self {
        Self { opening: true, painted: None, earlier: false, reset: false }
    }
}

impl Tasks {
    pub fn reported(
        &mut self,
        before: Option<TaskFrame>,
        after: Option<TaskFrame>,
        returning: bool,
        viewport: Option<Viewport>,
    ) {
        if returning || matches!(viewport, Some(Viewport::Top | Viewport::Keep)) {
            *self = Self { opening: !returning, reset: true, ..Self::default() };
        } else if let Some((old, new)) = same_turns(before, after)
            && old.reading_older
            && new.oldest < old.oldest
        {
            // A held read can answer between two paints. Sample geometry at replay, not at the click.
            self.earlier = true;
        }
    }

    pub fn paint(&mut self, next: Option<TaskFrame>) -> Plan {
        let ready = !next.is_some_and(|frame| frame.content == Content::Pending);
        let previous = core::mem::replace(&mut self.painted, next);
        let earlier = core::mem::take(&mut self.earlier);
        let motion = if self.opening && ready {
            self.opening = false;
            if next.is_some_and(|frame| matches!(frame.content, Content::Turns(Turns { live_edge: true, .. }))) {
                Motion::OpenTail
            } else {
                Motion::None
            }
        } else if let Some((old, new)) = same_turns(previous, next) {
            if earlier {
                Motion::HoldTurn
            } else if old.live_edge && new.live_edge {
                // The "now" line can grow the live edge before a commit is loaded.
                if new.loaded > old.loaded { Motion::FollowTail } else { Motion::MaintainTail }
            } else {
                Motion::None
            }
        } else {
            Motion::None
        };
        Plan { ready, motion, reset: core::mem::take(&mut self.reset) }
    }
}

fn same_turns(before: Option<TaskFrame>, after: Option<TaskFrame>) -> Option<(Turns, Turns)> {
    let (before, after) = (before?, after?);
    if before.selection != after.selection {
        return None;
    }
    let (Content::Turns(old), Content::Turns(new)) = (before.content, after.content) else { return None };
    Some((old, new))
}

pub(crate) struct Plan {
    pub ready: bool,
    pub motion: Motion,
    pub reset: bool,
}

#[derive(Clone, Copy)]
struct Scrollport {
    top: i32,
    height: i32,
    viewport: i32,
    live_tail: bool,
}

impl Scrollport {
    fn end(self) -> i32 {
        (self.height - self.viewport).max(0)
    }

    fn at_end(self) -> bool {
        // The DOM dimensions are rounded to whole CSS pixels.
        self.top >= self.end() - 1
    }

    fn latest(self, unseen: bool) -> bool {
        unseen && self.live_tail && !self.at_end()
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Placement {
    Keep,
    Tail,
    Anchor { unseen: bool },
}

impl Motion {
    fn placement(self, before: Option<Scrollport>) -> Placement {
        match self {
            Self::None => Placement::Keep,
            Self::OpenTail => Placement::Tail,
            Self::HoldTurn => Placement::Anchor { unseen: false },
            Self::MaintainTail | Self::FollowTail => match before {
                Some(port) if port.live_tail && port.at_end() => Placement::Tail,
                Some(port) if port.live_tail && self == Self::FollowTail => Placement::Anchor { unseen: true },
                Some(_) | None => Placement::Keep,
            },
        }
    }
}

/// A vertical band in scrollport coordinates.
#[derive(Clone, Copy)]
struct Band {
    top: f64,
    bottom: f64,
}

impl Band {
    fn sees(self, item: Self) -> bool {
        self.top < self.bottom && item.top < self.bottom && item.bottom > self.top && item.top < item.bottom
    }

    fn turn_anchor(self, turn: Self) -> Option<Anchor> {
        if !self.sees(turn) {
            return None;
        }
        // Earlier turns may supply an incoming disclosure above a kept reply.
        // When the turn's start is hidden, keep its end with the words in view.
        Some(if turn.top < self.top { Anchor::Bottom(turn.bottom) } else { Anchor::Top(turn.top) })
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Anchor {
    Top(f64),
    Bottom(f64),
}

fn surviving_turn_delta(mut turns: impl Iterator<Item = (Anchor, Option<Band>)>) -> Option<f64> {
    turns.find_map(|(anchor, after)| {
        let after = after?;
        Some(match anchor {
            Anchor::Top(before) => after.top - before,
            Anchor::Bottom(before) => after.bottom - before,
        })
    })
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Entry {
    Show { path: Box<[u8]>, replace: bool, keep: bool },
    Checkpoint,
}

pub(crate) fn entry(show: Option<(Box<[u8]>, bool)>, viewport: Option<Viewport>) -> Option<Entry> {
    let keep = viewport == Some(Viewport::Keep);
    match show {
        Some((path, replace)) => Some(Entry::Show { path, replace, keep }),
        None if keep => Some(Entry::Checkpoint),
        None => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Effect {
    Top,
    Heading { new_page: bool },
    CancelHeading,
    Restore,
}

pub(crate) fn requested_focus<'a>(tree: &'a Tree, ops: &[Op]) -> Option<&'a Node> {
    ops.iter().rev().find_map(|op| {
        let Op::Focus { node } = op else { return None };
        tree.nodes().iter().find(|made| made.id == *node && made.focus.is_some())
    })
}

impl Viewport {
    pub(crate) fn after_patches(self, focus: Option<&Node>, ops: &[Op]) -> &'static [Effect] {
        match self {
            // A navigation to a section has already focused and revealed its heading during replay.
            Self::Top
                if focus.is_some_and(|node| {
                    matches!(node.role, Role::Heading { .. }) && ops.contains(&Op::Reveal { node: node.id })
                }) =>
            {
                &[Effect::CancelHeading]
            }
            Self::Top => &[Effect::Top, Effect::Heading { new_page: true }, Effect::Restore],
            // An in-place replacement does not discard a traversal's pending scroll.
            Self::Restore | Self::InPlace => &[Effect::Heading { new_page: false }, Effect::Restore],
            Self::Keep => &[Effect::CancelHeading],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const VIEW: Band = Band { top: 0.0, bottom: 425.0 };
    const SHORT: Scrollport = Scrollport { top: 0, height: 80, viewport: 80, live_tail: true };
    const AT_TAIL: Scrollport = Scrollport { top: 900, height: 1325, viewport: 425, live_tail: true };
    const READING: Scrollport = Scrollport { top: 720, ..AT_TAIL }; // 180 px above the live end.

    #[test]
    fn short_and_long_transcripts_follow_at_their_end() {
        for (port, end) in [(SHORT, 0), (AT_TAIL, 900)] {
            assert_eq!(port.end(), end);
            for motion in [Motion::MaintainTail, Motion::FollowTail] {
                assert_eq!(motion.placement(Some(port)), Placement::Tail);
            }
        }
    }

    #[test]
    fn only_a_live_append_away_from_tail_announces_latest() {
        for (motion, placement) in [
            (Motion::None, Placement::Keep),
            (Motion::MaintainTail, Placement::Keep),
            (Motion::HoldTurn, Placement::Anchor { unseen: false }),
            (Motion::FollowTail, Placement::Anchor { unseen: true }),
        ] {
            assert_eq!(motion.placement(Some(READING)), placement);
        }
        assert!(!READING.latest(false), "scrolling up alone does not announce a turn");
    }

    #[test]
    fn latest_remains_until_the_reader_reaches_the_end() {
        const AFTER_FIRST: i32 = 1395;
        const AFTER_SECOND: i32 = 1465;
        const NEW_END: i32 = AFTER_SECOND - AT_TAIL.viewport;
        let mut port = READING;
        for height in [AFTER_FIRST, AFTER_SECOND] {
            assert_eq!(Motion::FollowTail.placement(Some(port)), Placement::Anchor { unseen: true });
            // Neither append moved the surviving entry, so the offset stays put.
            port.height = height;
            assert!(port.latest(true));
        }
        assert!(!Scrollport { live_tail: false, ..port }.latest(true), "the Later control owns paging");
        // Latest targets the same position as native End.
        assert_eq!(port.end(), NEW_END);
        let bottom = Scrollport { top: NEW_END, ..port };
        assert!(!bottom.latest(true));
        assert_eq!(Motion::FollowTail.placement(Some(bottom)), Placement::Tail);
    }

    #[test]
    fn earlier_turns_correct_only_the_movement_of_a_survivor() {
        let first = Some(Band { top: 80.0, bottom: 100.0 });
        let second = Some(Band { top: 360.0, bottom: 380.0 });
        for (survivors, delta) in [([None, second], Some(240.0)), ([first, second], Some(0.0)), ([None, None], None)] {
            let anchors = [Anchor::Top(80.0), Anchor::Top(120.0)];
            assert_eq!(surviving_turn_delta(anchors.into_iter().zip(survivors)), delta);
        }
    }

    #[test]
    fn earlier_input_above_the_view_does_not_move_the_reply() {
        // A 240 px prepend and a 25 px newly established input move the reply down 265 px.
        let before = Band { top: -1327.0, bottom: 325.0 };
        let after = Band { top: -1087.0, bottom: 590.0 };
        let anchor = VIEW.turn_anchor(before).expect("the reply is still in view");
        assert_eq!(surviving_turn_delta(core::iter::once((anchor, Some(after)))), Some(265.0));
    }
}
