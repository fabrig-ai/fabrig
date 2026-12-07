//! The same supplied row facts in the census and the task detail (temper/docs/design/client/pages/tasks.md, 2–3).
use super::Census;
use crate::{
    accounts::words::join,
    look,
    words::{Word, Words},
};
use alloc::boxed::Box;
use jig_client::contract as c;
use skein_lib::{Duration, Wall, bytes::copy_of};
use skein_ui::{Style, phrases::Hole};
use temper_client_domain::pages::tasks::{Phase, phase};

pub(super) const fn phase_label(phase: Phase) -> Word {
    match phase {
        Phase::Running => Word::TasksRunning,
        Phase::Queued => Word::TasksQueued,
        Phase::Idle => Word::TasksIdle,
        Phase::Waiting => Word::TasksWaiting,
        Phase::Closing => Word::TasksClosing,
        Phase::Paused => Word::TasksPaused,
        Phase::Stuck => Word::TasksStuck,
    }
}

pub(super) struct Title {
    pub(super) words: Box<[u8]>,
    untitled: bool,
}

impl Title {
    pub(super) const fn style(&self) -> Style {
        if self.untitled { look::TASKS_UNTITLED } else { look::TASKS_TITLE }
    }
}

pub(super) fn title(view: &Census<'_>, chip: &c::Chip) -> Title {
    let w = view.words;
    if let c::ChipExecutor::Job { .. } = chip.executor
        && let Some((_, piece)) = view.tasks.job_piece(chip.task)
        && let Some(words) = named_piece(piece)
    {
        return Title { words, untitled: false };
    }
    let words = crate::common::chat::task_row_title(chip, w);
    if words.is_empty() {
        Title { words: w.say(Word::TasksUntitled, &[Hole::Number(chip.task)]), untitled: true }
    } else {
        Title { words, untitled: false }
    }
}

pub(super) fn named_piece(chip: &c::Chip) -> Option<Box<[u8]>> {
    let title = crate::common::chat::row_title(chip.title.bytes());
    (!title.is_empty()).then_some(title)
}

// The connector's job kinds (temper/docs/design/domain/worker/jobs.md, opening table).
fn job_kind(kind: u32) -> Option<Word> {
    match kind {
        1 => Some(Word::TasksKindPrepare),
        2 => Some(Word::TasksKindKey),
        3 => Some(Word::TasksKindMerge),
        4 => Some(Word::TasksKindClose),
        5 => Some(Word::TasksKindFinish),
        6 => Some(Word::TasksKindHead),
        7 => Some(Word::TasksKindWrite),
        0 | 8..=u32::MAX => None,
    }
}

pub(super) fn age(w: &Words, elapsed: Duration) -> Box<[u8]> {
    let seconds = elapsed.as_nanos() / 1_000_000_000;
    let (word, n) = match seconds {
        0..=59 => (Word::TasksSeconds, seconds),
        60..=3_599 => (Word::TimeMinutes, seconds / 60),
        3_600..=86_399 => (Word::TimeHours, seconds / 3_600),
        86_400..=u64::MAX => (Word::TimeDays, seconds / 86_400),
    };
    w.say(word, &[Hole::Number(n)])
}

pub(super) struct Wait<'a> {
    pub(super) first: Option<&'a c::Wait>,
    pub(super) on: &'a c::WaitsOn,
}

pub(super) fn row_why(view: &Census<'_>, chip: &c::Chip, wait: Wait<'_>, wall: Wall, title: &[u8]) -> Box<[u8]> {
    if let c::ChipPhase::Held { reason, .. } = chip.details.phase
        && phase(chip) == Some(Phase::Stuck)
    {
        return in_piece(view, chip, title, stuck(view, chip, reason, chip.details.details.hold.as_ref(), None));
    }
    match chip.executor {
        c::ChipExecutor::Job { kind } => match job_kind(kind) {
            Some(name) => view.words.say(name, &[]),
            None => view.words.say(Word::Job, &[Hole::Number(u64::from(kind))]),
        },
        c::ChipExecutor::Agent { .. } => in_piece(view, chip, title, phase_why(view, chip, wait, wall, false)),
        c::ChipExecutor::Procedure { .. } | c::ChipExecutor::Party { .. } | c::ChipExecutor::Role { .. } => {
            Box::default()
        }
    }
}

