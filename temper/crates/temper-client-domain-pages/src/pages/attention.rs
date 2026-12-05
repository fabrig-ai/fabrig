//! What needs attention, joined (temper/docs/design/client/forge/parts.md, 5).

use super::{
    Root,
    work::{Card, Facts, Item},
};
use jig_client::contract as c;
use skein_lib::{List, Map, Wall};
use temper_client_protocol_wire::v1 as w;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Attention {
    /// The row part's fact.
    Part(w::Attention),
    /// The reader's own waits.
    Waits(Waits),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Waits {
    /// The open needs naming the piece of work, each once.
    pub needs: u32,
    pub questions: bool,
    pub since: Wall,
}

/// One open need and the work it names from its row and any held card.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Need {
    pub tasks: List<u64>,
    pub question: bool,
    pub at: Wall,
}

/// Reader waits sort first, then row facts, then ordinary activity. Within a kind, the oldest known time sorts first.
#[must_use]
pub fn order(attention: Option<&Attention>) -> (u8, bool, Wall) {
    order_with_reds(attention, 0)
}

const REDS_RANK: u8 = 4;

pub(super) fn order_with_reds(attention: Option<&Attention>, reds_owed: u32) -> (u8, bool, Wall) {
    let (rank, at) = match attention {
        Some(Attention::Part(part)) => part_order(part),
        Some(Attention::Waits(waits)) => (0, Some(waits.since)),
        None if reds_owed > 0 => (REDS_RANK, None),
        None => (5, None),
    };
    (rank, at.is_none(), at.unwrap_or(Wall::EPOCH))
}

pub(super) fn part_order(part: &w::Attention) -> (u8, Option<Wall>) {
    match part {
        w::Attention::Held(value) => (1, Some(Wall::from_nanos(value.since))),
        w::Attention::ForgeHeld(value) => (1, Some(Wall::from_nanos(value.since))),
        w::Attention::Failed(value) => {
            let at = match value.at {
                Some(at) => Some(Wall::from_nanos(at)),
                None => None,
            };
            (2, at)
        }
        w::Attention::Repairing(_)
        | w::Attention::CloseRepairing(_)
        | w::Attention::HeldRepairing(_)
        | w::Attention::ForgeHeldRepairing(_) => (3, None),
        w::Attention::Reds(_) => (REDS_RANK, None),
    }
}

pub(super) fn join(card: &Card, facts: &Facts) -> Option<Attention> {
    let (task, part) = match card.item {
        Item::Milestone(task) | Item::Goal(task) | Item::Chat(task) => (task, part(&facts.part_attention, task)),
        // A lone change's fact comes from the changes watch rather than a task part.
        Item::Change(task) => (task, change_part(facts, task)),
    };
    let mut waits: Option<Waits> = None;
    for need in &facts.needs {
        if names(need, task, card) {
            let count = waits.get_or_insert(Waits { needs: 0, questions: true, since: need.at });
            count.needs = count.needs.checked_add(1).expect("held needs fit");
            count.questions &= need.question;
            count.since = count.since.min(need.at);
        }
    }
    if let Some(waits) = waits {
        return Some(Attention::Waits(waits));
    }
    match part {
        Some(part) => Some(Attention::Part(part.clone())),
        None => None,
    }
}

/// Oldest open need naming this root, without a read of its members.
pub(super) fn waits(needs: &List<Need>, task: u64) -> Option<Wall> {
    let mut oldest = None;
    for need in needs {
        if need.tasks.as_slice().contains(&task) {
            oldest = Some(need.at.min(oldest.unwrap_or(need.at)));
        }
    }
    oldest
}

fn part(parts: &List<(u64, w::Attention)>, task: u64) -> Option<&w::Attention> {
    for (number, part) in parts {
        if *number == task {
            return Some(part);
        }
    }
    None
}

fn change_part(facts: &Facts, task: u64) -> Option<&w::Attention> {
    for row in &facts.attending {
        if row.task == task {
            return Some(&row.attention);
        }
    }
    None
}

fn names(need: &Need, task: u64, card: &Card) -> bool {
    if need.tasks.as_slice().contains(&task) {
        return true;
    }
    for goal in &card.goals {
        if need.tasks.as_slice().contains(&goal.task) || names_change(need, &goal.changes) {
            return true;
        }
    }
    names_change(need, &card.changes)
}

