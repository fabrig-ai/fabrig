//! Other task pages and shared task parts (temper/docs/design/client/pages/goal.md, 2, and temper/docs/design/client/pages/task.md, 2–4).
use crate::cards::CardWords as _;
use crate::{
    bindings::Bindings,
    common::too_large,
    look,
    words::{
        Times, Word, Words,
        run_end::{Cut, limit_label, parked_or_failed},
    },
};
use alloc::boxed::Box;
use jig_client::{Client, Latest, TooLarge, contract as c};
use skein_lib::{
    List,
    bytes::{concat, copy_of},
};
use skein_ui::{Builder, Role, Run, phrases::Hole};
use temper_client_domain::{
    Address, Domain,
    pages::{
        Act,
        delegation::{self, State as ResultState},
        task::{self, Shape, State},
    },
};
fn text(b: &mut Builder, role: Role, value: &[u8]) {
    b.open(role);
    b.name(value);
    b.text(Run::Plain, value);
    b.close();
}
fn region(b: &mut Builder, word: Word, words: &Words) {
    b.open(Role::Region);
    b.name(&words.say(word, &[]));
    text(b, Role::Heading { level: 2 }, &words.say(word, &[]));
}
pub fn main(
    b: &mut Builder,
    root: &Domain,
    words: &Words,
    bindings: &mut Bindings,
    rows: u32,
    times: &mut Times,
    sign_in: &crate::forge_sign_in::Forges,
) {
    if let Some(page) = root.pages().task()
        && page.shape == Shape::Milestone
        && page.document(root.client()).is_some()
    {
        super::milestone::main(b, root, words, bindings, rows, times, sign_in);
        return;
    }
    if let Some(page) = root.pages().task()
        && page.shape == Shape::Agent
        && page.document(root.client()).is_some()
    {
        super::agent::main(b, root, words, bindings, rows, times);
        return;
    }
    if let Some(page) = root.pages().task()
        && page.shape == Shape::Tracked
        && page.document(root.client()).is_some()
    {
        super::goal::main(b, root, words, bindings, rows, times, sign_in);
        return;
    }
    b.open(Role::Main);
    b.style(look::MAIN);
    b.style(look::PAGE);
    if let Some(page) = root.pages().task() {
        if let Some(task) = page.document(root.client()) {
            shown(b, root, page, task, words, bindings, rows, times);
        } else {
            reading(b, page, root.client(), words);
            watched_plan(b, root, words, bindings, rows, page.tree, Plan { word: Word::Plan, ended: None });
        }
    }
    crate::confirm::main(b, root, words, bindings, rows);
    b.close();
}

#[expect(clippy::too_many_arguments, reason = "the task's parts share the page's view inputs")]
fn shown(
    b: &mut Builder,
    root: &Domain,
    page: &task::Task,
    task: &c::Task,
    words: &Words,
    bindings: &mut Bindings,
    rows: u32,
    times: &mut Times,
) {
    let refused = document_refusal(page, root.client());
    b.open(Role::Slot);
    b.style(look::PAGEBAR);
    if let Some(panel) = root.forge().panel() {
        let label = words.say(Word::Changes, &[]);
        crate::bindings::link(
            b,
            &label,
            bindings.insert(Act::Go { address: Address::Changes { project: panel.subject.project } }),
        );
        b.text(Run::Plain, &label);
        b.close();
    }
    if refused.is_none()
        && let c::Requester::Task(number) = task.requester
    {
        task_link(b, number, words, bindings);
    }
    text(b, Role::Paragraph, &words.say(Word::Task, &[Hole::Number(task.chip.task)]));
    if refused.is_none()
        && let c::ChipExecutor::Job { .. } = task.chip.executor
    {
        text(b, Role::Paragraph, &crate::common::chat::task_row_title(&task.chip, words));
    }
    b.close();
    let panel = temper_client_domain::forge::change::for_task(root.forge().panel(), task.chip.task);
    let change = super::change::shown(panel);
    if let Some(refused) = refused {
        refused_document(b, page, words, refused);
    } else {
        header(b, task, root.pages().me(root.client()), words, bindings, panel);
        if let Some(output) = &page.output {
            super::task_output::main(b, output, words, bindings);
        }
    }
    if let Some(change) = change {
        // Word capacity prices the full pull address and label; Limits::of
        // guarantees at least this text bound for every view preset.
        let text_bound = words.capacity().expect("checked text capacity");
        super::change::toolbar(b, change, words, text_bound, super::serves_pages(root, change.forge()));
    }
    if refused.is_none() {
        controls(b, &task.chip, root, words, bindings, rows);
    }
    crate::choice::composer(b, root, Some(task), words, bindings, times);
    if let Some(change) = change {
        super::change::start(b, change, words, bindings);
    }
    watched_plan(b, root, words, bindings, rows, page.tree, Plan::of(page, task));
    if let Some(change) = change {
        let focused = super::tour_focus::shown(root, words)
            == Some(&temper_client_domain::forge::TourFocus::FailedCheck { task: task.chip.task });
        super::change::finish(b, change, words, focused);
    }
}

pub(crate) fn document_refusal(page: &task::Task, client: &Client) -> Option<TooLarge> {
    client.document(page.document)?.too_large
}

pub(crate) fn refused_document(b: &mut Builder, page: &task::Task, words: &Words, refused: TooLarge) {
    let subject = match page.shape {
        Shape::Tracked => words.say(Word::Goal, &[]),
        Shape::Unknown | Shape::Milestone | Shape::Agent | Shape::HeaderAndPlan => {
            words.say(Word::Task, &[Hole::Number(page.number)])
        }
    };
    too_large::part(b, words, &subject, refused);
}

pub fn reading(b: &mut Builder, page: &task::Task, client: &Client, words: &Words) {
    use task::DocumentRead;
    if let Some(refused) = document_refusal(page, client) {
        refused_document(b, page, words, refused);
        return;
    }
    let said = match page.document_read {
        DocumentRead::Ended { why, .. } => not_read(words, page.number, why),
        DocumentRead::Reading | DocumentRead::Ready => words.say(Word::ReadingTask, &[Hole::Number(page.number)]),
    };
    text(b, Role::Status, &said);
}

