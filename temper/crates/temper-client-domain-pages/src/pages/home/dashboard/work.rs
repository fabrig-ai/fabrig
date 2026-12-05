//! The Work tile counts Work's placed In flight cards (temper/docs/design/client/pages/home.md, 1.1, Work).
use super::{LINGER, name_slots};
use crate::pages::{Root, attention::Attention, changes, chats, goals, work};
use core::cmp::Reverse;
use jig_client::{State, TooLarge, contract as c};
use skein_lib::{List, Map, Time, Wall, earliest};
use temper_client_domain_forge::parts::decode_hold_category;
use temper_client_protocol_wire::v1 as w;

const STATES: [WorkState; 9] = [
    WorkState::NeedsYou,
    WorkState::Stuck,
    WorkState::Failed,
    WorkState::RedOnMain,
    WorkState::Repairing,
    WorkState::Landing,
    WorkState::Moving,
    WorkState::Waiting,
    WorkState::Paused,
];
const WIDE: u32 = 6;
const NARROW: u32 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkState {
    NeedsYou,
    Stuck,
    Failed,
    RedOnMain,
    Repairing,
    Landing,
    Moving,
    Waiting,
    Paused,
}

impl WorkState {
    const fn prioritized(self) -> bool {
        match self {
            Self::NeedsYou | Self::Stuck | Self::Failed => true,
            Self::RedOnMain | Self::Repairing | Self::Landing | Self::Moving | Self::Waiting | Self::Paused => false,
        }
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
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WorkRow {
    pub state: WorkState,
    pub count: u32,
    pub wide_only: bool,
}

#[derive(Debug)]
pub(super) struct Kept {
    // Only a usable replacement starts a fade, independently of whether it is visible in either cut.
    current: Result<Option<Counts>, TooLarge>,
    last: [u32; STATES.len()],
    until: [Option<Time>; STATES.len()],
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Counts {
    total: u32,
    by_state: [u32; STATES.len()],
}

impl Kept {
    pub(super) const fn new() -> Self {
        Self { current: Ok(None), last: [0; STATES.len()], until: [None; STATES.len()] }
    }

    pub(super) fn accept(&mut self, current: Result<Option<Counts>, TooLarge>, now: Time) {
        if let Ok(Some(counts)) = current {
            for ((previous, until), count) in self.last.iter().zip(&mut self.until).zip(counts.by_state) {
                if count > 0 {
                    *until = None;
                } else if *previous > 0 {
                    *until = Some(now.saturating_add(LINGER));
                }
            }
            self.last = counts.by_state;
        }
        self.current = current;
    }

    pub(super) fn next_deadline(&self) -> Option<Time> {
        let mut next = None;
        for until in self.until {
            next = earliest(next, until);
        }
        next
    }

    pub(super) fn fire(&mut self, now: Time) -> bool {
        let mut expired = false;
        for until in &mut self.until {
            if let Some(at) = *until
                && at <= now
            {
                expired = true;
                *until = None;
            }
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
                let prioritized = state.prioritized();
                // Prioritized states keep display order; the rest rank by count, then display order.
                let rank = if prioritized { 0 } else { count };
                ranked.insert((!prioritized, Reverse(rank), index), state).expect("one rank per positive state");
            }
        }
        let wide = self.cut(&ranked, WIDE);
        let narrow = self.cut(&ranked, NARROW);
        let mut rows = List::with_capacity(WIDE);
        let (mut wide_other, mut narrow_other) = (counts.total, counts.total);
        for (state, count) in STATES.into_iter().zip(counts.by_state) {
            if wide.as_slice().contains(&state) {
                wide_other = wide_other.checked_sub(count).expect("each wide state counted once");
                let wide_only = !narrow.as_slice().contains(&state);
                if !wide_only {
                    narrow_other = narrow_other.checked_sub(count).expect("each narrow state counted once");
                }
                rows.push(WorkRow { state, count, wide_only }).expect("wide states fit");
            }
        }
        Ok(Some(WorkTile { count: counts.total, signal, rows, wide_other, narrow_other }))
    }

    fn cut(&self, ranked: &Map<(bool, Reverse<u32>, usize), WorkState>, lines: u32) -> List<WorkState> {
        let slots = name_slots(ranked.len(), lines);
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
        cut
    }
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
    for card in &work.in_flight {
        let class = classify(root, &facts, card);
        for (state, count) in STATES.into_iter().zip(&mut by_state) {
            if state == class {
                *count = count.checked_add(1).expect("in flight count fits");
                break;
            }
        }
    }
    Ok(Some(Counts { total: work.in_flight.len(), by_state }))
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

fn classify(root: &dyn Root, facts: &work::Facts, card: &work::Card) -> WorkState {
    let mut placed = false;
    match &card.attention {
        Some(Attention::Waits(_)) => return WorkState::NeedsYou,
        Some(Attention::Part(part)) => match part {
            w::Attention::Held(held) => {
                if let Some(reason) = decode_hold_category(&held.hold) {
                    if let c::HoldCategory::Placed { .. } = reason {
                        placed = true;
                    } else {
                        return WorkState::Stuck;
                    }
                }
            }
            w::Attention::ForgeHeld(_) => return WorkState::Stuck,
            w::Attention::Failed(_) => return WorkState::Failed,
            w::Attention::Repairing(_)
            | w::Attention::CloseRepairing(_)
            | w::Attention::HeldRepairing(_)
            | w::Attention::ForgeHeldRepairing(_) => return WorkState::Repairing,
            w::Attention::Reds(_) => return WorkState::RedOnMain,
        },
        None => {}
    }
    match card.item {
        work::Item::Milestone(task) => {
            if let Some(milestones) = root.pages().milestones() {
                if let Some(milestone) = milestones.milestone(task) {
                    match milestone.live_goals {
                        Some(w::MilestoneLiveGoals::Landing) => return WorkState::Landing,
                        Some(w::MilestoneLiveGoals::Waiting) => return WorkState::Waiting,
                        None => {}
                    }
                }
                if let Some(line) = goals::goal(milestones.lines(), &[], task) {
                    placed |= placed_hold(&line.chip);
                }
            }
        }
        work::Item::Goal(task) => {
            if let Some(goals) = root.pages().goals()
                && goals.landing(task)
            {
                return WorkState::Landing;
            }
            if let Some(line) = live_goal(root, task) {
                match goals::state(&line.chip, false, false, line.delegates_total) {
                    goals::State::Waits(_) | goals::State::WaitsForRoom => return WorkState::Waiting,
                    goals::State::Needs { .. }
                    | goals::State::Paused
                    | goals::State::Planning
                    | goals::State::Running
                    | goals::State::Landed
                    | goals::State::Closed
                    | goals::State::Failed => {}
                }
                placed |= placed_hold(&line.chip);
            }
        }
        // Placement only gives chats a card while one of their changes is in a train.
        work::Item::Chat(_) => return WorkState::Landing,
        work::Item::Change(task) => {
            for change in &facts.changes {
                if change.task == task {
                    if let work::Where::Queued { .. } = change.at {
                        return WorkState::Landing;
                    }
                    break;
                }
            }
        }
    }
    if placed { WorkState::Paused } else { WorkState::Moving }
}

fn placed_hold(chip: &c::Chip) -> bool {
    if let c::ChipPhase::Held { reason: c::HoldCategory::Placed { .. }, .. } = chip.details.phase {
        return true;
    }
    false
}

fn live_goal(root: &dyn Root, task: u64) -> Option<&c::TaskLine> {
    if let Some(goals) = root.pages().goals()
        && let Some(live) = goals.live(root.client())
        && let Some(line) = goals::goal(live.as_slice(), &[], task)
        && !chats::ended(&line.chip)
    {
        return Some(line);
    }
    for milestone in root.pages().milestones()?.drawn() {
        if let Some(line) = goals::goal(milestone.goals.as_slice(), &[], task)
            && !chats::ended(&line.chip)
        {
            return Some(line);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::{Counts, Kept, STATES, Time, WorkRow, WorkState};

    #[test]
    fn work_tile_accents_only_a_positive_stuck_count() {
        const ONE_CARD: u32 = 1;
        let empty = Counts { total: 0, by_state: [0; STATES.len()] };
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
    fn work_tile_ranks_red_by_count_in_both_cuts() {
        use WorkState::{Failed, Landing, Moving, NeedsYou, RedOnMain, Repairing, Stuck};
        // Each total is the sum of its fixture's individual state counts.
        for (by_state, total, expected, other) in [
            // Low red loses to repairing and moving even in the wide cut.
            ([1, 1, 1, 1, 3, 2, 4, 0, 0], 13, [NeedsYou, Stuck, Failed, Repairing, Moving], (3, 11)),
            // High red wins a tie with moving for the narrow cut's second name.
            ([1, 0, 0, 4, 3, 2, 4, 1, 1], 16, [NeedsYou, RedOnMain, Repairing, Landing, Moving], (2, 11)),
        ] {
            let mut kept = Kept::new();
            kept.accept(Ok(Some(Counts { total, by_state })), Time::ZERO);
            let tile = kept.tile().unwrap().unwrap();
            // An overflowing five-name wide cut has two named rows in the narrow cut.
            assert_eq!(tile.rows.as_slice().len(), expected.len());
            for ((row, state), wide_only) in tile.rows.iter().zip(expected).zip([false, false, true, true, true]) {
                assert_eq!((row.state, row.wide_only), (state, wide_only), "counts {by_state:?}");
            }
            assert_eq!((tile.wide_other, tile.narrow_other), other);
        }
    }
}
