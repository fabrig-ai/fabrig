//! Progress by the work in flight (temper/docs/design/client/pages/home.md, 1.1, Progress).
use super::{Facts, Status};
use crate::pages::{Root, chats, goals, milestones, project_ways, work};
use alloc::boxed::Box;
use jig_client::{TooLarge, contract as c, shapes};
use skein_lib::{List, Set, Wall};
use temper_client_protocol_wire::v1 as w;
use work::{EndedPiece, Outcome, Piece, WorkState, recent};

pub const PROGRESS_ROWS: u32 = 4;
const PIECE_ROWS: u32 = PROGRESS_ROWS - 1;
/// A purpose shows waiting and paused ahead of moving, unlike its hover tally.
const PURPOSE_ORDER: [WorkState; 8] = [
    WorkState::NeedsYou,
    WorkState::Stuck,
    WorkState::Failed,
    WorkState::Repairing,
    WorkState::Landing,
    WorkState::Waiting,
    WorkState::Paused,
    WorkState::Moving,
];
const ENDED_ORDER: [Outcome; 4] = [Outcome::Landed, Outcome::Done, Outcome::Failed, Outcome::Closed];

#[derive(Debug, PartialEq, Eq)]
pub enum Progress {
    Unknown,
    TooLarge(TooLarge),
    Nothing,
    BeingGrouped,
    Pieces { rows: List<Piece>, more: u32 },
    Purposes { at: Wall, rows: List<ProgressPurpose> },
}