pub(super) fn not_read(words: &Words, number: u64, why: task::ReadEnd) -> Box<[u8]> {
    use task::ReadEnd;
    let word = match why {
        ReadEnd::TooLinked { joins } => return words.say(Word::TaskTooLinked, &[Hole::Number(u64::from(joins))]),
        ReadEnd::Unknown => Word::TaskUnknown,
        ReadEnd::NotAllowed => Word::TaskNotAllowed,
        ReadEnd::SignedOut => Word::TaskSignedOut,
        ReadEnd::NotServed => Word::TaskNotServed,
        ReadEnd::Gone => Word::TaskGone,
        ReadEnd::TooLarge => Word::TaskTooLarge,
        ReadEnd::Malformed => Word::TaskMalformed,
        ReadEnd::Busy | ReadEnd::Unreachable | ReadEnd::Limit | ReadEnd::SignIn => {
            return words.say(Word::ReadingTask, &[Hole::Number(number)]);
        }
    };
    words.say(word, &[])
}
/// An offered act by its admission (client/pages/task.md, 4).
pub(crate) fn act(
    b: &mut Builder,
    task: &c::Task,
    kind: c::ActKind,
    word: Word,
    act: Act,
    words: &Words,
    bindings: &mut Bindings,
) {
    let Some(admission) = jig_client::facts::offer(task.acts.as_slice(), kind) else { return };
    match admission {
        c::Admission::Allowed | c::Admission::Bounded { .. } => {
            b.open(Role::Button);
            b.name(&words.say(word, &[]));
            if task.priority.is_some() {
                b.style(look::GOAL_BTN);
                if word != Word::SendAmendment {
                    b.style(look::GOAL_SMALL);
                }
                if kind == c::ActKind::Cancel {
                    b.style(look::GOAL_QUIET);
                }
            }
            b.bind(bindings.insert(act));
            b.close();
        }
        c::Admission::Proposed { to } => {
            text(b, Role::Paragraph, &words.say(word, &[]));
            words.card_text(b, crate::cards::P::ProposeInstead, &[]);
            crate::cards::recipient(b, words, to);
        }
        c::Admission::Refused(refusal) => {
            text(b, Role::Paragraph, &words.say(word, &[]));
            words.refusal(b, refusal, 0);
        }
    }
}
pub(crate) fn outcome(b: &mut Builder, root: &Domain, words: &Words) {
    let Some(page) = root.pages().task() else { return };
    if crate::confirm::showing(root, c::ObjectKey::Task(page.number)) {
        return;
    }
    for (key, kind) in &page.pending {
        if *kind != task::Sending::Amend
            && let Some(pending) = root.client().pending(*key)
        {
            crate::confirm::progress_text(b, words, pending.progress);
        }
    }
    if let Some(outcome) = &page.outcome {
        super::chats::outcome_text(b, words, outcome, 0);
    }
}
fn amendment_outcome(b: &mut Builder, root: &Domain, words: &Words, bindings: &mut Bindings) {
    let Some(page) = root.pages().task() else { return };
    let Some(open) = &page.amending else { return };
    for (key, kind) in &page.pending {
        if *kind == task::Sending::Amend
            && let Some(pending) = root.client().pending(*key)
        {
            crate::confirm::progress_text(b, words, pending.progress);
        }
    }
    if let Some(outcome) = &open.outcome {
        super::chats::outcome_text(b, words, outcome, 0);
        if let jig_client::Outcome::Answered(jig_client::Answered::Jig(c::Answer::Refused {
            refusal: c::Refusal::Moved { .. },
            ..
        })) = outcome
        {
            button(b, Word::LookAgain, Act::AmendAgain, words, bindings, page.shape == Shape::Tracked);
        }
    }
}

