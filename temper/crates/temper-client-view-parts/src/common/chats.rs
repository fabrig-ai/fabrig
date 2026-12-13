//! Shared chats items (temper/docs/design/client/view-crates.md, 3.3).
use crate::cards::CardWords as _;
use crate::words::{Times, Word, Words};
use alloc::boxed::Box;
use jig_client::contract::{self as c, TaskLine};
use skein_ui::{Builder, phrases::Hole};
use temper_client_domain::{
    Domain,
    pages::{chat::OfferLanding, chats::ended},
};

pub fn outcome_text(b: &mut Builder, words: &Words, outcome: &jig_client::Outcome, text_limit: u32) {
    use jig_client::{Answered, Outcome};
    match outcome {
        Outcome::Answered(Answered::Jig(jig_client::contract::Answer::Done(value))) => words.outcome(b, value),
        Outcome::Answered(Answered::Jig(jig_client::contract::Answer::Refused { refusal, .. })) => {
            words.refusal(b, refusal, text_limit);
        }
        Outcome::Full { .. }
        | Outcome::NotKept
        | Outcome::Held
        | Outcome::Unknown
        | Outcome::Limit
        | Outcome::Unconfirmed => {
            crate::cards::text(b, skein_ui::Role::Status, &failure_notice(words, outcome));
        }
        Outcome::Answered(Answered::Family(_)) => {}
        Outcome::Unsent | Outcome::Lost => unreachable!("temper's requests carry no value"),
    }
}

/// The view's wording for a failed request, as one line for the TUI notice.
#[must_use]
pub fn failure_notice(words: &Words, outcome: &jig_client::Outcome) -> Box<[u8]> {
    use crate::cards::{P, words::say};
    use jig_client::{Answered, Outcome};
    match outcome {
        Outcome::Answered(Answered::Jig(jig_client::contract::Answer::Refused { refusal, .. })) => {
            crate::cards::refusal_words(words, refusal)
        }
        Outcome::Full { held, room_at } => {
            say(words, P::AnswersFull, &[Hole::Number(u64::from(*held)), Hole::Wall(*room_at)])
        }
        Outcome::NotKept | Outcome::Held | Outcome::Unsent => say(words, P::RequestNotKept, &[]),
        Outcome::Unknown | Outcome::Lost => say(words, P::Unknown, &[]),
        Outcome::Limit => say(words, P::RequestsInFlight, &[]),
        Outcome::Unconfirmed => say(words, P::RequestUnconfirmed, &[]),
        Outcome::Answered(Answered::Jig(jig_client::contract::Answer::Done(_)) | Answered::Family(_)) => Box::default(),
    }
}

pub(crate) fn row_state(
    root: Option<&Domain>,
    line: &TaskLine,
    me: &jig_client::contract::Me,
    words: &Words,
) -> (skein_ui::Style, Box<[u8]>) {
    if line.ended_at.is_some() || ended(&line.chip) {
        return (crate::look::STATUS_QUIET, words.say(Word::HomeClosed, &[]));
    }
    if let jig_client::facts::ChatStatus::WaitingForYou { .. } =
        jig_client::facts::chat_status(&line.chip, &line.waits_on, None, line.project, me)
    {
        return (crate::look::STATUS_YOURS, words.say(Word::HomeWaiting, &[]));
    }
    line_status(root, line, me, words)
}

/// The row on Chats keeps the chat bar's words except for waits on delegates or a landing.
#[must_use]
pub fn chats_row_state(root: &Domain, line: &TaskLine, me: &c::Me, words: &Words) -> (skein_ui::Style, Box<[u8]>) {
    if line.ended_at.is_some() || ended(&line.chip) {
        return (crate::look::STATUS_QUIET, words.say(Word::ChatClosed, &[]));
    }
    line_status(Some(root), line, me, words)
}

/// The wait that the Chats list puts first and marks with the signal colour.
#[must_use]
pub fn waits_on_person(line: &TaskLine, me: &c::Me) -> bool {
    if line.ended_at.is_some() || ended(&line.chip) || temper_client_domain::pages::chat::paused(&line.chip, me) {
        return false;
    }
    if let c::WaitsOn::Party { .. } = line.waits_on
        && let jig_client::facts::ChatStatus::WaitingForYou { .. } =
            jig_client::facts::chat_status(&line.chip, &line.waits_on, None, line.project, me)
    {
        return true;
    }
    waits_on_words(
        &line.waits_on,
        line.chip.details.details.live_delegates,
        line.requester,
        &line.chip.details.details.wake,
        me,
    )
}

fn waits_on_words(waits_on: &c::WaitsOn, live: u32, requester: c::Requester, wake: &c::WakePolicy, me: &c::Me) -> bool {
    live == 0
        && waits_on_delegates(waits_on)
        && requester == c::Requester::Person(me.party.number)
        && match wake.words {
            c::WakeRule::Never => false,
            c::WakeRule::Immediate | c::WakeRule::Batch { .. } | c::WakeRule::Paced { .. } => true,
        }
}