#[derive(Debug, PartialEq, Eq)]
pub enum ProgressPiece {
    InFlight(Piece),
    Ended(EndedPiece),
}
impl ProgressPiece {
    #[must_use]
    pub fn title(&self) -> &[u8] {
        match self {
            Self::InFlight(piece) => &piece.title,
            Self::Ended(piece) => &piece.title,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct ProgressPurpose {
    pub name: Box<[u8]>,
    pub pieces: List<ProgressPiece>,
    pub shares: ProgressShares,
    pub state: Option<PurposeState>,
    pub tally: List<PurposeTally>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PurposeState {
    InFlight(WorkState),
    Landed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PurposeTally {
    InFlight(WorkState, u32),
    Ended(Outcome, u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProgressShares {
    pub done: u64,
    pub underway: u64,
    pub total: u64,
}
impl ProgressShares {
    const ZERO: Self = Self { done: 0, underway: 0, total: 0 };
}

/// Use Work's In flight count and order, without waiting for status at four or fewer.
#[must_use]
pub fn progress(root: &dyn Root, project: u32, wall: Wall, home: &Facts) -> Progress {
    if root.pages().project() != Some(project) {
        return Progress::Unknown;
    }
    if let Some(refused) = work::flight_refusals(root, project).into_iter().flatten().next() {
        return Progress::TooLarge(refused);
    }
    if let Some(changes) = root.pages().changes()
        && let Some(refused) = changes.too_large(root.client())
    {
        return Progress::TooLarge(refused);
    }
    let Some(flight) = work::flight(root, project) else { return Progress::Unknown };
    if !flight.usable {
        return Progress::Unknown;
    }
    let count = flight.pieces.len();
    if count == 0 {
        return Progress::Nothing;
    }
    if count <= PROGRESS_ROWS {
        return Progress::Pieces { rows: flight.pieces, more: 0 };
    }
    match &home.status {
        Status::Unknown => Progress::Unknown,
        Status::TooLarge(refused) => Progress::TooLarge(*refused),
        Status::Shown(status) => {
            if let Some(brief) = &status.brief
                && !brief.purposes.is_empty()
            {
                let clock = recent::Clock::new(wall, root.zone_minutes());
                let landed = recent::dashboard_window(root, project, &clock);
                let sources = Sources { root, project, flight: flight.pieces.as_slice(), landed: landed.as_ref() };
                return Progress::Purposes { at: Wall::from_nanos(brief.at), rows: purposes(&sources, brief) };
            }
            if home.writing() {
                return Progress::BeingGrouped;
            }
            let mut rows = List::with_capacity(PIECE_ROWS);
            for piece in flight.pieces.into_boxed().into_iter().take(usize::try_from(PIECE_ROWS).expect("three rows")) {
                rows.push(piece).expect("only the first three pieces");
            }
            Progress::Pieces { rows, more: count.checked_sub(PIECE_ROWS).expect("overflow keeps a row for the note") }
        }
    }
}

/// Group the latest brief independently of when the current sitting began.
fn purposes(sources: &Sources<'_>, brief: &w::StatusBrief) -> List<ProgressPurpose> {
    let mut rows = List::with_capacity(brief.purposes.len());
    for purpose in &brief.purposes {
        let mut pieces = List::with_capacity(purpose.pieces.len());
        let mut shares = ProgressShares::ZERO;
        let mut seen = Set::with_capacity(purpose.pieces.len());
        for task in &purpose.pieces {
            if seen.insert(*task).expect("one key per piece")
                && let Some((piece, units)) = sources.piece(*task)
            {
                pieces.push(piece).expect("one row per piece");
                shares.done = shares.done.checked_add(units.done).expect("bounded purpose and milestone totals");
                shares.underway =
                    shares.underway.checked_add(units.underway).expect("bounded purpose and milestone totals");
                shares.total = shares.total.checked_add(units.total).expect("bounded purpose and milestone totals");
            }
        }
        let (state, tally) = summarize(pieces.as_slice(), shares);
        rows.push(ProgressPurpose { name: purpose.name.clone(), pieces, shares, state, tally })
            .expect("one row per purpose");
    }
    rows
}

fn summarize(pieces: &[ProgressPiece], shares: ProgressShares) -> (Option<PurposeState>, List<PurposeTally>) {
    let mut live = [0_u32; PURPOSE_ORDER.len()];
    let mut ended = [0_u32; ENDED_ORDER.len()];
    for piece in pieces {
        match piece {
            ProgressPiece::InFlight(piece) => {
                for (state, count) in work::TILE_STATE_ORDER.into_iter().zip(&mut live) {
                    if state == piece.state {
                        *count = count.checked_add(1).expect("bounded purpose");
                    }
                }
            }
            ProgressPiece::Ended(piece) => {
                for (outcome, count) in ENDED_ORDER.into_iter().zip(&mut ended) {
                    if outcome == piece.outcome {
                        *count = count.checked_add(1).expect("bounded purpose");
                    }
                }
            }
        }
    }
    let mut tally =
        List::with_capacity(u32::try_from(live.len().saturating_add(ended.len())).expect("fixed tally categories"));
    for (state, count) in work::TILE_STATE_ORDER.into_iter().zip(live) {
        if count != 0 {
            tally.push(PurposeTally::InFlight(state, count)).expect("one row per state");
        }
    }
    for (outcome, count) in ENDED_ORDER.into_iter().zip(ended) {
        if count != 0 {
            tally.push(PurposeTally::Ended(outcome, count)).expect("one row per outcome");
        }
    }
    let state = if shares.total == 0 { None } else { purpose_state(tally.as_slice(), shares) };
    (state, tally)
}

fn purpose_state(tally: &[PurposeTally], shares: ProgressShares) -> Option<PurposeState> {
    for state in PURPOSE_ORDER {
        for entry in tally {
            if let PurposeTally::InFlight(live, _) = entry
                && state == *live
            {
                return Some(PurposeState::InFlight(state));
            }
        }
    }
    if shares.done == shares.total { Some(PurposeState::Landed) } else { None }
}

struct Sources<'a> {
    root: &'a dyn Root,
    project: u32,
    flight: &'a [Piece],
    landed: Option<&'a recent::Landings<'a>>,
}
impl Sources<'_> {
    fn piece(&self, task: u64) -> Option<(ProgressPiece, ProgressShares)> {
        for piece in self.flight {
            if piece.task == task {
                return Some((ProgressPiece::InFlight(piece.clone()), self.live_units(piece)));
            }
        }
        if let Some(line) = self.ended_goal(task) {
            let outcome = work::outcome(&line.chip);
            let shares = unit(outcome == Outcome::Done || outcome == Outcome::Landed, false);
            let row = self.ended_piece(
                task,
                line.chip.title.bytes(),
                line.ended_at.unwrap_or(Wall::EPOCH),
                outcome,
                Some(line),
            );
            return Some((ProgressPiece::Ended(row), shares));
        }
        for landing in &self.landed?.rows {
            let (landed, title) = recent::subject(landing);
            if landed == task {
                let milestone = self.milestone_units(task);
                let units = if let Some(shares) = milestone {
                    shares
                } else if let Some(goal) = &landing.goal {
                    // A change under a goal does not finish it, nor count as another goal.
                    if goal.task == task { unit(false, false) } else { ProgressShares::ZERO }
                } else {
                    unit(true, false)
                };
                let row =
                    self.ended_piece(task, title, Wall::from_nanos(landing.at), Outcome::Landed, self.named_line(task));
                return Some((ProgressPiece::Ended(row), units));
            }
        }
        None
    }

    fn live_units(&self, piece: &Piece) -> ProgressShares {
        let task = piece.task;
        if piece.is_change {
            if let Some(changes) = self.root.pages().changes()
                && changes.goal(task).is_some()
            {
                return ProgressShares::ZERO;
            }
            return unit(false, true);
        }
        if let Some(shares) = self.milestone_units(task) {
            return shares;
        }
        if let Some(line) = self.root_line(task) {
            if self.has_template(line, temper_client_domain_forge::milestones::TEMPLATE) {
                return ProgressShares::ZERO;
            }
            if self.has_template(line, shapes::GOAL) {
                return unit(false, milestones::started(&line.chip));
            }
        }
        if let Some(line) = self.live_goal(task) {
            return unit(false, milestones::started(&line.chip));
        }
        unit(false, true)
    }

    fn has_template(&self, line: &c::TaskLine, template: u32) -> bool {
        if let Some(me) = self.root.pages().me(self.root.client())
            && let Some(template) = shapes::template(me, self.project, template)
        {
            return line.label == template.label;
        }
        false
    }

    fn milestone_units(&self, task: u64) -> Option<ProgressShares> {
        let milestones = self.root.pages().milestones()?;
        let milestone = milestones.milestone(task)?;
        let count = milestones::count(milestone.goals.as_slice(), milestone.totals.as_ref());
        let goals = self.root.pages().goals();
        let live = match goals {
            Some(goals) => goals.live(self.root.client()),
            None => None,
        };
        let listed = match live {
            Some(rows) => rows.len(),
            None => 0,
        };
        let room = milestone.goals.len().checked_add(listed).expect("the two goal windows fit");
        let mut started = Set::with_capacity(room);
        for goal in &milestone.goals {
            if !chats::ended(&goal.chip) && milestones::started(&goal.chip) {
                let _new = started.insert(goal.chip.task).expect("one key per started goal");
            }
        }
        if let (Some(goals), Some(live)) = (goals, live) {
            for goal in live {
                if !chats::ended(&goal.chip)
                    && milestones::started(&goal.chip)
                    && milestones.of(goal, goals) == Some(task)
                {
                    let _new = started.insert(goal.chip.task).expect("one key per started goal");
                }
            }
        }
        // A cut milestone row can understate how many of the live goals are started.
        let room = match &milestone.totals {
            Some(totals) => u64::from(totals.live),
            None => count.total.saturating_sub(count.done),
        };
        Some(ProgressShares { done: count.done, underway: u64::from(started.len()).min(room), total: count.total })
    }

    fn live_goal(&self, task: u64) -> Option<&c::TaskLine> {
        let page = self.root.pages().goals()?;
        if let Some(live) = page.live(self.root.client())
            && let Some(line) = goals::goal(live.as_slice(), &[], task)
            && !chats::ended(&line.chip)
        {
            return Some(line);
        }
        for milestone in self.root.pages().milestones()?.drawn() {
            if let Some(line) = goals::goal(milestone.goals.as_slice(), &[], task)
                && !chats::ended(&line.chip)
            {
                return Some(line);
            }
        }
        None
    }

    fn ended_goal(&self, task: u64) -> Option<&c::TaskLine> {
        let page = self.root.pages().goals()?;
        goals::goal(&[], page.ended(), task)
    }

    fn named_line(&self, task: u64) -> Option<&c::TaskLine> {
        if let Some(page) = self.root.pages().milestones()
            && let Some(line) = goals::goal(page.lines(), &[], task)
        {
            return Some(line);
        }
        let chats = self.root.pages().chats()?;
        let live = chats.live(self.root.client());
        let rows = match live {
            Some(rows) => rows.as_slice(),
            None => &[],
        };
        goals::goal(rows, chats.closed_rows(), task)
    }

    fn root_line(&self, task: u64) -> Option<&c::TaskLine> {
        goals::goal(self.root.pages().work_roots.as_ref()?.lines(self.root.client()), &[], task)
    }

    fn ended_piece(
        &self,
        task: u64,
        title: &[u8],
        at: Wall,
        outcome: Outcome,
        line: Option<&c::TaskLine>,
    ) -> EndedPiece {
        let mut row =
            EndedPiece { task, way: None, place: 0, title: title.into(), ended_at: at, outcome, linkable: true };
        if let Some(line) = line {
            row.linkable = !line.summary_only;
            if let Some(recipes) = &line.recipes {
                row.way = Some(recipes.name.clone());
                if let Some(ways) = self.root.pages().project_ways() {
                    row.place = project_ways::place(ways.offered(), &recipes.name);
                }
            }
        }
        row
    }
}

const fn unit(done: bool, underway: bool) -> ProgressShares {
    ProgressShares { done: if done { 1 } else { 0 }, underway: if underway { 1 } else { 0 }, total: 1 }
}