fn button(b: &mut Builder, word: Word, act: Act, words: &Words, bindings: &mut Bindings, goal: bool) {
    b.open(Role::Button);
    b.name(&words.say(word, &[]));
    if goal {
        b.style(look::GOAL_BTN);
    }
    b.bind(bindings.insert(act));
    b.close();
}
/// The page's two amendment controls (client/pages/task.md, 4).
pub(crate) fn amendment(b: &mut Builder, root: &Domain, words: &Words, bindings: &mut Bindings) {
    let Some(page) = root.pages().task() else { return };
    let Some(open) = &page.amending else { return };
    let Some(task) = page.document(root.client()) else { return };
    b.open(Role::Region);
    let goal = page.shape == Shape::Tracked;
    b.style(if goal { look::GOAL_FIELD } else { look::TASK_AMEND });
    let title = words.say(Word::AmendTask, &[Hole::Number(page.number)]);
    b.name(&title);
    text(b, Role::Heading { level: 2 }, &title);
    if open.done {
        amendment_outcome(b, root, words, bindings);
        b.close();
        return;
    }
    if open.cut {
        text(b, Role::Paragraph, &words.say(Word::SpecTooLong, &[]));
    } else {
        // The text area's name is its label too, drawn where a person sees it.
        text(b, Role::Paragraph, &words.say(Word::Specification, &[]));
        b.open(Role::TextArea);
        if goal {
            b.style(look::GOAL_TEXT);
        }
        b.name(&words.say(Word::Specification, &[]));
        b.value(&open.words, 0);
        b.bind(bindings.insert(Act::AmendWords { words: Box::default() }));
        b.close();
    }
    if let Some(tracking) = open.tracking {
        b.open(Role::Check);
        b.name(&words.say(Word::Tracked, &[]));
        b.bind(bindings.insert(Act::AmendTracked));
        if let c::Tracking::Tracked { .. } = tracking {
            b.state(skein_ui::State::Pressed);
        }
        b.close();
        b.open(Role::TextField);
        if goal {
            b.style(look::GOAL_TEXT);
        }
        b.name(&words.say(Word::AmendPriority, &[]));
        let priority = match tracking {
            c::Tracking::Tracked { priority } => priority,
            c::Tracking::Untracked => 0,
        };
        b.value(skein_lib::Decimal::of(u64::from(priority)).as_bytes(), 0);
        b.bind(bindings.insert(Act::AmendPriority { priority }));
        if tracking == c::Tracking::Untracked {
            b.state(skein_ui::State::Disabled);
        }
        b.close();
    }
    if open.no_change {
        text(b, Role::Status, &words.say(Word::NoChange, &[]));
    }
    if open.draft.moved(task) {
        text(b, Role::Status, &words.say(Word::TaskChanged, &[]));
    } else {
        act(b, task, c::ActKind::Amend, Word::SendAmendment, Act::SendAmendment, words, bindings);
    }
    button(b, Word::Discard, Act::DiscardAmendment, words, bindings, goal);
    amendment_outcome(b, root, words, bindings);
    b.close();
}
pub fn header(
    b: &mut Builder,
    task: &c::Task,
    me: Option<&c::Me>,
    words: &Words,
    bindings: &mut Bindings,
    panel: Option<&temper_client_domain::forge::panel::Panel>,
) {
    let panel = temper_client_domain::forge::change::for_task(panel, task.chip.task);
    let change = super::change::shown(panel);
    region(b, Word::TaskHeader, words);
    b.style(look::TASK_HEADING);
    b.open(Role::Slot);
    b.style(look::META);
    if change.is_some() {
        b.open(Role::Paragraph);
        b.style(look::CHANGE_TAG);
        b.text(
            Run::Plain,
            &super::change::say(
                words,
                temper_client_domain::forge::words::ChangeWord::Tag,
                &[Hole::Number(task.chip.task)],
            ),
        );
        b.close();
    } else {
        b.open(Role::Slot);
        text(b, Role::Paragraph, &words.say(Word::Task, &[Hole::Number(task.chip.task)]));
        executor(b, &task.chip.executor, words);
        b.close();
    }
    let project = match super::project_name(me, task.project) {
        Some(name) => name,
        None => words.say(Word::Project, &[Hole::Number(u64::from(task.project))]),
    };
    text(b, Role::Paragraph, &project);
    if let Some(panel) = panel {
        super::change::unavailable(b, words, panel);
    } else if let Some(part) = &task.chip.details.details.procedure {
        crate::forge::owner_part(b, part, words);
    }
    if let c::ChipExecutor::Procedure { .. } = task.chip.executor
        && let Some(goal) = task.goal
        && goal != task.chip.task
    {
        b.open(Role::Slot);
        text(b, Role::Paragraph, &words.say(Word::Goal, &[]));
        task_link(b, goal, words, bindings);
        b.close();
    }
    b.close();
    match task.chip.executor {
        c::ChipExecutor::Job { .. } => {
            text(b, Role::Heading { level: 1 }, &crate::common::chat::task_row_title(&task.chip, words));
        }
        c::ChipExecutor::Agent { .. }
        | c::ChipExecutor::Procedure { .. }
        | c::ChipExecutor::Party { .. }
        | c::ChipExecutor::Role { .. } => {
            text(b, Role::Heading { level: 1 }, task.chip.title.bytes());
        }
    }
    b.open(Role::Slot);
    b.style(look::META);
    state(b, task::header_state(task, me), words);
    requester(b, task.requester, me, words);
    b.close();
    if let Some(change) = change {
        super::change::pull(b, change, words);
    }
    b.close();
}