fn line_status(root: Option<&Domain>, line: &TaskLine, me: &c::Me, words: &Words) -> (skein_ui::Style, Box<[u8]>) {
    use temper_client_domain::pages::{chat, delegation};
    if let Some(wait) = &line.wait
        && let Some(landing) = OfferLanding::from_wait(line.chip.task, wait)
        && !chat::paused(&line.chip, me)
    {
        let tag = words.say(Word::WaitOfferToLand, &[Hole::Number(landing.offer)]);
        return (crate::look::STATUS_WAITING, words.say(Word::ChatWaitTag, &[Hole::Name(tag)]));
    }
    let count = line.chip.details.details.live_delegates;
    if let Some(root) = root
        && count > 0
        && waits_on_delegates(&line.waits_on)
        && !chat::paused(&line.chip, me)
    {
        let wait = if count == 1 {
            if let Some(delegate) = root.pages().lone_delegate(root.client(), line.chip.task) {
                let tag = crate::shared::tag_words(
                    delegation::line_tag(delegate),
                    Some(me.party.number),
                    crate::shared::TagForm::Row,
                    words,
                );
                words.say(Word::ChatWaitTag, &[Hole::Name(tag)])
            } else {
                words.say(Word::ChatWaitDelegate, &[])
            }
        } else {
            words.say(Word::ChatWaitCount, &[Hole::Number(u64::from(count))])
        };
        return (crate::look::STATUS_WAITING, wait);
    }
    status_words(&line.chip, (&line.waits_on, None, None), (line.project, line.requester), None, me, words)
}

fn waits_on_delegates(waits_on: &c::WaitsOn) -> bool {
    *waits_on == c::WaitsOn::Delegates || *waits_on == c::WaitsOn::News
}

/// Whether the compatibility summary lets the chat's own work wait take the status line.
#[must_use]
pub fn chat_waits_take_status(task: &c::Task) -> bool {
    // Jig's summary has no variant for a reported step; the document names it instead.
    waits_on_delegates(&task.waits_on)
        || (task.waits_on == c::WaitsOn::Nothing && OfferLanding::in_task(task).is_some())
}

/// The chat's wait on its delegates or landing, not when another wait takes the status line.
#[must_use]
pub fn status_waiting_line(
    root: &Domain,
    task: &c::Task,
    me: &c::Me,
    words: &Words,
    times: &mut Times,
) -> Option<crate::shared::WaitingLine> {
    if task.result.is_some()
        || ended(&task.chip)
        || temper_client_domain::pages::chat::paused(&task.chip, me)
        || !chat_waits_take_status(task)
    {
        return None;
    }
    let line = crate::shared::waiting_line(root, words, times.now)?;
    if let Some(next) = line.next {
        times.next = [times.next, Some(next)].into_iter().flatten().min();
    }
    Some(line)
}

#[must_use]
pub fn status_words(
    chip: &jig_client::contract::Chip,
    (waits_on, delegates, run_wait): (
        &jig_client::contract::WaitsOn,
        Option<u32>,
        Option<&jig_client::contract::TaskRunWait>,
    ),
    (project, requester): (u32, jig_client::contract::Requester),
    wake: Option<&jig_client::contract::WakePolicy>,
    me: &jig_client::contract::Me,
    words: &Words,
) -> (skein_ui::Style, Box<[u8]>) {
    status_words_for(chip, (waits_on, delegates, run_wait), (project, requester), wake, me, words, false)
}

