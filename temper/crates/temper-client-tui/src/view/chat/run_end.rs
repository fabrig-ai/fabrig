//! A run end in the conversation (temper/docs/design/client/tui/pages/run-end.md, 1–2).
use super::{Words, working};
use crate::{look, words::Word};
use alloc::boxed::Box;
use jig_client::{
    contract as c,
    facts::{ChatStatus, chat_status},
};
use skein_lib::{
    Wall,
    bytes::{concat, find},
};
use skein_ui::{Style, phrases::Hole};
use temper_client_domain::{
    Domain,
    pages::{chat::Chat, chats},
};
use temper_client_view_words::words::run_end::{Cut, limit_label};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Status {
    Quiet,
    Trying,
    Closed,
}

impl Status {
    pub(super) fn read(root: &Domain, chat: &Chat, active: bool) -> Self {
        if chat.thread.lines.edges.before != jig_client::thread::window::Edge::End
            || chat.thread.loaded < chat.thread.committed
        {
            return Self::Closed;
        }
        if let Some(talk) = chat.talk()
            && talk.open().is_none()
        {
            return Self::Closed;
        }
        let Some(task) = chat.task(root.client()) else { return Self::Quiet };
        if task.result.is_some() || chats::ended(&task.chip) {
            return Self::Closed;
        }
        if active {
            return Self::Trying;
        }
        // The running line also describes waits that do not promise a retry.
        if let Some(me) = root.pages().me(root.client())
            && let ChatStatus::Retrying { .. } =
                chat_status(&task.chip, &task.waits_on, task.run_wait.as_ref(), task.project, me)
        {
            return Self::Trying;
        }
        Self::Quiet
    }
}

// Only a delivery receipt names an offer made by this run. The standing list can hold an older offer.
pub(super) fn delivered_offer(turn: &c::Turn, call: &c::Call) -> bool {
    if call.tool.bytes() != b"deliver" || call.failed {
        return false;
    }
    for message in &turn.messages {
        for block in &message.blocks {
            if let c::Block::Result { call: number, summary, failed: false } = block
                && *number == call.number
                && summary.bytes().starts_with(b"delivered\nreceipt ")
                && (find(summary.bytes(), b" text=offer ").is_some() || find(summary.bytes(), b"; offer ").is_some())
            {
                return true;
            }
        }
    }
    false
}

#[derive(Debug)]
pub(crate) enum Line {
    Parked(Cut),
    Bound(c::RunBound),
    Cancelled,
    Interrupted { reason: Word, trying: bool },
    Refused(Refusal),
}

impl Line {
    pub(super) fn current(&mut self, status: Status) {
        match self {
            Self::Refused(streak) => streak.status = status,
            Self::Interrupted { trying, .. } => *trying = status == Status::Trying,
            Self::Parked(_) | Self::Bound(_) | Self::Cancelled => {}
        }
    }

    pub(super) fn carry_on(&self) -> bool {
        match self {
            Self::Parked(_) | Self::Bound(c::RunBound::Turns(_) | c::RunBound::Time(_)) | Self::Cancelled => true,
            Self::Bound(c::RunBound::Spend(_)) => false,
            Self::Interrupted { trying, .. } => !trying,
            Self::Refused(streak) => streak.next.is_none() && streak.status == Status::Quiet,
        }
    }

    pub(super) fn words(&self, words: &Words) -> (Box<[u8]>, Style) {
        let line = match self {
            Self::Parked(cut) => parked(words, cut),
            Self::Bound(bound) => match limit_label(words.view(), *bound) {
                Some(label) => words.say(Word::RunPausedAt, &[Hole::Name(label)]),
                None => words.say(Word::RunBudgetSpent, &[]),
            },
            Self::Cancelled => words.say(Word::RunStopped, &[]),
            Self::Interrupted { reason, trying } => {
                let ending = if *trying { Word::RunTryingAgain } else { Word::RunCarryOn };
                concat(&[&words.say(*reason, &[]), &words.say(ending, &[])])
            }
            Self::Refused(streak) => return streak.words(words),
        };
        (line, look::HINT)
    }
}

fn parked(words: &Words, cut: &Cut) -> Box<[u8]> {
    let clause = match cut {
        Cut::None => Box::default(),
        Cut::Named { description, more: 0 } => words.say(Word::ParkedCutNamed, &[Hole::Name(description.clone())]),
        Cut::Named { description, more } => {
            words.say(Word::ParkedCutMore, &[Hole::Name(description.clone()), Hole::Number(*more)])
        }
        Cut::Unnamed { count: 1 } => words.say(Word::ParkedCutOne, &[]),
        Cut::Unnamed { count } => words.say(Word::ParkedCutMany, &[Hole::Number(*count)]),
    };
    concat(&[&words.say(Word::ParkedWithoutReply, &[]), &clause, b".", &words.say(Word::RunCarryOn, &[])])
}

#[derive(Debug)]
pub(crate) struct Refusal {
    since: Wall,
    at: Wall,
    tries: u64,
    next: Option<Wall>,
    status: Status,
}

impl Refusal {
    pub(super) const fn new(began: Option<Wall>, at: Wall) -> Self {
        let since = match began {
            Some(began) => began,
            None => at,
        };
        Self { since, at, tries: 1, next: None, status: Status::Closed }
    }

    pub(super) fn refused(&mut self, at: Wall) {
        self.tries = self.tries.saturating_add(1);
        self.at = at;
        self.next = None;
    }

    pub(super) fn began(&mut self, at: Wall) {
        if self.next.is_none() {
            self.next = Some(at);
        }
    }

    fn words(&self, words: &Words) -> (Box<[u8]>, Style) {
        if let Some(next) = self.next {
            let time = working::time(working::seconds(self.since, next), words);
            return (words.say(Word::RunRefusalPassed, &[Hole::Name(time)]), look::HINT);
        }
        match self.status {
            Status::Trying => {
                let time = working::time(working::seconds(self.since, self.at), words);
                (words.say(Word::RunRefusalRetrying, &[Hole::Number(self.tries), Hole::Name(time)]), look::WARN)
            }
            Status::Quiet => (words.say(Word::RunRefusalStopped, &[]), look::HINT),
            Status::Closed => (words.say(Word::RunRefusalEnded, &[]), look::HINT),
        }
    }
}