pub(crate) fn executor(b: &mut Builder, executor: &c::ChipExecutor, words: &Words) {
    let word = match executor {
        c::ChipExecutor::Job { kind } => {
            return text(b, Role::Paragraph, &words.say(Word::Job, &[Hole::Number(u64::from(*kind))]));
        }
        c::ChipExecutor::Agent { .. } => Word::Agent,
        c::ChipExecutor::Procedure { .. } => Word::Procedure,
        c::ChipExecutor::Party { .. } | c::ChipExecutor::Role { .. } => Word::PersonTask,
    };
    text(b, Role::Paragraph, &words.say(word, &[]));
}
pub(crate) fn requester(b: &mut Builder, by: c::Requester, me: Option<&c::Me>, words: &Words) {
    let (word, number) = match by {
        c::Requester::Person(number) => {
            if let Some(me) = me
                && me.party.number == number
            {
                text(b, Role::Paragraph, &words.say(Word::AskedBy, &[Hole::Name(copy_of(me.party.name.bytes()))]));
                return;
            }
            (Word::AskedByPerson, number)
        }
        c::Requester::Task(number) => (Word::AskedByTask, number),
        c::Requester::Deployment { project } => (Word::AskedByDeployment, u64::from(project)),
    };
    text(b, Role::Paragraph, &words.say(word, &[Hole::Number(number)]));
}
pub(crate) fn state(b: &mut Builder, state: State, words: &Words) {
    let (name, token) = match state {
        State::Paused => (words.say(Word::ChatPaused, &[]), look::STATUS_QUIET),
        State::Phase(phase) => (phase_word(phase, words), phase_token(phase)),
        State::WaitingFor(number) => (words.say(Word::WaitingForTask, &[Hole::Number(number)]), look::STATUS_WAITING),
        State::WaitingForTasks { count, more } => (
            words.say(
                if more { Word::WaitingForMoreTasks } else { Word::WaitingForTasks },
                &[Hole::Number(u64::from(count))],
            ),
            look::STATUS_WAITING,
        ),
        State::WaitingForHoldings => (words.say(Word::WaitingForHoldings, &[]), look::STATUS_WAITING),
        State::WaitingForDelegates(count) => {
            (words.say(Word::WaitingForDelegates, &[Hole::Number(u64::from(count))]), look::STATUS_WAITING)
        }
        State::WaitingForYou => (words.say(Word::WaitingForYou, &[]), look::STATUS_WAITING),
        State::WaitingForParty(whom) => {
            let (word, number) = match whom {
                c::Whom::Person(person) => (Word::WaitingForPerson, person),
                c::Whom::Role { role, .. } => (Word::WaitingForRole, u64::from(role)),
            };
            (words.say(word, &[Hole::Number(number)]), look::STATUS_WAITING)
        }
        State::WaitingForQuestion(number) => {
            (words.say(Word::WaitingForQuestion, &[Hole::Number(number)]), look::STATUS_WAITING)
        }
        State::WaitingForNews => (words.say(Word::WaitingForNews, &[]), look::STATUS_WAITING),
        State::Running => (words.say(Word::Running, &[]), look::STATUS_ACTIVE),
        State::Writing => (words.say(Word::Writing, &[]), look::STATUS_ACTIVE),
        State::Tool(tool) => {
            let tool = if skein_lib::bytes::is_utf8(&tool) { tool } else { skein_lib::bytes::utf8_replaced(&tool) };
            let shown = skein_lib::bytes::utf8_prefix(&tool, skein_lib::usize_of(words.name_bytes));
            (words.say(Word::RunningTool, &[Hole::Name(copy_of(shown))]), look::STATUS_ACTIVE)
        }
        State::Ended(status) => {
            let phase = match status {
                c::TaskStatus::Done => c::Phase::Done,
                c::TaskStatus::Failed => c::Phase::Failed,
                c::TaskStatus::Cancelled => c::Phase::Cancelled,
            };
            (words.say_word(jig_client::words::Word::Phase(phase), &[]), phase_token(phase))
        }
    };
    b.open(Role::Status);
    b.style(token);
    b.name(&name);
    b.text(Run::Plain, &name);
    b.close();
}
// jig's word for a live phase in lower case (5.8); an ended one keeps 5.7's.
fn phase_word(phase: c::Phase, words: &Words) -> Box<[u8]> {
    let word = match phase {
        c::Phase::Waiting => Word::PhaseWaiting,
        c::Phase::Idle => Word::PhaseIdle,
        c::Phase::Due => Word::PhaseDue,
        c::Phase::Preparing => Word::PhasePreparing,
        c::Phase::Claimed => Word::PhaseClaimed,
        c::Phase::Running => Word::Running,
        c::Phase::Active => Word::PhaseActive,
        c::Phase::BackingOff => Word::PhaseRetrying,
        c::Phase::Closing => Word::PhaseClosing,
        c::Phase::Held => Word::PhaseHeld,
        c::Phase::Ended | c::Phase::Done | c::Phase::Failed | c::Phase::Cancelled => {
            return words.say_word(jig_client::words::Word::Phase(phase), &[]);
        }
    };
    words.say(word, &[])
}
fn phase_token(phase: c::Phase) -> skein_ui::Style {
    match phase {
        c::Phase::Due | c::Phase::Preparing | c::Phase::Claimed | c::Phase::Running | c::Phase::Active => {
            look::STATUS_ACTIVE
        }
        c::Phase::Done => look::STATUS_DONE,
        c::Phase::Held | c::Phase::Failed => look::STATUS_HELD,
        c::Phase::BackingOff => look::STATUS_RETRYING,
        c::Phase::Waiting | c::Phase::Idle => look::STATUS_WAITING,
        c::Phase::Closing | c::Phase::Ended | c::Phase::Cancelled => look::STATUS_QUIET,
    }
}
pub(crate) fn result(b: &mut Builder, task: &c::Task, words: &Words, style: skein_ui::Style) {
    let facts = delegation::facts(task);
    match facts.state {
        ResultState::Running | ResultState::Held => return,
        ResultState::Done
        | ResultState::Landed
        | ResultState::Cleared
        | ResultState::Uncleared
        | ResultState::Failed
        | ResultState::Cancelled
        | ResultState::Ended => {}
    }
    region(b, Word::GoalResult, words);
    b.style(style);
    result_body(b, facts, words);
    b.close();
}

pub(super) fn result_body(b: &mut Builder, facts: delegation::Facts<'_>, words: &Words) {
    crate::cards::delegation::status(b, facts.state, words);
    if let Some(said) = facts.said {
        crate::cards::delegation::said(b, said, words);
    }
}
fn chip(b: &mut Builder, chip: &c::Chip, words: &Words, bindings: &mut Bindings, budgets: c::Budgets) {
    b.open(Role::TreeItem);
    b.name(&words.say(Word::Task, &[Hole::Number(chip.task)]));
    b.open(Role::Slot);
    b.style(look::PLAN_ROW);
    b.open(Role::Slot);
    task_link(b, chip.task, words, bindings);
    let title = crate::common::chat::task_row_title(chip, words);
    text(b, Role::Paragraph, &title);
    b.close();
    executor(b, &chip.executor, words);
    state(b, task::row_state(chip), words);
    if budgets == c::Budgets::On {
        let c::ChipPhaseFacts { details, .. } = chip.details.as_ref();
        b.open(Role::Paragraph);
        b.style(look::PLAN_SPEND);
        let name = words.say(Word::RowSpent, &[Hole::Number(details.budget.numbers.spent)]);
        b.name(&name);
        b.text(Run::Plain, &name);
        b.close();
    }
    if let Some(part) = &chip.details.details.procedure {
        crate::forge::owner_part(b, part, words);
    }
    b.close();
}
pub(crate) fn task_link(b: &mut Builder, task: u64, words: &Words, bindings: &mut Bindings) {
    let name = words.say(Word::Task, &[Hole::Number(task)]);
    crate::bindings::link(b, &name, bindings.insert(Act::Go { address: Address::Task { task } }));
    b.text(Run::Plain, &name);
    b.close();
}
/// The last link on a held job's card (temper/docs/design/client/pages/task-output.md, 6).
pub(super) fn held_output_link(b: &mut Builder, chip: &c::Chip, words: &Words, bindings: &mut Bindings) {
    if chip.phase == c::Phase::Held
        && let c::ChipExecutor::Job { .. } = chip.executor
    {
        super::ask::link(b, bindings, &words.say(Word::ItsOutput, &[]), Address::Task { task: chip.task });
    }
}

