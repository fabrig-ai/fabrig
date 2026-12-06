//! Messages retained as holdings beyond their run's fence (jig/docs/design/domain/tasks/messages.md, 2).
use crate::deferrals::{self, UntilCheck};
use crate::domain::{Domain, entrance, publish, record as task_record, refused, task_mut};
use crate::questions::holdings::{met_cause, pace};
use crate::{
    Deferral, DeferralRefusal, EndedBy, Executor, Heard, HoldingAdmission, HoldingEntryKind, HoldingState, Limits,
    MessageKind, Party, Problem, Refusal, Request, ResultKind, TaskRecord, Word,
};
use alloc::boxed::Box;
use skein_lib::{Decimal, Env, List, Queue, ReplyTo, Wall, bytes};

/// One unrecorded message, with the receipt and pace of its holding.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct KeptMessage {
    pub word: Word,
    pub state: HoldingState,
}

impl KeptMessage {
    #[must_use]
    pub const fn new(word: Word, receipt: Heard) -> Self {
        Self { word, state: HoldingState { heard: Some(receipt), mark: Some(receipt.at), ..HoldingState::EMPTY } }
    }

    fn met(&self) -> Option<u64> {
        self.state.deferral.as_ref()?.met
    }

    pub(crate) fn has_entry(&self, number: u64) -> bool {
        self.state.reminder == Some(number) || self.met() == Some(number)
    }
}

/// Whether words direct this task: a person's, or its requester task's
/// (jig/docs/design/domain/tasks/messages.md, 2). This does not test whether the task keeps words.
#[must_use]
pub fn directing_words(record: &TaskRecord, word: &Word) -> bool {
    word.kind == MessageKind::Words
        && match word.from {
            Party::Person(_) => true,
            Party::Task(_) => word.from == record.requester,
            Party::Deployment { .. } => false,
        }
}

/// Whether a fence-taken message of a task that keeps words stays until recorded.
pub(crate) fn keep_after_read(record: &TaskRecord, word: &Word) -> bool {
    use crate::{MessageFamily, Spoken};
    match crate::message_family(&word.kind) {
        MessageFamily::Spoken(Spoken::Answer { .. }) => true,
        MessageFamily::Spoken(Spoken::Words) => directing_words(record, word),
        MessageFamily::Spoken(Spoken::Question)
        | MessageFamily::Hint(_)
        | MessageFamily::Slot(_)
        | MessageFamily::Separate(_)
        | MessageFamily::Virtual => false,
        MessageFamily::Result => word.kind.result() == Some(&ResultKind::Failed),
    }
}

/// Fresh-brief agent tasks keep words independently of questions and dependencies.
pub(crate) fn keeping(domain: &Domain, row: &TaskRecord) -> bool {
    if row.flags.conversation {
        return false;
    }
    match row.flags.ended_by {
        EndedBy::Requester | EndedBy::Standing => return false,
        EndedBy::Result | EndedBy::Closer(_) => {}
    }
    let charter = match row.executor() {
        Executor::Agent { charter } => charter,
        Executor::Procedure { .. } | Executor::Person(_) | Executor::Job { .. } => return false,
    };
    let mut latest = 0;
    let mut resumes = false;
    for version in domain.charters() {
        if version.number == charter && version.revision <= row.settings.task && version.revision >= latest {
            latest = version.revision;
            resumes = version.resumes;
        }
    }
    !resumes
}

