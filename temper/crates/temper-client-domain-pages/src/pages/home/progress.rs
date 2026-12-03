//! The latest brief's groups, counted from Work's places (temper/docs/design/client/pages/home.md, 1.1, Progress).
use crate::pages::{Root, changes, goals, milestones, work};
use alloc::boxed::Box;
use jig_client::contract as c;
use skein_lib::{List, Wall};
use temper_client_protocol_wire::v1 as w;
use work::{Item, Work};

#[derive(Debug, PartialEq, Eq)]
pub struct Progress {
    pub name: Box<[u8]>,
    pub pieces: List<Box<[u8]>>,
    pub done: u64,
    pub underway: u64,
    pub total: u64,
    pub goals_only: bool,
}

/// Refusals on the lists from which Progress resolves the brief's pieces.
#[must_use]
pub fn progress_too_large(root: &dyn Root, project: u32) -> Option<jig_client::TooLarge> {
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

/// Count the latest brief's purposes independently of when the current sitting began.
#[must_use]
pub fn progress(root: &dyn Root, project: u32, wall: Wall, brief: &w::StatusBrief) -> List<Progress> {
    let mut rows = List::with_capacity(brief.purposes.len());
    if brief.purposes.is_empty() {
        return rows;
    }
    let facts = work::facts(root, project);
    let work = match &facts {
        Some(facts) => work::placements(facts, wall),
        None => Work::default(),
    };
    let sources = Sources { root, work: &work };
    for purpose in &brief.purposes {
        let mut row = Progress {
            name: purpose.name.clone(),
            pieces: List::with_capacity(purpose.pieces.len()),
            done: 0,
            underway: 0,
            total: 0,
            goals_only: true,
        };
        let mut seen = List::with_capacity(purpose.pieces.len());
        for task in &purpose.pieces {
            if seen.as_slice().contains(task) {
                continue;
            }
            seen.push(*task).expect("one key per piece");
            if facts.is_some()
                && let Some((name, units)) = sources.piece(*task)
            {
                row.pieces.push(name.into()).expect("one name per piece");
                row.done = row.done.checked_add(units.done).expect("bounded purposes and milestone totals");
                row.underway = row.underway.checked_add(units.underway).expect("bounded purposes and milestone totals");
                row.total = row.total.checked_add(units.total).expect("bounded purposes and milestone totals");
                row.goals_only &= units.goals_only;
            }
        }
        rows.push(row).expect("one row per purpose");
    }
    rows
}

#[derive(Clone, Copy)]
struct Units {
    done: u64,
    underway: u64,
    total: u64,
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
            done: u64::from(done),
            underway: u64::from(!ended && milestones::started(chip)),
            total: 1,
            goals_only: true,
        }
    }
    const fn change(done: bool, of_goal: bool) -> Self {
        if of_goal {
            // Its row supplies a name, but its goal is the unit of work.
            Self { done: 0, underway: 0, total: 0, goals_only: true }
        } else if done {
            Self { done: 1, underway: 0, total: 1, goals_only: false }
        } else {
            Self { done: 0, underway: 1, total: 1, goals_only: false }
        }
    }
}

struct Sources<'a> {
    root: &'a dyn Root,
    work: &'a Work,
}
impl Sources<'_> {
    fn piece(&self, task: u64) -> Option<(&[u8], Units)> {
        if let Some(piece) = self.milestone(task) {
            return Some(piece);
        }
        if let Some(goal) = self.goal(task) {
            return Some((goal.chip.title.bytes(), Units::goal(&goal.chip)));
        }
        if let Some(piece) = self.landed(task) {
            return Some(piece);
        }
        self.in_flight(task)
    }

    fn milestone(&self, task: u64) -> Option<(&[u8], Units)> {
        let milestones = self.root.pages().milestones()?;
        let milestone = milestones.milestone(task)?;
        let line = goals::goal(milestones.lines(), &[], task)?;
        let count = milestones::count(milestone.goals.as_slice(), milestone.totals.as_ref());
        let mut underway = 0_u64;
        // Work's milestone card joins live goals from both lists, once per number.
        for card in &self.work.in_flight {
            if card.item == Item::Milestone(task) {
                for placed in &card.goals {
                    if let Some(goal) = self.goal(placed.task) {
                        underway = underway.checked_add(Units::goal(&goal.chip).underway).expect("milestone rows fit");
                    }
                }
                break;
            }
        }
        // A cut milestone row can understate how many of the live goals are started.
        // Its totals still describe all its units and cap what can be under way.
        let room = match &milestone.totals {
            Some(totals) => u64::from(totals.live),
            None => count.total.saturating_sub(count.done),
        };
        Some((
            line.chip.title.bytes(),
            Units { done: count.done, underway: underway.min(room), total: count.total, goals_only: true },
        ))
    }

    fn goal(&self, task: u64) -> Option<&c::TaskLine> {
        let goals = self.root.pages().goals()?;
        let live = match goals.live(self.root.client()) {
            Some(live) => live.rows.as_slice(),
            None => &[],
        };
        if let Some(line) = goals::goal(live, goals.ended(), task) {
            return Some(line);
        }
        for milestone in self.root.pages().milestones()?.drawn() {
            if let Some(line) = goals::goal(milestone.goals.as_slice(), &[], task)
                && !crate::pages::chats::ended(&line.chip)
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
                (Item::Goal(task), &goal.title, Units { done: 0, underway: 0, total: 1, goals_only: true })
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
        let panel = self.panel()?;
        for queue in &panel.queues {
            if let Some(flight) = &queue.in_flight
                && flight.member == task
            {
                return Some((&flight.title, Units::change(false, flight.goal.is_some())));
            }
            for change in &queue.changes {
                if change.task == task {
                    return Some((&change.title, Units::change(false, change.goal.is_some())));
                }
            }
        }
        for card in &self.work.in_flight {
            match card.item {
                Item::Change(change) if change == task => {
                    for row in &panel.attending {
                        if row.task == task {
                            let of_goal = self.root.pages().changes()?.goal(task).is_some();
                            return Some((&row.title, Units::change(false, of_goal)));
                        }
                    }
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