fn parent(b: &mut Builder, stack: &mut List<u64>, parent: Option<u64>) {
    let mut keep = 0;
    for (index, number) in stack.as_slice().iter().enumerate() {
        if Some(*number) == parent {
            keep = index.checked_add(1).expect("tree stack fits");
        }
    }
    for _ in keep..stack.as_slice().len() {
        b.close();
    }
    stack.truncate(u32::try_from(keep).expect("tree stack fits"));
}
/// client/pages/goal.md, 2: keep each live root's delegates under it, in supplied
/// sibling order. Task lookup is O(log n); linking and the explicit walk are O(n).
fn tree_order(root: u64, rows: &[(u64, Option<u64>)]) -> List<u32> {
    let bound = u32::try_from(rows.len()).expect("tree rows fit");
    // `bound` is outside the window, and serves as the absent link.
    let mut index = List::with_capacity(bound);
    let mut links = List::with_capacity(bound);
    let mut order = List::with_capacity(bound);
    for (at, (task, _)) in rows.iter().enumerate() {
        let at = u32::try_from(at).expect("tree index fits");
        index.push((*task, at)).expect("tree index fits");
        links.push((bound, bound)).expect("tree links fit");
        if *task == root {
            // Legacy deliveries include the undrawn root and its folds.
            order.push(at).expect("tree order fits");
        }
    }
    let mut index = index.into_boxed();
    index.sort_unstable();
    let mut first = bound;
    // Prepending in reverse preserves the window's order at every parent.
    for (at, (task, parent)) in rows.iter().enumerate().rev() {
        if *task == root {
            continue;
        }
        let at = u32::try_from(at).expect("tree index fits");
        let mut parent_index = bound;
        if let Some(parent) = parent
            && *parent != root
        {
            let mut low = 0;
            let mut high = index.len();
            // Each step halves the index, as in EndedRows::mark.
            for _ in 0..usize::BITS {
                if low == high {
                    break;
                }
                let half = high.checked_sub(low).expect("ordered search bounds") / 2;
                let middle = low.checked_add(half).expect("tree index fits");
                let (number, position) = index.get(middle).expect("search index in tree");
                match number.cmp(parent) {
                    core::cmp::Ordering::Less => low = middle.checked_add(1).expect("tree index fits"),
                    core::cmp::Ordering::Greater => high = middle,
                    core::cmp::Ordering::Equal => {
                        parent_index = *position;
                        break;
                    }
                }
            }
        }
        let next = if parent_index == bound {
            core::mem::replace(&mut first, at)
        } else {
            let parent = links.get_mut(parent_index).expect("parent in tree");
            core::mem::replace(&mut parent.0, at)
        };
        links.get_mut(at).expect("row in tree").1 = next;
    }
    let mut stack = List::with_capacity(bound);
    if first != bound {
        stack.push(first).expect("tree walk fits");
    }
    // Each row is visited once; a sibling is deferred while its subtree is drawn.
    for _ in 0..bound {
        let Some(at) = stack.last().copied() else { break };
        stack.truncate(stack.len().checked_sub(1).expect("nonempty tree stack"));
        order.push(at).expect("tree order fits");
        let (child, sibling) = *links.get(at).expect("row in tree");
        if sibling != bound {
            stack.push(sibling).expect("tree walk fits");
        }
        if child != bound {
            stack.push(child).expect("tree walk fits");
        }
    }
    order
}
fn folded(b: &mut Builder, counts: &[(c::Phase, u32)], held_below: u32, words: &Words) -> bool {
    let mut shown = false;
    for (phase, count) in counts {
        if *count != 0 {
            shown = true;
            text(
                b,
                Role::Paragraph,
                &words.say(
                    Word::Folded,
                    &[
                        Hole::Number(u64::from(*count)),
                        Hole::Name(words.say_word(jig_client::words::Word::Phase(*phase), &[])),
                    ],
                ),
            );
        }
    }
    if held_below != 0 {
        text(b, Role::Status, &words.say(Word::HeldBelow, &[Hole::Number(u64::from(held_below))]));
        shown = true;
    }
    shown
}
#[derive(Debug)]
pub struct Plan<'a> {
    pub word: Word,
    pub ended: Option<(&'a c::TaskPage, bool)>,
}
impl<'a> Plan<'a> {
    fn of(page: &'a task::Task, task: &c::Task) -> Self {
        let word = match task.chip.executor {
            c::ChipExecutor::Procedure { .. } => Word::ItsTasks,
            c::ChipExecutor::Job { .. }
            | c::ChipExecutor::Agent { .. }
            | c::ChipExecutor::Party { .. }
            | c::ChipExecutor::Role { .. } => Word::Plan,
        };
        let ended = match &page.ended {
            Some(task::Ended { page: Some(page), .. }) => Some((
                page.as_ref(),
                match task.chip.phase {
                    c::Phase::Ended | c::Phase::Done | c::Phase::Failed | c::Phase::Cancelled => true,
                    c::Phase::Waiting
                    | c::Phase::Idle
                    | c::Phase::Due
                    | c::Phase::Preparing
                    | c::Phase::Claimed
                    | c::Phase::Running
                    | c::Phase::Active
                    | c::Phase::BackingOff
                    | c::Phase::Closing
                    | c::Phase::Held => false,
                },
            )),
            Some(_) | None => None,
        };
        Self { word, ended }
    }
    fn heading(&self, b: &mut Builder, words: &Words) {
        region(b, self.word, words);
        b.style(look::TASK_CARD);
    }
}
fn owner_plan_row(b: &mut Builder, row: &c::TreeRow, root: &Domain, words: &Words, bindings: &mut Bindings, rows: u32) {
    chip(b, &row.chip, words, bindings, super::budgets(root.pages().me(root.client())));
    let facts = {
        let c::ChipPhaseFacts { details, .. } = row.chip.details.as_ref();
        details.dependencies.as_slice()
    };
    dependencies(b, row.chip.task, &row.dependencies, facts, row.cut, root.pages().me(root.client()), words, bindings);
    controls(b, &row.chip, root, words, bindings, rows);
}
pub(crate) fn watched_plan(
    b: &mut Builder,
    root: &Domain,
    words: &Words,
    bindings: &mut Bindings,
    rows: u32,
    handle: jig_client::Handle,
    part: Plan<'_>,
) {
    let (tree, refused) = match root.client().document(handle) {
        Some(document) => {
            let tree = match document.latest {
                Some(Latest::Jig(tree)) if document.too_large.is_none() => Some(tree),
                Some(_) | None => None,
            };
            (tree, document.too_large)
        }
        None => (None, None),
    };
    if tree.is_some() || part.ended.is_some() || refused.is_some() {
        plan_with_refusal(b, tree, root, words, bindings, rows, (part, refused));
    }
}