pub(crate) fn record(
    domain: &mut Domain,
    env: &Env<Limits>,
    to: ReplyTo,
    number: u64,
    messages: &[u64],
    out: &mut Queue<Request>,
) {
    if !domain.ready() {
        return refused(to, Some(number), Refusal::NotReady, out);
    }
    let to = match entrance(domain, to, number) {
        Ok(to) => to,
        Err((to, why)) => return refused(to, Some(number), why, out),
    };
    let task = task_mut(domain, number).expect("recording entrance checked");
    let capacity = u32::try_from(messages.len()).expect("root bounds recording names");
    let mut recorded = List::with_capacity(capacity);
    let mut unknown = List::with_capacity(capacity);
    let mut kept = List::with_capacity(u32::try_from(task.record.unrecorded().len()).expect("bounded words"));
    let mut conditions = List::with_capacity(capacity);
    let previous = match task.record.agent_mut() {
        Some(agent) => core::mem::replace(&mut agent.unrecorded, Box::new([])),
        None => Box::new([]),
    };
    for message in previous {
        if !messages.contains(&message.word.number) {
            kept.push(message).expect("retained subset fits");
            continue;
        }
        if let Some(deferral) = message.state.deferral
            && let Some(condition) = deferral.condition
        {
            conditions.push(condition).expect("one condition per recorded message");
        }
        recorded.push(message.word.number).expect("recording names counted");
    }
    let mut ordered = List::with_capacity(capacity);
    for &message in messages {
        if recorded.as_slice().contains(&message) {
            ordered.push(message).expect("recorded names counted");
        } else {
            unknown.push(message).expect("unknown names counted");
        }
    }
    if let Some(agent) = task.record.agent_mut() {
        agent.unrecorded = kept.into_boxed();
    }
    for condition in conditions.into_boxed() {
        deferrals::disarm(domain, &env.limits, number, condition);
    }
    publish(domain, env, number, out);
    out.push(Request::WordsRecorded {
        reply_to: to,
        task: number,
        recorded: ordered.into_boxed(),
        unknown: unknown.into_boxed(),
    });
}

/// A previous layout kept the message but not the receipt. Start its pace at this restore.
pub(crate) fn restore(row: &mut TaskRecord, at: Wall) -> bool {
    let mut updated = false;
    let Some(agent) = row.agent_mut() else { return false };
    for message in &mut agent.unrecorded {
        if message.state.heard.is_none() {
            message.state.heard = Some(Heard { attempt: 0, at });
            message.state.mark = Some(at);
            updated = true;
        }
    }
    updated
}

pub(crate) fn take_entries(row: &mut TaskRecord, read: Option<u64>, offered: &[u64], at: Wall) {
    let Some(read) = read else { return };
    let Some(agent) = row.agent_mut() else { return };
    for message in &mut agent.unrecorded {
        if let Some(entry) = message.state.reminder
            && crate::inbox::fence_takes(entry, read, Some(offered), &agent.refused)
        {
            message.state.reminder = None;
            message.state.reminded = true;
            message.state.mark = Some(at);
        }
        if let Some(entry) = message.met()
            && crate::inbox::fence_takes(entry, read, Some(offered), &agent.refused)
        {
            message.state.deferral = None;
            message.state.reminded = true;
            message.state.mark = Some(at);
        }
    }
}

pub(crate) fn is_entry(row: &TaskRecord, word: &Word) -> bool {
    if word.kind != MessageKind::HoldingReminder && word.kind != MessageKind::HoldingMet {
        return false;
    }
    for message in row.unrecorded() {
        if message.has_entry(word.number) {
            return true;
        }
    }
    false
}

pub(crate) fn project(row: &TaskRecord) -> Box<[Word]> {
    let mut entries = List::with_capacity(u32::try_from(row.unrecorded().len()).expect("bounded kept messages"));
    for message in row.unrecorded() {
        if let Some(number) = message.state.reminder {
            entries.push(entry_word(message, number, HoldingEntryKind::Reminder)).expect("one entry per message");
        } else if let Some(number) = message.met() {
            entries.push(entry_word(message, number, HoldingEntryKind::Met)).expect("one entry per message");
        }
    }
    entries.into_boxed()
}

pub(crate) fn numbered(
    domain: &mut Domain,
    limits: &Limits,
    holder: u64,
    message: u64,
    entry: &crate::NumberedEntry,
) -> Option<Word> {
    let message = find_mut(&mut task_mut(domain, holder)?.record, message)?;
    let condition = match entry.entry.kind {
        HoldingEntryKind::Reminder if pace::owed(&message.state) => {
            message.state.reminder = Some(entry.number);
            None
        }
        HoldingEntryKind::Met => {
            let deferral = message.state.deferral.as_mut()?;
            if deferral.met.is_some() {
                return None;
            }
            deferral.met = Some(entry.number);
            deferral.condition.take()
        }
        HoldingEntryKind::Offer | HoldingEntryKind::Reminder => return None,
    };
    let word = entry_word(message, entry.number, entry.entry.kind);
    if let Some(condition) = condition {
        deferrals::disarm(domain, limits, holder, condition);
    }
    Some(word)
}

