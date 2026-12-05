//! Dashboard's newest events (temper/docs/design/client/pages/home.md, 1.1, Latest).
use super::super::{Root, decided};
use alloc::boxed::Box;
use core::cmp::Reverse;
use skein_lib::{List, Map, Wall};
use temper_client_protocol_wire::v1::ChangesLanded;

pub const LATEST_ROWS: u32 = 5;

#[derive(Debug, PartialEq, Eq)]
pub struct LatestEvents {
    pub rows: Box<[LatestRow]>,
    pub expires: Option<Wall>,
    pub refused: [Option<jig_client::TooLarge>; 2],
}

impl LatestEvents {
    #[must_use]
    pub fn empty() -> Self {
        Self { rows: Box::default(), expires: None, refused: [None, None] }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct LatestRow {
    pub kind: LatestKind,
    pub title: Box<[u8]>,
    pub at: Wall,
}

// Landings come first when the wall is the same.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum LatestKind {
    Landed,
    Started,
}

pub(super) fn facts(
    root: &dyn Root,
    project: u32,
    wall: Wall,
    landings: &[&ChangesLanded],
    changes_too_large: Option<jig_client::TooLarge>,
) -> LatestEvents {
    let pages = root.pages();
    // Read the document, not Decided for you's seven rows: non-starts do not count here.
    let (decisions, decided_too_large) = match pages.decisions(project) {
        decided::Document::Delivered(document) => (document.rows.as_slice(), None),
        decided::Document::TooLarge(refused) => (&[][..], Some(refused)),
        decided::Document::Unwatched | decided::Document::Unknown | decided::Document::Ended => (&[][..], None),
    };
    let bound = u32::try_from(landings.len().saturating_add(decisions.len())).expect("two bounded documents fit");
    let mut candidates = Map::with_capacity(bound);
    for (index, row) in landings.iter().enumerate() {
        let title = match &row.goal {
            Some(goal) => goal.title.as_ref(),
            None => row.title.as_ref(),
        };
        candidates
            .insert((Reverse(row.at), LatestKind::Landed, row.task, index), title)
            .expect("one candidate per landing");
    }
    let mut expires: Option<Wall> = None;
    for (index, row) in decisions.iter().enumerate() {
        if let Some(title) = &row.goal_title
            && let Some(end) = decided::showing_until(row.at, wall)
        {
            expires = Some(match expires {
                Some(until) => until.min(end),
                None => end,
            });
            candidates
                .insert((Reverse(row.at), LatestKind::Started, row.task, index), title.as_ref())
                .expect("one candidate per decision");
        }
    }
    let mut rows = List::with_capacity(LATEST_ROWS);
    for ((Reverse(at), kind, _, _), title) in &candidates {
        rows.push(LatestRow { at: Wall::from_nanos(*at), kind: *kind, title: (*title).into() })
            .expect("Latest keeps five rows");
        if rows.len() == LATEST_ROWS {
            break;
        }
    }
    LatestEvents { rows: rows.into_boxed(), expires, refused: [changes_too_large, decided_too_large] }
}