pub fn plan(
    b: &mut Builder,
    tree: Option<&c::Delivery>,
    root: &Domain,
    words: &Words,
    bindings: &mut Bindings,
    rows: u32,
    part: Plan<'_>,
) {
    plan_with_refusal(b, tree, root, words, bindings, rows, (part, None));
}

pub(super) fn plan_with_refusal(
    b: &mut Builder,
    tree: Option<&c::Delivery>,
    root: &Domain,
    words: &Words,
    bindings: &mut Bindings,
    rows: u32,
    (part, refused): (Plan<'_>, Option<TooLarge>),
) {
    part.heading(b, words);
    let Plan { word, ended } = part;
    if let Some(refused) = refused {
        too_large::part(b, words, &words.say(word, &[]), refused);
        if ended.is_none() {
            b.close();
            return;
        }
    }
    let mut ended_rows = EndedRows::new(ended, tree);
    b.open(Role::Tree);
    b.style(look::PLAN);
    b.name(&words.say(word, &[]));
    let mut has_tree_content = false;
    match tree {
        Some(c::Delivery::Tree(tree)) => {
            has_tree_content = !tree.rows.is_empty();
            let mut stack = List::with_capacity(tree.rows.len());
            has_tree_content |= owner_folds(b, tree, tree.root.task, words);
            let mut rows_by_parent = List::with_capacity(tree.rows.len());
            for row in &tree.rows {
                rows_by_parent.push((row.chip.task, Some(row.parent))).expect("tree rows fit");
            }
            let order = tree_order(tree.root.task, rows_by_parent.as_slice());
            for index in &order {
                let row = tree.rows.get(*index).expect("ordered tree row");
                if row.parent == tree.root.task && ended_rows.precedes(row.chip.task) {
                    parent(b, &mut stack, None);
                    has_tree_content |= ended_rows.before(b, Some(row.chip.task), root, words, bindings, rows);
                }
                parent(b, &mut stack, Some(row.parent));
                owner_plan_row(b, row, root, words, bindings, rows);
                stack.push(row.chip.task).expect("tree stack fits");
                has_tree_content |= owner_folds(b, tree, row.chip.task, words);
            }
            parent(b, &mut stack, None);
            has_tree_content |= folded(b, &[], tree.held_below, words);
        }

        Some(
            c::Delivery::Settings(_)
            | c::Delivery::Project(_)
            | c::Delivery::Me(_)
            | c::Delivery::Task(_)
            | c::Delivery::Proposal(_)
            | c::Delivery::Chips(_)
            | c::Delivery::Inbox(_)
            | c::Delivery::Tasks(_)
            | c::Delivery::RunState(_)
            | c::Delivery::Run(_)
            | c::Delivery::Deployment(_)
            | c::Delivery::Terminal(_)
            | c::Delivery::Summary(_)
            | c::Delivery::Accounts(_),
        )
        | None => {}
    }
    has_tree_content |= ended_rows.before(b, None, root, words, bindings, rows);
    b.close();
    if !has_tree_content && refused.is_none() {
        let word = match ended {
            None => Word::NoLiveTasks,
            Some((_, true)) => Word::ItsTasksNone,
            Some((_, false)) => Word::ItsTasksNoneYet,
        };
        text(b, Role::Paragraph, &words.say(word, &[]));
    }
    if ended_rows.more {
        text(b, Role::Paragraph, &words.say(Word::ItsTasksMoreEnded, &[]));
    }
    b.close();
}
/// One cursor through the number-ordered page, with tree matches marked first.
/// Marking before drawing also handles legacy trees whose roots arrive out of order.
struct EndedRows<'a> {
    lines: &'a [c::TaskLine],
    shown: List<bool>,
    next: usize,
    more: bool,
}
impl<'a> EndedRows<'a> {
    fn new(ended: Option<(&'a c::TaskPage, bool)>, tree: Option<&c::Delivery>) -> Self {
        let (lines, more) = match ended {
            Some((c::TaskPage { ended: c::EndedGroup::Rows { rows, after, cut }, .. }, _)) => {
                (rows.as_slice(), after.is_some() || *cut)
            }
            Some((c::TaskPage { ended: c::EndedGroup::None, .. }, _)) | None => (&[][..], false),
        };
        let mut result =
            Self { lines, shown: List::with_capacity(u32::try_from(lines.len()).expect("page fits")), next: 0, more };
        for _ in lines {
            result.shown.push(false).expect("page matches fit");
        }
        match tree {
            Some(c::Delivery::Tree(tree)) => {
                for row in &tree.rows {
                    result.mark(row.chip.task);
                }
            }

            Some(
                c::Delivery::Settings(_)
                | c::Delivery::Project(_)
                | c::Delivery::Me(_)
                | c::Delivery::Task(_)
                | c::Delivery::Proposal(_)
                | c::Delivery::Chips(_)
                | c::Delivery::Inbox(_)
                | c::Delivery::Tasks(_)
                | c::Delivery::RunState(_)
                | c::Delivery::Run(_)
                | c::Delivery::Deployment(_)
                | c::Delivery::Terminal(_)
                | c::Delivery::Summary(_)
                | c::Delivery::Accounts(_),
            )
            | None => {}
        }
        result
    }
    fn mark(&mut self, number: u64) {
        let mut low = 0;
        let mut high = self.lines.len();
        // Each step halves the page; even the largest slice fits in usize::BITS steps.
        for _ in 0..usize::BITS {
            if low == high {
                break;
            }
            let half = high.checked_sub(low).expect("ordered search bounds") / 2;
            let middle = low.checked_add(half).expect("page index fits");
            match self.lines.get(middle).expect("search index in page").chip.task.cmp(&number) {
                core::cmp::Ordering::Less => low = middle.checked_add(1).expect("page index fits"),
                core::cmp::Ordering::Greater => high = middle,
                core::cmp::Ordering::Equal => {
                    *self.shown.get_mut(u32::try_from(middle).expect("page index fits")).expect("page match") = true;
                    break;
                }
            }
        }
    }
    fn precedes(&self, number: u64) -> bool {
        match self.lines.get(self.next) {
            Some(line) => line.chip.task < number,
            None => false,
        }
    }
    fn before(
        &mut self,
        b: &mut Builder,
        number: Option<u64>,
        root: &Domain,
        words: &Words,
        bindings: &mut Bindings,
        rows: u32,
    ) -> bool {
        let mut drew = false;
        for index in self.next..self.lines.len() {
            let line = self.lines.get(index).expect("page index");
            if let Some(number) = number
                && line.chip.task >= number
            {
                break;
            }
            self.next = index.checked_add(1).expect("page index fits");
            if !self.shown.as_slice().get(index).expect("page match index") {
                chip(b, &line.chip, words, bindings, super::budgets(root.pages().me(root.client())));
                b.style(look::PLAN_DONE);
                controls(b, &line.chip, root, words, bindings, rows);
                b.close();
                drew = true;
            }
        }
        drew
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "the supplied dependency line and its facts share the viewer and rendering context"
)]
pub(crate) fn dependencies(
    b: &mut Builder,
    task: u64,
    links: &List<c::TaskLink>,
    facts: &[c::Dependency],
    cut: bool,
    me: Option<&c::Me>,
    words: &Words,
    bindings: &mut Bindings,
) {
    if links.is_empty() && !cut {
        return;
    }
    b.open(Role::List);
    b.name(&words.say(Word::Dependencies, &[Hole::Number(task)]));
    b.style(look::DEPENDENCIES);
    for link in links {
        b.open(Role::Item);
        b.key(super::inbox::card_key(c::ObjectKey::Task(link.number())));
        task_link(b, link.number(), words, bindings);
        if let Some(value) = task::link_state(link) {
            state(b, value, words);
        }
        for fact in facts {
            if fact.number == link.number() {
                dependency_mark(b, task, fact, me, words);
                break;
            }
        }
        b.close();
    }
    if cut {
        b.open(Role::Item);
        text(b, Role::Paragraph, &words.say(Word::DependenciesCut, &[]));
        b.close();
    }
    b.close();
}
fn dependency_mark(b: &mut Builder, task: u64, fact: &c::Dependency, me: Option<&c::Me>, words: &Words) {
    let Some(added) = fact.added else { return };
    let name = match added.by {
        c::Requester::Person(number) => {
            if let Some(me) = me
                && me.party.number == number
            {
                words.say(Word::DependencyAddedByYou, &[])
            } else {
                words.say(Word::DependencyAddedByPerson, &[Hole::Number(number)])
            }
        }
        c::Requester::Task(number) => words.say(Word::DependencyAddedByTask, &[Hole::Number(number)]),
        c::Requester::Deployment { .. } => words.say(Word::DependencyAddedByDeployment, &[]),
    };
    let name =
        if fact.keeps { words.say(Word::DependencyKeeps, &[Hole::Name(name), Hole::Number(task)]) } else { name };
    text(b, Role::Paragraph, &name);
}
pub(crate) fn controls(
    b: &mut Builder,
    chip: &c::Chip,
    root: &Domain,
    words: &Words,
    bindings: &mut Bindings,
    rows: u32,
) {
    if let Some(page) = root.pages().task() {
        for card in &page.cards {
            if card.object == c::ObjectKey::Task(chip.task) && (chip.phase == c::Phase::Held || card.key.is_some()) {
                b.open(Role::List);
                b.style(look::PLAN_HOLD);
                b.open(Role::Item);
                b.key(super::inbox::card_key(c::ObjectKey::Escalation(chip.task)));
                crate::confirm::card(b, root, card, words, bindings, rows);
                if chip.task != page.number {
                    held_output_link(b, chip, words, bindings);
                }
                b.close();
                b.close();
            }
        }
    }
}
fn owner_folds(b: &mut Builder, tree: &c::Tree, parent: u64, words: &Words) -> bool {
    use jig_client::contract::Phase as P;
    let mut shown = false;
    for fold in &tree.folded {
        if fold.parent == parent {
            let f = fold.phases;
            shown |= folded(
                b,
                &[
                    (P::Waiting, f.waiting),
                    (P::Idle, f.idle),
                    (P::Due, f.starting),
                    (P::Running, f.running),
                    (P::BackingOff, f.backing_off),
                    (P::Closing, f.closing),
                    (P::Held, f.held),
                    (P::Done, f.done),
                    (P::Failed, f.failed),
                    (P::Cancelled, f.cancelled),
                ],
                fold.held_below,
                words,
            );
        }
    }
    shown
}

fn text_node(b: &mut Builder, value: &[u8]) {
    skein_ui::markdown::read(value, 3, b);
}
pub(crate) fn owner_activity(b: &mut Builder, event: &c::Activity, words: &Words, root: Option<&Domain>) {
    match event {
        c::Activity::Words { words, .. } => text_node(b, words.bytes()),
        c::Activity::Heard(word) | c::Activity::Notified { word, .. } => text_node(b, word.words.bytes()),
        c::Activity::RunBegan { attempt, fresh, .. } => {
            let word = match fresh {
                None => Word::RunBegan,
                Some(c::RunFresh::Moved) => Word::RunBeganMoved,
                Some(c::RunFresh::Closed) => Word::RunBeganClosed,
                Some(c::RunFresh::Cut) => Word::RunBeganCut,
                Some(c::RunFresh::Limit) => Word::RunBeganLimit,
                Some(c::RunFresh::Session) => Word::RunBeganSession,
            };
            words.text(b, word, &[Hole::Number(*attempt)]);
        }
        c::Activity::RunEnded { attempt, end, bound, cut, .. } => {
            let line = run_ended(*attempt, end, *bound, words, root);
            if parked_or_failed(end) && !cut.is_empty() {
                b.text(Run::Plain, &concat(&[&line, &cut_short(words, Cut::read(cut))]));
            } else {
                b.text(Run::Plain, &line);
            }
        }
        c::Activity::Decided { llm: Some(choice), .. } => model_decision(b, choice, words, None),
        c::Activity::Decided { llm: None, .. } => words.text(b, Word::DecisionMade, &[]),
        c::Activity::Turn { .. } => words.text(b, Word::UnreadTurn, &[]),
        c::Activity::NowWritten { line, .. } => {
            let headline = temper_client_domain::pages::calls::first_line(line.bytes());
            let row = concat(&[&words.say(Word::NowWritten, &[]), headline]);
            let line = crate::common::chat::cut_title(&row, 80, false);
            b.open(Role::Paragraph);
            b.style(look::ROLE_STATUS_UPDATE);
            b.text(Run::Plain, &line);
            b.close();
        }
        c::Activity::TalkOpened { party } => words.text(b, Word::TalkOpened, &[Hole::Number(*party)]),
        c::Activity::TalkEnded { lapsed, .. } => {
            words.text(b, if *lapsed { Word::TalkLapsed } else { Word::TalkEnded }, &[]);
        }
        c::Activity::SessionEnded { attempt, end: c::SessionEnd::Talk } => {
            words.text(b, Word::SessionTalk, &[Hole::Number(*attempt)]);
        }
        c::Activity::SessionEnded { attempt, end: c::SessionEnd::Left } => {
            words.text(b, Word::SessionLeft, &[Hole::Number(*attempt)]);
        }
        c::Activity::Stood { .. }
        | c::Activity::SessionEnded {
            end:
                c::SessionEnd::Quiet
                | c::SessionEnd::Bound
                | c::SessionEnd::Unoffered
                | c::SessionEnd::Fresh
                | c::SessionEnd::Closed
                | c::SessionEnd::Rules,
            ..
        }
        | c::Activity::Kept { .. } => {
            words.text(b, Word::DependencyParked, &[]);
        }
        c::Activity::Milestone { position } => words.text(b, Word::Milestone, &[Hole::Number(*position)]),
    }
}

pub(crate) fn model_decision(
    b: &mut Builder,
    choice: &c::LlmChoice,
    words: &Words,
    model_context: Option<(&Domain, u32)>,
) {
    let (root, project) = match model_context {
        Some((root, project)) => (Some(root), Some(project)),
        None => (None, None),
    };
    let line = crate::choice::decision::line(root, project, choice, words);
    b.open(Role::Paragraph);
    b.style(look::META);
    b.text(Run::Plain, &line);
    b.close();
}

fn run_ended(
    attempt: u64,
    end: &c::RunEnd,
    bound: Option<c::RunBound>,
    words: &Words,
    root: Option<&Domain>,
) -> Box<[u8]> {
    let (word, detail): (Word, Option<&[u8]>) = match end {
        c::RunEnd::Suspended { worker, why } => {
            let word = match why {
                c::SuspendWhy::Stopped => Word::RunSuspendedStopped,
                c::SuspendWhy::Restarted => Word::RunSuspendedRestarted,
            };
            return words
                .say(word, &[Hole::Number(attempt), Hole::Name(crate::choice::run_worker(root, words, *worker))]);
        }
        c::RunEnd::Failed { invalid_reason: Some(reason), unreadable, .. } => match reason {
            c::InvalidReason::Form => (Word::RunEndedInvalid, Some(b"form")),
            c::InvalidReason::Verdict => (Word::RunEndedInvalid, Some(b"verdict")),
            c::InvalidReason::Words => (Word::RunEndedInvalid, Some(b"words")),
            c::InvalidReason::Change => (Word::RunEndedInvalid, Some(b"change")),
            c::InvalidReason::Followups => (Word::RunEndedInvalid, Some(b"followups")),
            c::InvalidReason::UnreadableResult => match unreadable {
                Some(why) => (Word::RunEndedUnreadableWhy, Some(why.as_bytes())),
                None => (Word::RunEndedUnreadable, None),
            },
        },
        c::RunEnd::Parked | c::RunEnd::Failed { invalid_reason: None, .. } if bound.is_some() => {
            let Some(bound) = bound else { unreachable!("bound guard") };
            return match limit_label(words, bound) {
                Some(label) => words.say(Word::RunPausedAt, &[Hole::Number(attempt), Hole::Name(label)]),
                None => words.say(Word::RunBudgetSpent, &[Hole::Number(attempt)]),
            };
        }
        c::RunEnd::Parked => (Word::RunParked, None),
        c::RunEnd::Finished => (Word::RunEnded, None),
        c::RunEnd::Cancelled => (Word::RunCancelled, None),
        c::RunEnd::Refused => (Word::RunRefused, None),
        c::RunEnd::Failed { invalid_reason: None, class: c::HoldFailure::Lost, .. } => (Word::RunLost, None),
        c::RunEnd::Failed { invalid_reason: None, .. } => (Word::RunFailed, None),
    };
    match detail {
        Some(detail) => words.say(word, &[Hole::Number(attempt), Hole::Name(copy_of(detail))]),
        None => words.say(word, &[Hole::Number(attempt)]),
    }
}

fn cut_short(words: &Words, cut: Cut) -> Box<[u8]> {
    match cut {
        Cut::None => Box::default(),
        Cut::Named { description, more: 0 } => words.say(Word::RunCutNamed, &[Hole::Name(description)]),
        Cut::Named { description, more } => words.say(Word::RunCutMore, &[Hole::Name(description), Hole::Number(more)]),
        Cut::Unnamed { .. } => words.say(Word::RunCutUnnamed, &[]),
    }
}