fn entry_word(message: &KeptMessage, number: u64, kind: HoldingEntryKind) -> Word {
    let name = Decimal::of(message.word.number);
    let (kind, words, at) = match kind {
        HoldingEntryKind::Offer => unreachable!("a kept message was offered in the inbox"),
        HoldingEntryKind::Reminder => (
            MessageKind::HoldingReminder,
            bytes::concat(&[
                b"You heard message ",
                name.as_bytes(),
                b" and left it: record it with mark_read or a note's records, or defer it naming what you wait for.",
            ]),
            Wall::EPOCH,
        ),
        HoldingEntryKind::Met => {
            let deferral = message.state.deferral.as_ref().expect("met entry has a deferral");
            let cause = met_cause(deferral.until);
            (
                MessageKind::HoldingMet,
                bytes::concat(&[
                    b"Your deferral of message ",
                    name.as_bytes(),
                    b" is met: ",
                    &cause,
                    b". You deferred it because ",
                    &deferral.words,
                    b". Record it, or defer it again.",
                ]),
                deferral.since,
            )
        }
    };
    Word {
        forced: false,
        number,
        from: message.word.from,
        kind,
        words,
        at,
        hits: 1,
        eligible: true,
        each: false,
        passed: None,
    }
}

#[expect(clippy::manual_find, reason = "step code scans the bounded kept messages without closures")]
pub(crate) fn named<'a>(row: &'a TaskRecord, subject: &[u8]) -> Option<&'a KeptMessage> {
    let digits = subject.strip_prefix(b"message ")?;
    for message in row.unrecorded() {
        if Decimal::of(message.word.number).as_bytes() == digits {
            return Some(message);
        }
    }
    None
}

#[expect(clippy::manual_find, reason = "step code scans the bounded kept messages without closures")]
fn find_mut(row: &mut TaskRecord, number: u64) -> Option<&mut KeptMessage> {
    for message in &mut row.agent_mut()?.unrecorded {
        if message.word.number == number {
            return Some(message);
        }
    }
    None
}

pub(crate) fn defer(
    domain: &mut Domain,
    env: &Env<Limits>,
    act: &crate::connector_holdings::DeferSubject,
    number: u64,
    admission: HoldingAdmission,
    out: &mut Queue<Request>,
) -> Result<(), Box<Problem>> {
    let row = task_record(domain, act.task).expect("resolved holder is live");
    if !domain.ready() || !crate::moving::mutable(&row.phase) {
        return Err(deferrals::refusal(act.task, DeferralRefusal::HoldingNotHeld));
    }
    if !deferrals::valid_words(&act.words) {
        return Err(deferrals::refusal(act.task, DeferralRefusal::Words));
    }
    let mut old = None;
    for message in row.unrecorded() {
        if message.word.number == number {
            if let Some(deferral) = &message.state.deferral {
                old = deferral.condition;
            }
            break;
        }
    }
    let new = deferrals::check_until(
        domain,
        &env.limits,
        row,
        UntilCheck {
            until: act.until,
            at: env.wall,
            bound: None,
            subscription: admission.subscription,
            reads_project: admission.reads_project,
            replacing: old,
        },
    )?;
    // The condition walk reaches questions, not this message.
    let condition = deferrals::replace_condition(domain, env, act.task, old, new);
    let row = &mut task_mut(domain, act.task).expect("admitted holder live").record;
    let holding = &mut find_mut(row, number).expect("resolved message is kept").state;
    holding.reminder = None;
    holding.deferral = Some(Deferral {
        until: act.until,
        words: act.words.clone(),
        since: env.wall,
        attempt: act.attempt,
        condition,
        met: None,
    });
    publish(domain, env, act.task, out);
    Ok(())
}
