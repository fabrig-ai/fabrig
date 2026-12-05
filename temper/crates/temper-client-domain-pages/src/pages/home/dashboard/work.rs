//! The Work tile counts Work's placed In flight cards (temper/docs/design/client/pages/home.md, 1.1, Work).
use super::{LINGER, name_slots};
use crate::pages::{
    Root, changes,
    work::{self, WorkState},
};
use core::cmp::Reverse;
use jig_client::{State, TooLarge};
use skein_lib::{List, Map, Time, Wall, earliest};

const STATES: [WorkState; 8] = [
    WorkState::NeedsYou,
    WorkState::Stuck,
    WorkState::Failed,
    WorkState::Repairing,
    WorkState::Landing,
    WorkState::Moving,
    WorkState::Waiting,
    WorkState::Paused,
];
const WIDE: u32 = 6;
const NARROW: u32 = 3;

const fn prioritized(state: WorkState) -> bool {
    match state {
        WorkState::NeedsYou | WorkState::Stuck | WorkState::Failed => true,
        WorkState::Repairing | WorkState::Landing | WorkState::Moving | WorkState::Waiting | WorkState::Paused => false,
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct WorkTile {
    pub count: u32,
    /// Whether the stuck count is positive.
    pub signal: bool,
    pub rows: List<WorkRow>,
    pub wide_other: u32,
    pub narrow_other: u32,
    pub reds: Option<RedsRow>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WorkRow {
    pub state: WorkState,
    pub count: u32,
    pub wide_only: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RedsRow {
    pub count: u32,
    pub wide_only: bool,
}

#[derive(Debug)]
pub(super) struct Kept {
    // Only a usable replacement starts a fade, independently of whether it is visible in either cut.
    current: Result<Option<Counts>, TooLarge>,
    last: [u32; STATES.len()],
    until: [Option<Time>; STATES.len()],
    last_reds: u32,
    reds_until: Option<Time>,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Counts {
    total: u32,
    by_state: [u32; STATES.len()],
    reds: u32,
}

impl Kept {
    pub(super) const fn new() -> Self {
        Self { current: Ok(None), last: [0; STATES.len()], until: [None; STATES.len()], last_reds: 0, reds_until: None }
    }

    pub(super) fn accept(&mut self, current: Result<Option<Counts>, TooLarge>, now: Time) {
        if let Ok(Some(counts)) = current {
            for ((previous, until), count) in self.last.iter().zip(&mut self.until).zip(counts.by_state) {
                linger(*previous, count, until, now);
            }
            linger(self.last_reds, counts.reds, &mut self.reds_until, now);
            self.last_reds = counts.reds;
            self.last = counts.by_state;
        }
        self.current = current;
    }

    pub(super) fn next_deadline(&self) -> Option<Time> {
        let mut next = self.reds_until;
        for until in self.until {
            next = earliest(next, until);
        }
        next
    }

    pub(super) fn fire(&mut self, now: Time) -> bool {
        let mut expired = fire(&mut self.reds_until, now);
        for until in &mut self.until {
            expired |= fire(until, now);
        }
        if let Ok(Some(_)) = self.current {
            return expired;
        }
        false
    }

    pub(super) fn tile(&self) -> Result<Option<WorkTile>, TooLarge> {
        let Some(counts) = self.current? else { return Ok(None) };
        let mut ranked = Map::with_capacity(u32::try_from(STATES.len()).expect("fixed state count"));
        let mut signal = false;
        for (index, (state, count)) in STATES.into_iter().zip(counts.by_state).enumerate() {
            if count > 0 {
                signal |= state == WorkState::Stuck;
                let prioritized = prioritized(state);
                // Prioritized states keep display order; the rest rank by count, then display order.
                let rank = if prioritized { 0 } else { count };
                ranked.insert((!prioritized, Reverse(rank), index), state).expect("one rank per positive state");
            }
        }
        let wide = self.cut(&ranked, WIDE, counts.reds > 0);
        let narrow = self.cut(&ranked, NARROW, counts.reds > 0);
        let mut rows = List::with_capacity(WIDE);
        let (mut wide_other, mut narrow_other) = (counts.total, counts.total);
        for (state, count) in STATES.into_iter().zip(counts.by_state) {
            if wide.states.as_slice().contains(&state) {
                wide_other = wide_other.checked_sub(count).expect("each wide state counted once");
                let wide_only = !narrow.states.as_slice().contains(&state);
                if !wide_only {
                    narrow_other = narrow_other.checked_sub(count).expect("each narrow state counted once");
                }
                rows.push(WorkRow { state, count, wide_only }).expect("wide states fit");
            }
        }
        let reds = wide.reds.then_some(RedsRow { count: counts.reds, wide_only: !narrow.reds });
        Ok(Some(WorkTile { count: counts.total, signal, rows, wide_other, narrow_other, reds }))
    }

    fn cut(&self, ranked: &Map<(bool, Reverse<u32>, usize), WorkState>, lines: u32, positive_reds: bool) -> Cut {
        let state_lines = lines.checked_sub(u32::from(positive_reds)).expect("the cut has a line for reds");
        let slots = name_slots(ranked.len(), state_lines);
        let mut cut = List::with_capacity(slots);
        for (_, state) in ranked {
            if cut.room() == 0 {
                break;
            }
            cut.push(*state).expect("ranked state fits");
        }
        for (state, until) in STATES.into_iter().zip(self.until) {
            if cut.room() == 0 {
                break;
            }
            if until.is_some() {
                cut.push(state).expect("lingering state fits");
            }
        }
        let reds = positive_reds || (cut.room() > 0 && self.reds_until.is_some());
        Cut { states: cut, reds }
    }
}

struct Cut {
    states: List<WorkState>,
    reds: bool,
}

fn linger(previous: u32, count: u32, until: &mut Option<Time>, now: Time) {
    if count > 0 {
        *until = None;
    } else if previous > 0 {
        *until = Some(now.saturating_add(LINGER));
    }
}

fn fire(until: &mut Option<Time>, now: Time) -> bool {
    if let Some(at) = *until
        && at <= now
    {
        *until = None;
        return true;
    }
    false
}

/// Don't turn a missing or refused source into a usable zero just because Work can place its other rows.
pub(super) fn counts(root: &dyn Root, project: u32, wall: Wall) -> Result<Option<Counts>, TooLarge> {
    let pages = root.pages();
    let client = root.client();
    let (Some(goals), Some(milestones), Some(chats), Some(changes), Some(needs)) =
        (pages.goals(), pages.milestones(), pages.chats(), pages.changes(), &pages.needs().project)
    else {
        return Ok(None);
    };
    if pages.project() != Some(project) || needs.number != project || changes.project != project {
        return Ok(None);
    }
    if let Some(refused) = [
        goals.too_large(client),
        milestones.too_large(client),
        chats.too_large(client),
        changes.too_large(client),
        pages.needs().project_too_large(client, project),
    ]
    .into_iter()
    .flatten()
    .next()
    {
        return Err(refused);
    }
    let changes_shown = match changes.state() {
        changes::State::Shown(_) => true,
        changes::State::Loading | changes::State::Ended => false,
    };
    if !goals.usable(client)
        || !milestones.usable(client)
        || !chats.usable(client)
        || !usable_needs(root, needs)
        || !changes_shown
    {
        return Ok(None);
    }
    let Some(facts) = work::facts(root, project) else { return Ok(None) };
    let work = work::place(&facts, wall);
    if !work.known {
        return Ok(None);
    }
    let mut by_state = [0_u32; STATES.len()];
    let mut reds = 0_u32;
    for card in &work.in_flight {
        reds = reds.checked_add(u32::from(card.reds_owed > 0)).expect("in flight count fits");
        let class = work::state(root, &facts, card);
        for (state, count) in STATES.into_iter().zip(&mut by_state) {
            if state == class {
                *count = count.checked_add(1).expect("in flight count fits");
                break;
            }
        }
    }
    Ok(Some(Counts { total: work.in_flight.len(), by_state, reds }))
}

fn usable_needs(root: &dyn Root, needs: &crate::pages::needs::Project) -> bool {
    if !needs.ended
        && let Some(document) = root.client().document(needs.handle)
        && document.state != State::Ended
        && needs.latest(root.client()).is_some()
    {
        return true;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::{Counts, Kept, STATES, Time, WorkRow, WorkState};

    #[test]
    fn work_tile_accents_only_a_positive_stuck_count() {
        const ONE_CARD: u32 = 1;
        let empty = Counts { total: 0, by_state: [0; STATES.len()], reds: 0 };
        for (index, state) in STATES.into_iter().enumerate() {
            let mut kept = Kept::new();
            let mut counts = empty;
            counts.total = ONE_CARD;
            *counts.by_state.get_mut(index).unwrap() = ONE_CARD;
            kept.accept(Ok(Some(counts)), Time::ZERO);
            let tile = kept.tile().unwrap().unwrap();
            assert_eq!(tile.signal, state == WorkState::Stuck, "positive {state:?}");

            kept.accept(Ok(Some(empty)), Time::ZERO);
            let tile = kept.tile().unwrap().unwrap();
            assert!(!tile.signal, "lingering {state:?}");
            assert_eq!(tile.rows.as_slice(), &[WorkRow { state, count: 0, wide_only: false }]);
        }
    }

    #[test]
    fn work_tile_reserves_reds_in_both_cuts_without_counting_them_in_other() {
        use super::RedsRow;
        use WorkState::{Failed, Moving, NeedsYou, Repairing, Stuck};
        // Thirteen pieces total: one of the held pieces and three of the moving ones owe reds.
        const TOTAL: u32 = 13;
        const REDS: u32 = 4;
        let by_state = [1, 1, 1, 3, 2, 4, 1, 0];
        let ordinary = [(NeedsYou, false), (Stuck, false), (Failed, true), (Repairing, true), (Moving, true)];
        let with_reds = [(NeedsYou, false), (Stuck, true), (Failed, true), (Moving, true)];
        for (reds, expected, other, red_row) in [
            (0, ordinary.as_slice(), (3, 11), None),
            (REDS, with_reds.as_slice(), (6, 12), Some(RedsRow { count: REDS, wide_only: false })),
        ] {
            let mut kept = Kept::new();
            kept.accept(Ok(Some(Counts { total: TOTAL, by_state, reds })), Time::ZERO);
            let tile = kept.tile().unwrap().unwrap();
            let mut selected = skein_lib::List::with_capacity(tile.rows.len());
            for row in &tile.rows {
                selected.push((row.state, row.wide_only)).unwrap();
            }
            assert_eq!(tile.count, TOTAL);
            assert_eq!(selected.as_slice(), expected);
            assert_eq!((tile.wide_other, tile.narrow_other), other);
            assert_eq!(tile.reds, red_row);
        }
    }
}
