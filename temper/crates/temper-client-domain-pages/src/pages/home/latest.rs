//! Dashboard's newest events (temper/docs/design/client/pages/home.md, 1.1, Latest).
use super::super::{Root, changes, decided};
use alloc::boxed::Box;
use core::cmp::Reverse;
use skein_lib::{List, Map, Set, Wall};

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

#[derive(Debug)]
struct Candidate<'a> {
    title: &'a [u8],
    landed_goal: Option<u64>,
}

pub(super) fn facts(root: &dyn Root, project: u32, wall: Wall) -> LatestEvents {
    let pages = root.pages();
    let (landings, changes_too_large) = match pages.changes() {
        Some(changes) if changes.project == project => {
            let refused = changes.too_large(root.client());
            let rows = match changes.state() {
                changes::State::Shown(panel) if refused.is_none() => panel.landed_default.as_slice(),
                changes::State::Loading | changes::State::Shown(_) | changes::State::Ended => &[],
            };
            (rows, refused)
        }
        Some(_) | None => (&[][..], None),
    };
    // Read the document, not Decided for you's seven rows: non-starts do not count here.
    let (decisions, decided_too_large) = match pages.decisions(project) {
        decided::Document::Delivered(document) => (document.rows.as_slice(), None),
        decided::Document::TooLarge(refused) => (&[][..], Some(refused)),
        decided::Document::Unwatched | decided::Document::Unknown | decided::Document::Ended => (&[][..], None),
    };
    let bound = u32::try_from(landings.len().saturating_add(decisions.len())).expect("two bounded documents fit");
    let mut candidates = Map::with_capacity(bound);
    for (index, row) in landings.iter().enumerate() {
        let candidate = match &row.goal {
            Some(goal) => Candidate { title: &goal.title, landed_goal: Some(goal.task) },
            None => Candidate { title: &row.title, landed_goal: None },
        };
        candidates
            .insert((Reverse(row.at), LatestKind::Landed, row.task, index), candidate)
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
                .insert((Reverse(row.at), LatestKind::Started, row.task, index), Candidate { title, landed_goal: None })
                .expect("one candidate per decision");
        }
    }
    let mut rows = List::with_capacity(LATEST_ROWS);
    let mut goals = Set::with_capacity(LATEST_ROWS);
    for ((Reverse(at), kind, _, _), row) in &candidates {
        if let Some(goal) = row.landed_goal
            && !goals.insert(goal).expect("at most one goal per row")
        {
            continue;
        }
        rows.push(LatestRow { at: Wall::from_nanos(*at), kind: *kind, title: row.title.into() })
            .expect("Latest keeps five rows");
        if rows.len() == LATEST_ROWS {
            break;
        }
    }
    LatestEvents { rows: rows.into_boxed(), expires, refused: [changes_too_large, decided_too_large] }
}