pub(super) fn status_words_for(
    chip: &jig_client::contract::Chip,
    (waits_on, delegates, run_wait): (
        &jig_client::contract::WaitsOn,
        Option<u32>,
        Option<&jig_client::contract::TaskRunWait>,
    ),
    (project, requester): (u32, jig_client::contract::Requester),
    wake: Option<&jig_client::contract::WakePolicy>,
    me: &jig_client::contract::Me,
    words: &Words,
    terminal: bool,
) -> (skein_ui::Style, Box<[u8]>) {
    use jig_client::contract::{ChipPhaseFacts, HoldCategory, TaskRunWait, TaskWaitWhy, WaitsOn};
    use jig_client::facts::{ChatStatus, RunWaitKind};
    if ended(chip) {
        return (crate::look::STATUS_QUIET, words.say(Word::ChatClosed, &[]));
    }
    if temper_client_domain::pages::chat::paused(chip, me) {
        return (crate::look::STATUS_QUIET, words.say(Word::ChatPaused, &[]));
    }
    let live = delegates.unwrap_or({
        let ChipPhaseFacts { details, .. } = chip.details.as_ref();
        details.live_delegates
    });
    let waits_on = if live == 0 && *waits_on == WaitsOn::Delegates { &WaitsOn::News } else { waits_on };
    let wake = wake.unwrap_or(&chip.details.details.wake);
    if let WaitsOn::Question { number } = waits_on {
        return (crate::look::STATUS_WAITING, words.say(Word::WaitingForQuestion, &[Hole::Number(*number)]));
    }
    let narrowed = if waits_on_delegates(waits_on) && live > 0 {
        Some(words.say(Word::WaitingForDelegates, &[Hole::Number(u64::from(live))]))
    } else if waits_on_words(waits_on, live, requester, wake, me) {
        Some(words.say(Word::WaitingForYourWords, &[]))
    } else {
        None
    };
    if let Some(name) = narrowed {
        return (crate::look::STATUS_WAITING, name);
    }
    let status = jig_client::facts::chat_status(chip, waits_on, run_wait, project, me);
    let holes = match &status {
        ChatStatus::Tool { tool, .. } => Some(Hole::Name(tool.clone())),
        ChatStatus::RunWaiting(_)
        | ChatStatus::Starting
        | ChatStatus::Writing
        | ChatStatus::Working { .. }
        | ChatStatus::WaitingForYou { .. }
        | ChatStatus::WaitingFor(_)
        | ChatStatus::Parked
        | ChatStatus::Retrying { .. }
        | ChatStatus::HostRefused(_)
        | ChatStatus::Held(_)
        | ChatStatus::Closing
        | ChatStatus::Ended { .. } => None,
    };
    let token = match status {
        ChatStatus::WaitingForYou { .. } => crate::look::STATUS_YOURS,
        ChatStatus::HostRefused(_) | ChatStatus::Held(_) => crate::look::STATUS_HELD,
        ChatStatus::Retrying { .. } => crate::look::STATUS_RETRYING,
        ChatStatus::Starting | ChatStatus::Writing | ChatStatus::Tool { .. } | ChatStatus::Working { .. } => {
            crate::look::STATUS_ACTIVE
        }
        ChatStatus::RunWaiting(_) | ChatStatus::WaitingFor(_) => crate::look::STATUS_WAITING,
        ChatStatus::Parked | ChatStatus::Closing | ChatStatus::Ended { .. } => crate::look::STATUS_QUIET,
    };
    if terminal
        && status == ChatStatus::RunWaiting(RunWaitKind::Account)
        && let Some(TaskRunWait::Account { why: TaskWaitWhy::Untooled { worker }, .. }) = run_wait
    {
        return (token, words.say(Word::RunningUntooled, &[Hole::Number(u64::from(*worker))]));
    }
    let name = match status {
        ChatStatus::Held(ref reason @ HoldCategory::Exceeded(_)) => {
            crate::cards::hold_phrase(chip.task, reason, words, me.budgets)
        }
        ChatStatus::WaitingForYou { .. } => words.say(Word::WaitingForYou, &[]),
        ChatStatus::Ended { .. } => words.say(Word::ChatClosed, &[]),
        ChatStatus::RunWaiting(_)
        | ChatStatus::Starting
        | ChatStatus::Writing
        | ChatStatus::Tool { .. }
        | ChatStatus::Working { .. }
        | ChatStatus::WaitingFor(_)
        | ChatStatus::Parked
        | ChatStatus::Retrying { .. }
        | ChatStatus::HostRefused(_)
        | ChatStatus::Held(_)
        | ChatStatus::Closing => words.say_word(jig_client::words::Word::status(&status), holes.as_slice()),
    };
    (token, name)
}

/// Active work follows the bar, including while words stream (client/pages/README.md).
#[must_use]
pub fn active(root: &Domain, words: &Words) -> bool {
    let Some(chat) = root.pages().chat() else { return false };
    let Some(task) = chat.task(root.client()) else { return false };
    let Some(me) = root.pages().me(root.client()) else { return false };
    if task.result.is_some() {
        return false;
    }
    let (token, _) = status_words(
        &task.chip,
        (&task.waits_on, Some(chat.waiting_delegates(root.client())), task.run_wait.as_ref()),
        (task.project, task.requester),
        Some(&task.wake),
        me,
        words,
    );
    token == crate::look::STATUS_ACTIVE
}

/// The conversation draws dots until the reply's words begin (client/pages/README.md).
#[must_use]
pub fn working(root: &Domain, words: &Words, thread: &jig_client::thread::Thread) -> bool {
    active(root, words) && words_not_begun(thread)
}

/// A nonempty provisional line settles the work before it (client/pages/README.md and client/pages/task.md, 2).
#[must_use]
pub fn words_not_begun(thread: &jig_client::thread::Thread) -> bool {
    match thread.lines().into_boxed().last() {
        Some(jig_client::thread::Line::Provisional { text, .. }) => text.is_empty(),
        Some(
            jig_client::thread::Line::Activity { .. }
            | jig_client::thread::Line::Words { .. }
            | jig_client::thread::Line::Turn { .. }
            | jig_client::thread::Line::Undecoded { .. },
        )
        | None => true,
    }
}