fn names_change(need: &Need, changes: &List<super::work::Row>) -> bool {
    for change in changes {
        if need.tasks.as_slice().contains(&change.task) {
            return true;
        }
    }
    false
}

/// Gather the same inputs as Needs you, without reading any missing cards.
pub(super) fn needs(root: &dyn Root, project: u32) -> List<Need> {
    let session = root.pages().needs();
    let mut cards: Map<c::ObjectKey, Need> = Map::uncapped();
    if let Some(watch) = &session.project
        && watch.number == project
        && !watch.ended
        && let Some(inbox) = watch.latest(root.client())
    {
        // Selection is keyed by row cursor, not by the coarser card address.
        let mut selections = Map::uncapped();
        if let Some(selection) = &inbox.selection {
            for row in selection {
                selections.insert(row.cursor, &row.goals).expect("selection fits");
            }
        }
        for row in &inbox.needs {
            let key = row.card_key();
            if session.answered_here(key) {
                continue;
            }
            let question = is_question(root, row);
            let need = note(&mut cards, key, question, row.at.unwrap_or(Wall::EPOCH));
            add_task(need, row.task_number());
            if let Some(goals) = selections.get(&row.cursor) {
                for task in goals.as_slice() {
                    add_task(need, *task);
                }
            }
            if let c::ObjectKey::Question { .. } = key
                && let Some(task) = question_asker(root, row)
            {
                add_task(need, task);
            }
        }
    }
    for row in root.forge().approvals().rows() {
        if row.project == project {
            let need = note(&mut cards, c::ObjectKey::Task(row.task), false, row.since);
            add_task(need, row.task);
            if let Some(goal) = row.goal {
                add_task(need, goal);
            }
        }
    }
    let mut needs = List::with_capacity(cards.len());
    for (_, need) in &cards {
        needs.push(need.clone()).expect("one need per card");
    }
    needs
}

fn note(cards: &mut Map<c::ObjectKey, Need>, key: c::ObjectKey, question: bool, at: Wall) -> &mut Need {
    if !cards.contains_key(&key) {
        cards.insert(key, Need { tasks: List::uncapped(), question, at }).expect("cards fit");
    }
    let need = cards.get_mut(&key).expect("need was noted");
    // Duplicate rows name the same card; one supplied question card is enough to identify it.
    need.question |= question;
    need.at = need.at.min(at);
    need
}

fn add_task(need: &mut Need, task: u64) {
    if !need.tasks.as_slice().contains(&task) {
        need.tasks.push(task).expect("routed tasks fit");
    }
}

fn question_asker(root: &dyn Root, row: &c::InboxEntry) -> Option<u64> {
    // The asked task keeps the question, but its asker is the work waiting on the answer.
    let from = if let Some(c::Card::Question(question)) = &row.card {
        question.from
    } else if row.card == Some(c::Card::LeftOff) {
        held_question(root, row.card_key())?.from
    } else {
        None
    };
    match from {
        Some(c::Requester::Task(task)) => Some(task),
        Some(c::Requester::Person(_) | c::Requester::Deployment { .. }) | None => None,
    }
}

fn held_question(root: &dyn Root, key: c::ObjectKey) -> Option<&c::Question> {
    for card in root.pages().inbox()?.needs() {
        if card.object == key
            && let Some(c::ReadValue::Question(question)) = &card.page
        {
            return Some(question);
        }
    }
    None
}

fn is_question(root: &dyn Root, row: &c::InboxEntry) -> bool {
    match row.object {
        c::InboxObject::Question { .. } => true,
        c::InboxObject::PersonTask => {
            if let Some(c::Card::PersonTask(task)) = &row.card {
                return crate::question::in_words(task);
            }
            if let Some(inbox) = root.pages().inbox() {
                for card in inbox.needs() {
                    if card.object == row.card_key()
                        && let Some(c::ReadValue::PersonTask(task)) = &card.page
                    {
                        return crate::question::in_words(task);
                    }
                }
            }
            false
        }
        c::InboxObject::Words { .. }
        | c::InboxObject::Proposal { .. }
        | c::InboxObject::Escalation { .. }
        | c::InboxObject::Reply { .. }
        | c::InboxObject::Result { .. } => false,
    }
}
