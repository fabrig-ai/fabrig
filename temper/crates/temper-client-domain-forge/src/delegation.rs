//! A chat's delegates (temper/docs/design/client/view.md, 5; temper/docs/design/client/tui/pages/waiting.md, 3).
use crate::Limits;
use alloc::boxed::Box;
use jig_client::{Handle, contract as c};
use skein_lib::List;

/// A task a chat's delegate call made, and the watch on its document.
#[derive(Debug)]
pub struct Delegation {
    pub task: u64,
    pub handle: Handle,
    pub final_task: Option<Box<c::Task>>,
    pub result_read: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Change,
    Report,
    Verdict,
    Approval,
    Job,
}
/// What a delegate is, as a person reads it (waiting.md, 3, *Its tag*).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tag<'a> {
    /// A work root's way name.
    Way(&'a [u8]),
    /// A person's task.
    Question { party: u64 },
    /// A document with neither a way nor a person.
    Contract(Kind),
    /// A line with neither a way nor a person; it carries no result contract.
    Task,
}
#[must_use]
pub fn tag(task: &c::Task) -> Tag<'_> {
    named_tag(task.recipes.as_ref(), &task.chip.executor).unwrap_or(Tag::Contract(kind(&task.result_contract)))
}
#[must_use]
pub fn line_tag(line: &c::TaskLine) -> Tag<'_> {
    named_tag(line.recipes.as_ref(), &line.chip.executor).unwrap_or(Tag::Task)
}
fn named_tag<'a>(recipes: Option<&'a c::WorkRecipes>, executor: &c::ChipExecutor) -> Option<Tag<'a>> {
    if let Some(recipes) = recipes {
        return Some(Tag::Way(&recipes.name));
    }
    match executor {
        c::ChipExecutor::Party { party } => Some(Tag::Question { party: *party }),
        c::ChipExecutor::Agent { .. }
        | c::ChipExecutor::Procedure { .. }
        | c::ChipExecutor::Role { .. }
        | c::ChipExecutor::Job { .. } => None,
    }
}
fn kind(contract: &c::TaskContractDocument) -> Kind {
    match contract {
        c::TaskContractDocument::Change { .. } => Kind::Change,
        c::TaskContractDocument::Report { .. } => Kind::Report,
        c::TaskContractDocument::Verdict { .. } => Kind::Verdict,
        c::TaskContractDocument::Job { .. } => Kind::Job,
        c::TaskContractDocument::Approval { .. } => Kind::Approval,
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Running,
    Held,
    Landed,
    Cleared,
    Uncleared,
    Done,
    Failed,
    Cancelled,
    Ended,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Said<'a> {
    Merge(&'a [u8]),
    Words(&'a [u8]),
}
/// What a delegation's card shows, from its task's document.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Facts<'a> {
    pub task: u64,
    pub kind: Kind,
    pub goal: bool,
    pub state: State,
    pub title: &'a [u8],
    pub said: Option<Said<'a>>,
    pub steps: Option<u8>,
}
#[must_use]
pub fn facts(task: &c::Task) -> Facts<'_> {
    facts_with_result(task, None)
}

/// The same result wording when a separate result read supplies the outcome.
#[must_use]
pub fn facts_with_result<'a>(task: &'a c::Task, result: Option<&'a c::Result>) -> Facts<'a> {
    let kind = kind(&task.result_contract);
    let ended = if let Some(result) = result {
        Some(result_ending(result))
    } else {
        match &task.result {
            Some(c::TaskResult::Document(result)) => Some(result_ending(result)),
            Some(c::TaskResult::Ending(how)) => Some(owner_ending(how)),
            None => match &task.chip.details.details.ending {
                Some(how) => Some(owner_ending(how)),
                None => None,
            },
        }
    };
    let (mut state, value, reason) = ended.unwrap_or((
        if task.hold.is_some() || task.chip.phase == c::Phase::Held { State::Held } else { State::Running },
        None,
        None,
    ));
    if state == State::Done
        && kind == Kind::Change
        && let Some(c::ResultValue::Change { kind: 1, .. }) = value
    {
        state = State::Landed;
    }
    let words = result_words(value).or(reason);
    if state == State::Landed
        && let Some(words) = words
    {
        if skein_lib::bytes::find(words, b"\nCleared by ").is_some() {
            state = State::Cleared;
        } else if skein_lib::bytes::find(words, b"\nNot cleared:").is_some() {
            state = State::Uncleared;
        }
    }
    let said = match words {
        Some(words) => Some(match if state == State::Landed { merge_commit(words) } else { None } {
            Some(commit) => Said::Merge(commit.get(..7).expect("commit has seven hex bytes")),
            None => Said::Words(words),
        }),
        None => None,
    };
    Facts {
        task: task.chip.task,
        kind,
        goal: match &task.chip.executor {
            c::ChipExecutor::Agent { .. } => task.priority.is_some(),
            c::ChipExecutor::Procedure { .. }
            | c::ChipExecutor::Job { .. }
            | c::ChipExecutor::Party { .. }
            | c::ChipExecutor::Role { .. } => false,
        },
        state,
        title: task.chip.title.bytes(),
        said,
        steps: if kind == Kind::Change {
            Some(if state == State::Landed || state == State::Cleared || state == State::Uncleared { 4 } else { 0 })
        } else {
            None
        },
    }
}
fn result_ending(result: &c::Result) -> (State, Option<&c::ResultValue>, Option<&[u8]>) {
    let (state, value, reason) = ending(&result.ending);
    (state, result.value.as_ref().or(value), reason)
}

/// An ended line's outcome, with words for a completed or failed result.
#[must_use]
pub fn line_ending(line: &c::TaskLine) -> (State, Option<&[u8]>) {
    match &line.chip.details.details.ending {
        Some(c::ChipEnding::Done(c::ResultValue::Change { kind: 1, .. })) => (State::Landed, None),
        Some(c::ChipEnding::Done(value)) => (State::Done, result_words(Some(value))),
        Some(c::ChipEnding::Failed(reason)) => (State::Failed, Some(reason.bytes())),
        Some(c::ChipEnding::Cancelled { .. }) => (State::Cancelled, None),
        None => match line.chip.phase {
            c::Phase::Done => (State::Done, None),
            c::Phase::Failed => (State::Failed, None),
            c::Phase::Cancelled => (State::Cancelled, None),
            c::Phase::Ended
            | c::Phase::Waiting
            | c::Phase::Idle
            | c::Phase::Due
            | c::Phase::Preparing
            | c::Phase::Claimed
            | c::Phase::Running
            | c::Phase::BackingOff
            | c::Phase::Active
            | c::Phase::Held
            | c::Phase::Closing => (State::Ended, None),
        },
    }
}

fn result_words(value: Option<&c::ResultValue>) -> Option<&[u8]> {
    match value {
        Some(
            c::ResultValue::Report(words)
            | c::ResultValue::OwnerVerdict { words, .. }
            | c::ResultValue::Verdict { words, .. }
            | c::ResultValue::Connector { summary: words, .. }
            | c::ResultValue::Change { words, .. }
            | c::ResultValue::Choice { reason: words, .. }
            | c::ResultValue::Failure(words)
            | c::ResultValue::Words(words)
            | c::ResultValue::Approved { words: Some(words), .. },
        ) => Some(words.bytes()),
        Some(c::ResultValue::Approved { words: None, .. }) | None => None,
    }
}

/// The first line of the engine's landing words is its lowercase merge commit id.
#[must_use]
pub fn merge_commit(words: &[u8]) -> Option<&[u8]> {
    let words = match skein_lib::bytes::find(words, b"\n") {
        Some(end) => words.get(..end).expect("newline within words"),
        None => words,
    };
    if words.len() < 7 {
        return None;
    }
    for byte in words {
        if !byte.is_ascii_digit() && !(b'a'..=b'f').contains(byte) {
            return None;
        }
    }
    Some(words)
}
fn ending(how: &c::Ending) -> (State, Option<&c::ResultValue>, Option<&[u8]>) {
    match how {
        c::Ending::Task(how) => owner_ending(how),
        c::Ending::Done => (State::Done, None, None),
        c::Ending::Failed { reason: Some(reason) } => (State::Failed, None, Some(reason.bytes())),
        c::Ending::Failed { reason: None } => (State::Failed, None, None),
        c::Ending::Cancelled { reason: Some(reason), .. } | c::Ending::Withdrawn { reason } => {
            (State::Cancelled, None, Some(reason.bytes()))
        }
        c::Ending::Cancelled { reason: None, .. } => (State::Cancelled, None, None),
        c::Ending::Decided { .. } | c::Ending::Deleted => (State::Ended, None, None),
    }
}
fn owner_ending(how: &c::ChipEnding) -> (State, Option<&c::ResultValue>, Option<&[u8]>) {
    match how {
        c::ChipEnding::Done(value) => (State::Done, Some(value), None),
        c::ChipEnding::Failed(reason) => (State::Failed, None, Some(reason.bytes())),
        c::ChipEnding::Cancelled { reason, result, .. } => (State::Cancelled, result.as_ref(), Some(reason.bytes())),
    }
}
/// The tasks a delegate call made (temper-engine-smith answers.rs `CallAnswer::Delegated`): none
/// for a failed call or another tool.
pub fn delegated(call: &c::Call, into: &mut List<u64>) {
    if call.failed
        || (call.tool.bytes() != b"delegate" && call.tool.bytes() != b"change" && call.tool.bytes() != b"goal")
    {
        return;
    }
    call_tasks(call, into);
}
/// The tasks a way's `start` call made, by the same objects or acknowledgement as `delegated`.
pub fn started(call: &c::Call, into: &mut List<u64>) {
    if !call.failed && call.tool.bytes() == b"start" {
        call_tasks(call, into);
    }
}
fn call_tasks(call: &c::Call, into: &mut List<u64>) {
    let mut named = false;
    for object in &call.objects {
        if let c::ObjectKey::Task(task) = object {
            named = true;
            if into.push(*task).is_err() {
                return;
            }
        }
    }
    if named {
        return;
    }
    let Some(words) = &call.outcome else { return };
    let Some(numbers) = words.bytes().strip_prefix(b"Delegated tasks: ") else { return };
    let mut from = 0;
    for (at, byte) in numbers.iter().chain(core::iter::once(&b',')).enumerate() {
        if *byte == b',' {
            if let Some(task) = number(numbers.get(from..at).unwrap_or_default())
                && into.push(task).is_err()
            {
                return;
            }
            from = at.saturating_add(1);
        }
    }
}
/// The tasks whose results a result block carries, in temper's inbox words (temper-engine-domain
/// link.rs `inbox_words`).
pub fn results(summary: &[u8], into: &mut List<u64>) {
    let mut from = 0;
    for (at, byte) in summary.iter().chain(core::iter::once(&b'\n')).enumerate() {
        if *byte != b'\n' {
            continue;
        }
        let mut line = summary.get(from..at).unwrap_or_default();
        from = at.saturating_add(1);
        let end = digits(line);
        if end > 0
            && let Some(words) = line.get(end..)
            && let Some(words) = words.strip_prefix(b": ")
        {
            line = words;
        }
        let Some(words) = line.strip_prefix(b"Result from task ") else { continue };
        let end = digits(words);
        if words.get(end) == Some(&b':')
            && let Some(task) = number(words.get(..end).unwrap_or_default())
            && !into.as_slice().contains(&task)
            && into.push(task).is_err()
        {
            return;
        }
    }
}
/// The task whose result a chat heard (jig's owner activity `Heard`, a result from a task).
#[must_use]
pub fn heard(line: &c::Activity) -> Option<u64> {
    if let c::Activity::Heard(c::Word { from: c::Requester::Task(task), kind: c::MessageKind::Result(_), .. }) = line {
        Some(*task)
    } else {
        None
    }
}
fn digits(bytes: &[u8]) -> usize {
    let mut end = 0;
    while let Some(byte) = bytes.get(end)
        && byte.is_ascii_digit()
    {
        end = end.saturating_add(1);
    }
    end
}
fn number(bytes: &[u8]) -> Option<u64> {
    let bytes = bytes.trim_ascii();
    if bytes.is_empty() {
        return None;
    }
    let mut number = 0_u64;
    for byte in bytes {
        if !byte.is_ascii_digit() {
            return None;
        }
        number = number.checked_mul(10)?.checked_add(u64::from(byte.checked_sub(b'0')?))?;
    }
    Some(number)
}
#[must_use]
pub fn bound(limits: &Limits) -> u32 {
    // Leave room for me, accounts, the goal fact, trials, a running trial's task,
    // the chat's task and its run, and the watches the launchpad keeps beside them.
    limits.client.domain.reads.min(limits.client.domain.watches.saturating_sub(7).saturating_sub(limits.launchpad))
}