fn in_piece(view: &Census<'_>, chip: &c::Chip, title: &[u8], why: Box<[u8]>) -> Box<[u8]> {
    let Some(piece) = view.piece_title(chip.task) else { return why };
    if piece.as_ref() == title {
        return why;
    }
    let within = view.words.say(Word::TasksIn, &[Hole::Name(piece)]);
    if why.is_empty() {
        return within;
    }
    join(&[&why, &view.words.say(Word::ToolSeparator, &[]), &within])
}

pub(super) fn why(view: &Census<'_>, task: &c::Task, wait: Wait<'_>, wall: Wall) -> Box<[u8]> {
    let chip = &task.chip;
    if let c::ChipPhase::Held { reason, .. } = chip.details.phase
        && phase(chip) == Some(Phase::Stuck)
    {
        let hold = match task.hold.as_deref() {
            Some(hold) if hold.reason == reason => Some(hold),
            Some(_) | None => chip.details.details.hold.as_ref(),
        };
        return stuck(view, chip, reason, hold, Some(task));
    }
    phase_why(view, chip, wait, wall, true)
}

fn stuck(
    view: &Census<'_>,
    chip: &c::Chip,
    reason: c::HoldCategory,
    hold: Option<&c::ChipHold>,
    task: Option<&c::Task>,
) -> Box<[u8]> {
    if let c::HoldCategory::Dependency { task: dependency } = reason {
        let known =
            if let Some(task) = task { crate::cards::proposal::dependency_chip(task, dependency) } else { None };
        return crate::cards::proposal::dependency_line(
            chip,
            dependency,
            known.or(view.tasks.related_task(dependency)),
            view.words,
        );
    }
    crate::common::hold::sentence(reason, hold, view.words, super::super::budgets(view.me))
}

fn phase_why(view: &Census<'_>, chip: &c::Chip, wait: Wait<'_>, wall: Wall, show_generic_running: bool) -> Box<[u8]> {
    let w = view.words;
    match &chip.details.phase {
        c::ChipPhase::Active(c::RunStage::Idle) => idle(view, chip.task, wait),
        c::ChipPhase::Active(c::RunStage::Due) => w.say(Word::TasksDue, &[]),
        c::ChipPhase::Active(c::RunStage::BackingOff { until }) => {
            retry(w, chip.details.details.retry.as_ref(), *until, wall)
        }
        c::ChipPhase::Active(
            run @ (c::RunStage::Preparing | c::RunStage::Claimed { .. } | c::RunStage::Running { .. }),
        ) => {
            if show_generic_running {
                observed(chip, w, *run)
            } else {
                observation(chip, w, *run).unwrap_or_default()
            }
        }
        c::ChipPhase::Waiting { dependencies, .. } => {
            if let Some(task) = dependencies.get(0) {
                dependency(view, *task)
            } else if let Some(wait) = wait.first
                && wait.task == chip.task
                && wait.kind == c::WaitKind::Resource
            {
                w.say(Word::TasksWaitsResource, &[])
            } else {
                Box::default()
            }
        }
        c::ChipPhase::Closing(stage) => w.say(
            match stage {
                c::ClosingStage::Run { .. } => Word::TasksSettlesRun,
                c::ClosingStage::Delegates => Word::TasksSettlesDelegates,
                c::ClosingStage::Effects => Word::TasksSettlesEffects,
                c::ClosingStage::Releases => Word::TasksSettlesReleases,
                c::ClosingStage::Settled => Word::TasksSettled,
            },
            &[],
        ),
        c::ChipPhase::Held { reason, .. } => paused(view, chip, reason),
        c::ChipPhase::Ended | c::ChipPhase::Person { .. } => Box::default(),
    }
}

