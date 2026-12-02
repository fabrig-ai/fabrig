//! One reader's live copies and their work (temper/docs/design/domain/copies/following.md, 7).
use super::{documents, forge, tasks};
use alloc::boxed::Box;
use core::cmp::Reverse;
use skein_lib::{List, Map, Queue, Wall};

/// The bounded set of newest candidates, ordered by activity then chat number.
#[derive(Debug, Hash)]
pub struct Selection {
    rows: Map<(Reverse<Wall>, u64), Candidate>,
    cut: bool,
}

/// The visible facts kept from a chat before joining its copy view.
#[derive(Debug, Hash)]
pub struct Candidate {
    chat: u64,
    project: u32,
    title: Box<[u8]>,
    last_activity: Wall,
}

impl Selection {
    #[must_use]
    pub fn bounded() -> Self {
        Self { rows: Map::with_capacity(forge::CHAT_ROWS), cut: false }
    }

    /// Keep a visible candidate if it belongs in the newest rows.
    pub fn keep(&mut self, row: Candidate) {
        let key = (Reverse(row.last_activity), row.chat);
        if self.rows.len() == forge::CHAT_ROWS {
            self.cut = true;
            let (&oldest, _) = self.rows.last().expect("full chats selection");
            if key >= oldest {
                return;
            }
            self.rows.remove(&oldest).expect("replace the oldest chat");
        }
        assert!(self.rows.insert(key, row).expect("bounded chats selection").is_none(), "one row per chat");
    }

    /// Take the newest remaining candidate.
    pub fn next_candidate(&mut self) -> Option<Candidate> {
        let (&first, _) = self.rows.first()?;
        Some(self.rows.remove(&first).expect("next selected chat"))
    }

    #[must_use]
    pub fn selected(&self) -> u32 {
        self.rows.len()
    }

    /// Whether a visible candidate was cut when keeping the newest rows.
    #[must_use]
    pub const fn cut(&self) -> bool {
        self.cut
    }
}

impl Candidate {
    #[must_use]
    pub fn new(chat: u64, row: &documents::Task) -> Self {
        Self {
            chat,
            project: row.project,
            title: super::title(&row.chip.title.bytes),
            last_activity: row.last_activity,
        }
    }

    #[must_use]
    pub const fn chat(&self) -> u64 {
        self.chat
    }

    #[must_use]
    pub const fn project(&self) -> u32 {
        self.project
    }

    /// Join the visible candidate with the latest copy facts, unless it has closed.
    #[must_use]
    pub fn join(self, view: forge::CopyView) -> Option<forge::ChatRow> {
        if view.state == forge::CopyState::Closed {
            return None;
        }
        let (started, cut) = newest_work(view.started);
        Some(forge::ChatRow {
            chat: self.chat,
            project: self.project,
            title: self.title,
            last_activity: self.last_activity,
            state: view.state,
            change: view.change,
            started,
            cut,
        })
    }
}

/// Copy task numbers whose held context does not rule them out.
#[must_use]
pub fn candidates(forge: &forge::Domain, party: u64, project: Option<u32>) -> Queue<u64> {
    let mut wanted = Queue::uncapped();
    for task in forge.copy_tasks() {
        if let Some(context) = forge.holding_context(task)
            && (context_person(context) != Some(party)
                || if let Some(project) = project { project != context.project } else { false })
        {
            continue;
        }
        wanted.push(task);
    }
    wanted
}

/// Whether the party owns the live chat named by this task document.
#[must_use]
pub fn owned(forge: &forge::Domain, row: &documents::Task, party: u64) -> bool {
    let task = row.chip.number;
    forge.copy(task).is_some()
        && document_person(row) == Some(party)
        && if let Some(context) = forge.holding_context(task) {
            context_person(context) == Some(party)
        } else if let Some(hold) = &row.hold {
            !is_held_closing(&hold.before)
        } else {
            true
        }
}

#[expect(clippy::match_like_matches_macro, reason = "step code matches phases without the macro")]
fn is_held_closing(phase: &documents::PriorPhase) -> bool {
    if let documents::PriorPhase::Closing(_) = phase { true } else { false }
}

/// The person of a live conversation as seen by the reader.
#[must_use]
pub fn document_person(row: &documents::Task) -> Option<u64> {
    match row.chip.phase {
        documents::PhaseLine::Closing(_) | documents::PhaseLine::Ended => None,
        documents::PhaseLine::Waiting { .. }
        | documents::PhaseLine::Active(_)
        | documents::PhaseLine::Person { .. }
        | documents::PhaseLine::Held { .. } => conversation_person(row.flags, row.requester),
    }
}

/// The person of a live conversation from its held context.
#[must_use]
pub(super) fn context_person(row: &tasks::RunContext) -> Option<u64> {
    if forge::copy_closed(&row.phase, row.in_grace) { None } else { conversation_person(row.flags, row.requester) }
}

const fn conversation_person(flags: tasks::Flags, requester: tasks::Party) -> Option<u64> {
    if flags.conversation
        && let tasks::Party::Person(person) = requester
    {
        Some(person)
    } else {
        None
    }
}

fn newest_work(started: Box<[forge::CopyStartedView]>) -> (Box<[forge::CopyStartedView]>, bool) {
    let skip = started.len().saturating_sub(skein_lib::usize_of(forge::CHAT_ROOTS));
    if skip == 0 {
        return (started, false);
    }
    let mut kept = List::with_capacity(forge::CHAT_ROOTS);
    for work in started.into_iter().skip(skip) {
        kept.push(work).expect("tail of the copy work list");
    }
    (kept.into_boxed(), true)
}

#[cfg(test)]
mod tests;
