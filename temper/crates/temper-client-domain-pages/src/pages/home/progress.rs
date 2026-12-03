//! Progress by the work in flight (temper/docs/design/client/pages/home.md, 1.1, Progress).
use super::{Facts, Status};
use crate::pages::{Root, attention::Attention, changes, chats, goals, milestones, work};
use alloc::boxed::Box;
use jig_client::contract as c;
use skein_lib::{List, Wall};
use temper_client_domain_forge::parts;
use temper_client_protocol_wire::v1 as w;
use work::{Card, Item, Work};

pub const PROGRESS_ROWS: u32 = 4;
const PIECE_ROWS: u32 = PROGRESS_ROWS - 1;

#[derive(Debug, PartialEq, Eq)]
pub enum Progress {
    Unknown,
    TooLarge(jig_client::TooLarge),
    Nothing,
    BeingGrouped,
    Pieces { rows: List<ProgressPiece>, more: u32 },
    Purposes { at: Wall, rows: List<ProgressPurpose> },
}

#[derive(Debug, PartialEq, Eq)]
pub struct ProgressPiece {
    pub item: Item,
    pub name: Box<[u8]>,
    pub shares: ProgressShares,
    pub attention: Option<Attention>,
    pub closing: w::GoalClosing,
}

#[derive(Debug, PartialEq, Eq)]
pub struct ProgressPurpose {
    pub name: Box<[u8]>,
    pub pieces: List<Box<[u8]>>,
    pub shares: ProgressShares,
    pub goals_only: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProgressShares {
    pub done: u64,
    pub underway: u64,
    pub total: u64,
}

/// Refusals on the lists from which Progress resolves the pieces.
fn progress_too_large(root: &dyn Root, project: u32) -> Option<jig_client::TooLarge> {
    if root.pages().project() != Some(project) {
        return None;
    }
    if let Some(changes) = root.pages().changes()
        && let Some(refused) = changes.too_large(root.client())
    {
        return Some(refused);
    }
    let goals = match root.pages().goals() {
        Some(goals) => Some(goals.live),
        None => None,
    };
    let milestones = match root.pages().milestones() {
        Some(milestones) => Some(milestones.live),
        None => None,
    };
    let chats = match root.pages().chats() {
        Some(chats) => Some(chats.live),
        None => None,
    };
    for handle in [goals, milestones, chats].into_iter().flatten() {
        if let Some(document) = root.client().document(handle)
            && let Some(refused) = document.too_large
        {
            return Some(refused);
        }
    }
    None
}

/// Use Work's In flight count and order, without its Drafts or waiting for status at four or fewer.
#[must_use]
pub fn progress(root: &dyn Root, project: u32, wall: Wall, home: &Facts) -> Progress {
    if let Some(refused) = progress_too_large(root, project) {
        return Progress::TooLarge(refused);
    }
    let Some(facts) = work::facts(root, project) else { return Progress::Unknown };
    if !facts.known.in_flight() {
        return Progress::Unknown;
    }
    let work = work::placements(&facts, wall);
    let count = work.in_flight.len();
    let sources = Sources { root, work: &work };
    if count == 0 {
        Progress::Nothing
    } else if count <= PROGRESS_ROWS {
        Progress::Pieces { rows: sources.cards(count), more: 0 }
    } else {
        match &home.status {
            Status::Unknown => Progress::Unknown,
            Status::TooLarge(refused) => Progress::TooLarge(*refused),
            Status::Shown(status) => {
                if let Some(brief) = &status.brief
                    && !brief.purposes.is_empty()
                {
                    return Progress::Purposes { at: Wall::from_nanos(brief.at), rows: purposes(&sources, brief) };
                }
                if home.writing() {
                    return Progress::BeingGrouped;
                }
                Progress::Pieces {
                    rows: sources.cards(PIECE_ROWS),
                    more: count.checked_sub(PIECE_ROWS).expect("overflow keeps a row for the note"),
                }
            }
        }
    }
}

/// Group the latest brief independently of when the current sitting began.
fn purposes(sources: &Sources<'_>, brief: &w::StatusBrief) -> List<ProgressPurpose> {
    let mut rows = List::with_capacity(brief.purposes.len());
    for purpose in &brief.purposes {
        let mut row = ProgressPurpose {
            name: purpose.name.clone(),
            pieces: List::with_capacity(purpose.pieces.len()),
            shares: ProgressShares { done: 0, underway: 0, total: 0 },
            goals_only: true,
        };
        let mut seen = List::with_capacity(purpose.pieces.len());
        for task in &purpose.pieces {
            if seen.as_slice().contains(task) {
                continue;
            }
            seen.push(*task).expect("one key per piece");
            if let Some((name, units)) = sources.piece(*task) {
                row.pieces.push(name.into()).expect("one name per piece");
                row.shares.done =
                    row.shares.done.checked_add(units.shares.done).expect("bounded purposes and milestone totals");
                row.shares.underway = row
                    .shares
                    .underway
                    .checked_add(units.shares.underway)
                    .expect("bounded purposes and milestone totals");
                row.shares.total =
                    row.shares.total.checked_add(units.shares.total).expect("bounded purposes and milestone totals");
                row.goals_only &= units.goals_only;
            }
        }
        rows.push(row).expect("one row per purpose");
    }
    rows
}

#[derive(Clone, Copy)]
struct Units {
    shares: ProgressShares,
    goals_only: bool,
}
impl Units {
    fn goal(chip: &c::Chip) -> Self {
        let ended = chip.phase == c::Phase::Ended;
        let done = ended
            && match &chip.details.details.ending {
                Some(c::ChipEnding::Done(_)) => true,
                Some(c::ChipEnding::Cancelled { .. } | c::ChipEnding::Failed(_)) | None => false,
            };
        Self {
            shares: ProgressShares {
                done: u64::from(done),
                underway: u64::from(!ended && milestones::started(chip)),
                total: 1,
            },
            goals_only: true,
        }
    }
    const fn change(done: bool, of_goal: bool) -> Self {
        if of_goal {
            // Its row supplies a name, but its goal is the unit of work.
            Self { shares: ProgressShares { done: 0, underway: 0, total: 0 }, goals_only: true }
        } else if done {
            Self { shares: ProgressShares { done: 1, underway: 0, total: 1 }, goals_only: false }
        } else {
            Self { shares: ProgressShares { done: 0, underway: 1, total: 1 }, goals_only: false }
        }
    }
}

struct Sources<'a> {
    root: &'a dyn Root,
    work: &'a Work,
}
impl Sources<'_> {
    fn cards(&self, count: u32) -> List<ProgressPiece> {
        let mut rows = List::with_capacity(count);
        for card in &self.work.in_flight {
            if rows.len() == count {
                break;
            }
            let (name, shares, closing) = self.card(card).expect("Work places cards from the lists Progress reads");
            rows.push(ProgressPiece {
                item: card.item,
                name: name.into(),
                shares,
                attention: card.attention.clone(),
                closing,
            })
            .expect("one row per card up to the kept room");
        }
        rows
    }

    fn card(&self, card: &Card) -> Option<(&[u8], ProgressShares, w::GoalClosing)> {
        let (name, shares) = match card.item {
            Item::Goal(task) => {
                let line = self.live_goal(task)?;
                let total = u64::from(line.delegates_total);
                let done = u64::from(line.delegates_done.min(line.delegates_total));
                let underway = u64::from(!chats::ended(&line.chip) && done < total);
                let closing = match parts::goal(line) {
                    Some(part) => part.closing,
                    None => w::GoalClosing::None,
                };
                return Some((line.chip.title.bytes(), ProgressShares { done, underway, total }, closing));
            }
            Item::Milestone(task) => self.milestone(task)?,
            Item::Change(task) => (self.change(task)?, Units::change(false, false).shares),
            Item::Chat(task) => (self.chat(task)?.chip.title.bytes(), Units::change(false, false).shares),
            Item::Draft(_) | Item::Landed(_) => unreachable!("only In flight cards have Progress rows"),
        };
        Some((name, shares, w::GoalClosing::None))
    }

    fn piece(&self, task: u64) -> Option<(&[u8], Units)> {
        if let Some((name, shares)) = self.milestone(task) {
            return Some((name, Units { shares, goals_only: true }));
        }
        if let Some(goal) = self.goal(task) {
            return Some((goal.chip.title.bytes(), Units::goal(&goal.chip)));
        }
        if let Some(piece) = self.landed(task) {
            return Some(piece);
        }
        self.in_flight(task)
    }

    fn milestone(&self, task: u64) -> Option<(&[u8], ProgressShares)> {
        let milestones = self.root.pages().milestones()?;
        let milestone = milestones.milestone(task)?;
        let line = goals::goal(milestones.lines(), &[], task)?;
        let count = milestones::count(milestone.goals.as_slice(), milestone.totals.as_ref());
        let mut underway = 0_u64;
        // Work's milestone card joins live goals from both lists, once per number.
        for card in &self.work.in_flight {
            if card.item != Item::Milestone(task) {
                continue;
            }
            for placed in &card.goals {
                if let Some(goal) = self.live_goal(placed.task)
                    && milestones::started(&goal.chip)
                {
                    underway = underway.checked_add(1).expect("milestone rows fit");
                }
            }
            break;
        }
        // A cut milestone row can understate how many of the live goals are started.
        // Its totals still describe all its units and cap what can be under way.
        let room = match &milestone.totals {
            Some(totals) => u64::from(totals.live),
            None => count.total.saturating_sub(count.done),
        };
        Some((
            line.chip.title.bytes(),
            ProgressShares { done: count.done, underway: underway.min(room), total: count.total },
        ))
    }

    fn goal(&self, task: u64) -> Option<&c::TaskLine> {
        let page = self.root.pages().goals()?;
        let live = match page.live(self.root.client()) {
            Some(live) => live.rows.as_slice(),
            None => &[],
        };
        if let Some(line) = goals::goal(live, page.ended(), task) {
            return Some(line);
        }
        self.milestone_goal(task)
    }

    fn live_goal(&self, task: u64) -> Option<&c::TaskLine> {
        if let Some(page) = self.root.pages().goals()
            && let Some(live) = page.live(self.root.client())
            && let Some(line) = goals::goal(live.rows.as_slice(), &[], task)
            && !chats::ended(&line.chip)
        {
            return Some(line);
        }
        self.milestone_goal(task)
    }

    fn milestone_goal(&self, task: u64) -> Option<&c::TaskLine> {
        for milestone in self.root.pages().milestones()?.drawn() {
            if let Some(line) = goals::goal(milestone.goals.as_slice(), &[], task)
                && !chats::ended(&line.chip)
            {
                return Some(line);
            }
        }
        None
    }

    fn panel(&self) -> Option<&w::ChangesPanel> {
        match self.root.pages().changes()?.state() {
            changes::State::Shown(panel) => Some(panel),
            changes::State::Loading | changes::State::Ended => None,
        }
    }

    fn landed(&self, task: u64) -> Option<(&[u8], Units)> {
        for row in &self.panel()?.landed_default {
            let (item, title, units): (Item, &[u8], Units) = if let Some(goal) = &row.goal {
                if goal.task != task {
                    continue;
                }
                // Lineage gives the name, not whether the goal itself ended done.
                (
                    Item::Goal(task),
                    &goal.title,
                    Units { shares: ProgressShares { done: 0, underway: 0, total: 1 }, goals_only: true },
                )
            } else if row.task == task {
                (Item::Change(task), &row.title, Units::change(true, false))
            } else if let Some(chat) = &row.chat
                && chat.task == task
            {
                let title = match self.chat(task) {
                    Some(line) => line.chip.title.bytes(),
                    None => &chat.title,
                };
                (Item::Change(row.task), title, Units::change(true, false))
            } else {
                continue;
            };
            if self.has_landing(item, row) {
                return Some((title, units));
            }
        }
        None
    }

    fn has_landing(&self, item: Item, row: &w::ChangesLanded) -> bool {
        for placed in &self.work.landed {
            if placed.item == item && placed.change == row.task && placed.at.as_nanos() == row.at {
                return true;
            }
        }
        false
    }

    fn in_flight(&self, task: u64) -> Option<(&[u8], Units)> {
        if let Some((title, of_goal)) = self.queued(task) {
            return Some((title, Units::change(false, of_goal)));
        }
        for card in &self.work.in_flight {
            match card.item {
                Item::Change(change) if change == task => {
                    let title = self.attending(task)?;
                    let of_goal = self.root.pages().changes()?.goal(task).is_some();
                    return Some((title, Units::change(false, of_goal)));
                }
                Item::Chat(chat) if chat == task => {
                    let chat = self.chat(task)?;
                    return Some((chat.chip.title.bytes(), Units::change(false, false)));
                }
                Item::Milestone(_)
                | Item::Goal(_)
                | Item::Change(_)
                | Item::Chat(_)
                | Item::Draft(_)
                | Item::Landed(_) => {}
            }
        }
        None
    }

    fn queued(&self, task: u64) -> Option<(&[u8], bool)> {
        for queue in &self.panel()?.queues {
            if let Some(flight) = &queue.in_flight
                && flight.member == task
            {
                return Some((&flight.title, flight.goal.is_some()));
            }
            for change in &queue.changes {
                if change.task == task {
                    return Some((&change.title, change.goal.is_some()));
                }
            }
        }
        None
    }

    fn change(&self, task: u64) -> Option<&[u8]> {
        if let Some((title, _)) = self.queued(task) {
            return Some(title);
        }
        self.attending(task)
    }

    fn attending(&self, task: u64) -> Option<&[u8]> {
        for row in &self.panel()?.attending {
            if row.task == task {
                return Some(&row.title);
            }
        }
        None
    }

    fn chat(&self, task: u64) -> Option<&c::TaskLine> {
        let chats = self.root.pages().chats()?;
        if let Some(live) = chats.live(self.root.client())
            && let Some(chat) = goals::goal(live.rows.as_slice(), &[], task)
        {
            return Some(chat);
        }
        let page = chats.page.as_ref()?;
        let ended = match &page.ended {
            c::EndedGroup::Rows { rows, .. } => rows.as_slice(),
            c::EndedGroup::None => &[],
        };
        goals::goal(page.live.as_slice(), ended, task)
    }
}