pub(super) fn observed(chip: &c::Chip, w: &Words, run: c::RunStage) -> Box<[u8]> {
    match observation(chip, w, run) {
        Some(words) => words,
        None => w.say(Word::TasksWorking, &[]),
    }
}

fn observation(chip: &c::Chip, w: &Words, run: c::RunStage) -> Option<Box<[u8]>> {
    let word = if let Some(observation) = &chip.details.details.observation {
        match &observation.work {
            c::ChipWork::Preparing => Word::TasksPreparing,
            c::ChipWork::Starting => Word::TasksStarting,
            c::ChipWork::Writing => Word::TasksWriting,
            c::ChipWork::Tool { tool, .. } if !tool.is_empty() => return Some(one_line(tool)),
            c::ChipWork::Active | c::ChipWork::Tool { .. } => return None,
            c::ChipWork::Waiting => Word::TasksWorkingWait,
            c::ChipWork::Ending => Word::TasksEnding,
        }
    } else {
        match run {
            c::RunStage::Preparing => Word::TasksPreparing,
            c::RunStage::Claimed { .. } => Word::TasksStarting,
            c::RunStage::Running { .. } | c::RunStage::Idle | c::RunStage::Due | c::RunStage::BackingOff { .. } => {
                return None;
            }
        }
    };
    Some(w.say(word, &[]))
}

fn retry(w: &Words, retry: Option<&c::RetryNotice>, until: Wall, wall: Wall) -> Box<[u8]> {
    let (mut said, reason) = match retry {
        Some(
            c::RetryNotice::OwnerFailed { count, allowance, reason, .. }
            | c::RetryNotice::Failed { count, allowance, reason, .. },
        ) => {
            let head = w.say(Word::TasksRetry, &[Hole::Number(u64::from(*count))]);
            let tail = w.say(Word::TasksRetryOf, &[Hole::Number(u64::from(*allowance))]);
            (join(&[&head, &tail]), reason.as_ref())
        }
        Some(c::RetryNotice::Refused { count, reason }) => {
            (w.say(Word::TasksRetry, &[Hole::Number(u64::from(*count))]), reason.as_ref())
        }
        None => (w.say(Word::TasksRetrying, &[]), None),
    };
    let left = Duration::from_nanos(until.as_nanos().saturating_sub(wall.as_nanos()));
    said = join(&[&said, &w.say(Word::TasksRetryIn, &[Hole::Name(age(w, left))])]);
    if let Some(reason) = reason {
        let reason = one_line(reason.bytes());
        if !reason.is_empty() {
            let tail = w.say(Word::TasksRetryReason, &[Hole::Name(reason)]);
            said = join(&[&said, &tail]);
        }
    }
    said
}

fn idle(view: &Census<'_>, task: u64, wait: Wait<'_>) -> Box<[u8]> {
    if let Some(first) = wait.first
        && first.task == task
    {
        match &first.object {
            c::WaitObject::Question { number, .. }
            | c::WaitObject::Entry { kind: c::WaitedFor::Question, number, .. } => {
                return question(view, task, *number);
            }
            c::WaitObject::News { subscriptions, timer: None } if subscriptions.is_empty() => {
                return view.words.say(Word::TasksWaitsMessage, &[]);
            }
            c::WaitObject::Task(_) if first.kind == c::WaitKind::Delegate => {
                return view.words.say(Word::TasksWaitsDelegates, &[]);
            }
            c::WaitObject::Entry { .. }
            | c::WaitObject::Task(_)
            | c::WaitObject::Run(_)
            | c::WaitObject::News { .. }
            | c::WaitObject::Resource { .. }
            | c::WaitObject::Procedure { .. } => return Box::default(),
        }
    }
    match wait.on {
        c::WaitsOn::Question { number } => question(view, task, *number),
        c::WaitsOn::Delegates => view.words.say(Word::TasksWaitsDelegates, &[]),
        c::WaitsOn::News => view.words.say(Word::TasksWaitsMessage, &[]),
        c::WaitsOn::Dependencies { .. } | c::WaitsOn::Party { .. } | c::WaitsOn::Nothing => Box::default(),
    }
}

fn question(view: &Census<'_>, task: u64, number: u64) -> Box<[u8]> {
    if let Some(words) = view.tasks.question(task, number) {
        let said = one_line(words.bytes());
        if !said.is_empty() {
            return view.words.say(Word::TasksWaitsQuestion, &[Hole::Name(said)]);
        }
    }
    Box::default()
}

fn dependency(view: &Census<'_>, task: u64) -> Box<[u8]> {
    let w = view.words;
    let after = w.say(Word::TasksAfterTask, &[Hole::Number(task)]);
    if let Some(known) = view.tasks.related_task(task) {
        let name = crate::common::chat::row_title(known.title.bytes());
        if !name.is_empty() {
            return join(&[&after, &w.say(Word::TasksAfterTitle, &[Hole::Name(name)])]);
        }
    }
    after
}

fn paused(view: &Census<'_>, chip: &c::Chip, cause: &c::HoldCategory) -> Box<[u8]> {
    let w = view.words;
    if let Some(hold) = &chip.details.details.hold
        && &hold.reason == cause
    {
        if let c::HoldCategory::Placed { hold: number } = cause
            && let Some(placed) = hold.placed()
            && placed.number == *number
        {
            let by = match placed.owner {
                c::HoldOwner::Party { person } => person_name(view, person),
                c::HoldOwner::Task { task } => task_name(view, task, None),
            };
            return w.say(Word::TasksPausedBy, &[Hole::Name(by), Hole::Name(w.turn_clock(placed.placed_at))]);
        }
        if let Some(words) = &hold.words {
            let line = one_line(words.bytes());
            if !line.is_empty() {
                return line;
            }
        }
    }
    crate::cards::hold_phrase(chip.task, cause, w, super::super::budgets(view.me))
}

pub(super) fn requester(view: &Census<'_>, task: &c::Task, who: c::Requester) -> Option<Box<[u8]>> {
    match who {
        c::Requester::Task(number) => Some(task_name(view, number, lineage_chip(task, number))),
        c::Requester::Person(number) => Some(person_name(view, number)),
        c::Requester::Deployment { .. } => None,
    }
}

pub(super) fn requester_title(view: &Census<'_>, task: &c::Task, number: u64) -> Box<[u8]> {
    match task_title(view, number, lineage_chip(task, number)) {
        Some(title) => title,
        None => view.words.say(Word::Task, &[Hole::Number(number)]),
    }
}

#[expect(clippy::manual_find, reason = "the step subset uses a loop for the supplied lineage")]
fn lineage_chip(task: &c::Task, number: u64) -> Option<&c::Chip> {
    for chip in &task.lineage_chips {
        if chip.task == number {
            return Some(chip);
        }
    }
    None
}

fn task_title(view: &Census<'_>, number: u64, also: Option<&c::Chip>) -> Option<Box<[u8]>> {
    named_piece(view.tasks.related_task(number).or(also)?)
}

fn task_name(view: &Census<'_>, number: u64, also: Option<&c::Chip>) -> Box<[u8]> {
    let name = view.words.say(Word::Task, &[Hole::Number(number)]);
    if let Some(title) = task_title(view, number, also) {
        return join(&[&name, &view.words.say(Word::ToolSeparator, &[]), &title]);
    }
    name
}

fn person_name(view: &Census<'_>, number: u64) -> Box<[u8]> {
    if let Some(me) = view.me
        && me.party.number == number
    {
        return view.words.say(Word::TasksYou, &[]);
    }
    view.words.say(Word::TasksPerson, &[Hole::Number(number)])
}

// The first line is all a row promises; retain its ellipsis at a line or length cut.
pub(super) fn one_line(text: &[u8]) -> Box<[u8]> {
    let end = skein_lib::bytes::find(text, b"\n").unwrap_or(text.len());
    let first = text.get(..end).expect("first line fits").trim_ascii();
    let head = skein_lib::bytes::utf8_prefix(first, 160);
    if head.len() < first.len() || end < text.len() { join(&[head, "…".as_bytes()]) } else { copy_of(head) }
}
