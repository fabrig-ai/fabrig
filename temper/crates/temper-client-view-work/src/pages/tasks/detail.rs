//! The selected task's facts and transcript (temper/docs/design/client/pages/tasks.md, 3).
use super::{Census, button, facts, key, question, text, transcript};
use crate::{
    accounts::words::join,
    bindings::{self, Bindings},
    forge_sign_in::Forges,
    look,
    words::{Shell, TimeForm, Times, Word, Words},
};
use alloc::boxed::Box;
use jig_client::{
    contract as c,
    thread::{Thread, window::End},
};
use skein_lib::{Decimal, Duration, Wall};
use skein_ui::{Builder, Role, Run, State, phrases::Hole};
use temper_client_domain::{
    Address, Domain,
    pages::{
        Act,
        task_detail::{State as Read, TaskDetail},
        tasks::{self, Phase},
        work::{self, piece::Ending},
    },
};

#[expect(clippy::too_many_arguments, reason = "detail shares the frame’s bindings, time and public forge facts")]
pub(super) fn draw(
    b: &mut Builder,
    root: &Domain,
    view: &Census<'_>,
    number: u64,
    raw: bool,
    bindings: &mut Bindings,
    times: &Times,
    sign_in: &Forges,
) {
    let detail = root.pages().task_detail();
    let (state, task, thread) = match detail {
        Some(detail) => (detail.state(), detail.task(), detail.thread()),
        None => (Read::Pending, None, None),
    };
    let question = if let (Some(detail), Some(task)) = (detail, task)
        && let c::ChipExecutor::Party { .. } | c::ChipExecutor::Role { .. } = task.chip.executor
    {
        Some(question::Detail::new(root, view, detail, task, state))
    } else {
        None
    };
    let w = view.words;
    let task_name = w.say(Word::Task, &[Hole::Number(number)]);
    b.open(Role::Main);
    b.style(look::MAIN);
    b.style(look::WORK_PAGE);
    b.style(look::TASKS_DETAIL);
    if question.is_some() {
        b.style(look::TASKS_QUESTION);
    }
    b.open(Role::Slot);
    b.key(key(124, u64::from(view.project), number));
    b.style(look::TASKS_DETAIL_BODY);
    let kicker = view.kicker();
    bindings::link(b, &kicker, bindings.insert(Act::Go { address: view.address(None) }));
    b.style(look::WORK_KICKER);
    b.text(Run::Plain, &kicker);
    b.close();
    if let Some(question) = question {
        question.draw(b, &task_name, bindings, times);
        b.close();
        b.close();
        return;
    }
    head(b, view, task, &task_name);
    if let (Some(task), Some(detail)) = (task, detail) {
        let title = facts::title(view, &task.chip);
        b.open(Role::Heading { level: 1 });
        b.style(look::TASKS_DETAIL_TITLE);
        b.style(title.style());
        b.name(&title.words);
        b.text(Run::Plain, &title.words);
        b.close();
        let wall = match view.tasks.row_clock(number) {
            Some(clock) => clock.wall_at(view.tasks.now()),
            None => times.now,
        };
        let facts = Detail { view, task, state, wall };
        facts.facts(b, bindings, detail, root, sign_in, times);
        if let c::ChipExecutor::Agent { .. } = task.chip.executor {
            facts.transcript(b, bindings, thread, raw);
        }
        if !no_run(task) {
            facts.result(b);
        }
        if let Some(output) = detail.output() {
            super::super::task_output::main(b, output, w, bindings);
        }
    } else {
        let message = match state {
            Read::Pending | Read::Live => w.say(Word::ReadingTask, &[Hole::Number(number)]),
            Read::Unavailable(why) if why.transient() => w.say(Word::TasksNotAvailable, &[]),
            Read::Unavailable(why) => super::super::task::not_read(w, number, why),
            Read::ReadingEnd => w.say(Word::TasksResultReading, &[]),
            Read::EndUnavailable | Read::Ended => w.say(Word::TasksResultUnavailable, &[]),
        };
        text(b, Role::Status, look::WORK_BYLINE, &message);
    }
    b.close();
    b.close();
}

fn head(b: &mut Builder, view: &Census<'_>, task: Option<&c::Task>, name: &[u8]) {
    b.open(Role::Slot);
    b.style(look::TASKS_DETAIL_HEAD);
    if let Some(task) = task {
        let kind = match tasks::kind(&task.chip, view.me) {
            Some(kind) => kind.into(),
            None => {
                let word = if work::can_have_pull(task) {
                    if let Some(recipes) = &task.recipes
                        && recipes.name.as_ref() == b"land"
                    {
                        Word::TasksLandKind
                    } else {
                        Word::TasksChangeKind
                    }
                } else {
                    Word::TasksProcedureKind
                };
                view.words.say(word, &[])
            }
        };
        let label = join(&[&kind, &view.words.say(Word::ToolSeparator, &[]), name]);
        view.kind_text(b, &kind, &label);
    } else {
        text(b, Role::Text, look::TASKS_KIND, name);
    }
    b.close();
}

struct Detail<'a> {
    view: &'a Census<'a>,
    task: &'a c::Task,
    state: Read,
    wall: Wall,
}

impl Detail<'_> {
    fn facts(
        &self,
        b: &mut Builder,
        bindings: &mut Bindings,
        detail: &TaskDetail,
        root: &Domain,
        sign_in: &Forges,
        times: &Times,
    ) {
        let w = self.view.words;
        let task = self.task;
        let phase = tasks::task_phase(&task.chip);
        b.open(Role::Group);
        b.style(look::TASKS_DETAIL_FACTS);
        fact(
            b,
            w,
            Word::TasksState,
            &self.state_words(phase, detail, times),
            phase == Some(Phase::Stuck) && self.state == Read::Live,
        );
        match task.chip.executor {
            c::ChipExecutor::Job { .. } => {
                fact(b, w, Word::TasksJob, &crate::common::chat::task_row_title(&task.chip, w), false);
                fact(b, w, Word::TasksDeadline, &w.say(Word::TasksNotAvailable, &[]), false);
            }
            c::ChipExecutor::Agent { .. } => {
                if let Some(llm) = &task.llm
                    && let Some(choice) = &llm.main
                {
                    let mut said = w.model_name(choice.model.bytes());
                    let dot = w.say(Word::ToolSeparator, &[]);
                    for part in [&choice.effort, &choice.speed].into_iter().flatten() {
                        said = join(&[&said, &dot, part.bytes()]);
                    }
                    fact(b, w, Word::Model, &said, false);
                }
            }
            c::ChipExecutor::Procedure { .. } | c::ChipExecutor::Party { .. } | c::ChipExecutor::Role { .. } => {}
        }
        if !no_run(task)
            && let Some(piece) = self.view.tasks.in_piece(task.chip.task)
            && let Some(title) = facts::named_piece(piece)
        {
            fact_link(b, bindings, w, Word::TasksInLabel, &title, piece.task);
        }
        if let c::Requester::Task(requester) = task.requester {
            let title = facts::requester_title(self.view, task, requester);
            fact_link(b, bindings, w, Word::TasksAskedBy, &title, requester);
        } else if let Some(by) = facts::requester(self.view, task, task.requester) {
            fact(b, w, Word::TasksAskedBy, &by, false);
        }
        if no_run(task) || own_work(task) {
            let title = facts::title(self.view, &task.chip);
            fact_link(b, bindings, w, Word::RailWork, &title.words, task.chip.task);
        }
        if let Some(pull) = detail.pull() {
            fact_start(b, w, Word::TasksForgeLabel, false);
            b.open(Role::Text);
            crate::forge::repository::pull(b, w, root.forges(), sign_in, pull, None);
            b.close();
            b.close();
        }
        if !no_run(task) && super::super::budgets(self.view.me) == c::Budgets::On {
            fact(b, w, Word::TasksSpent, Decimal::of(task.budget.numbers.spent).as_bytes(), false);
        }
        b.close();
        if self.state == Read::Live
            && let Some(Phase::Queued | Phase::Waiting | Phase::Paused | Phase::Stuck) = phase
        {
            let wait = facts::Wait { first: task.waits.get(0).or(task.wait.as_ref()), on: &task.waits_on };
            let why = facts::why(self.view, task, wait, self.wall);
            if !why.is_empty() {
                text(
                    b,
                    Role::Paragraph,
                    if phase == Some(Phase::Stuck) { look::TASKS_SIGNAL } else { look::WORK_BYLINE },
                    &why,
                );
            }
        }
    }

    fn state_words(&self, phase: Option<Phase>, detail: &TaskDetail, times: &Times) -> Box<[u8]> {
        let w = self.view.words;
        if no_run(self.task)
            && let Some(end) = detail.end()
        {
            let word = match end.state {
                Ending::Landed => Word::GoalLandedAlone,
                Ending::Done => Word::MsDone,
                Ending::SetAside => Word::PieceAside,
                Ending::Failed => Word::GoalFailed,
                Ending::Closed => Word::GoalClosed,
                Ending::Ended => Word::MsEnded,
            };
            let mut state = w.say(word, &[]);
            if let Some(first) = state.first_mut() {
                first.make_ascii_uppercase();
            }
            if let Some(at) = end.at {
                return join(&[&state, &w.say(Word::ToolSeparator, &[]), &w.time(TimeForm::Clock, at, times.now).0]);
            }
            return state;
        }
        match self.state {
            Read::Ended | Read::ReadingEnd | Read::EndUnavailable => {
                let ending = w.say(Word::TasksEnded, &[]);
                if let Some(at) = self.task.chip.details.details.ended_at {
                    return join(&[&ending, &w.say(Word::ToolSeparator, &[]), &w.turn_clock(at)]);
                }
                return ending;
            }
            Read::Pending | Read::Unavailable(_) | Read::Live => {}
        }
        let Some(phase) = phase else { return w.say(Word::TasksNotAvailable, &[]) };
        let since = self.task.chip.details.details.phase_since;
        let elapsed = Duration::from_nanos(self.wall.as_nanos().saturating_sub(since.as_nanos()));
        let age = since_words(w, facts::age(w, elapsed), since);
        let label = facts::phase_label(phase);
        join(&[&w.say(label, &[]), &w.say(Word::ToolSeparator, &[]), &age])
    }

    fn transcript(&self, b: &mut Builder, bindings: &mut Bindings, thread: Option<&Thread>, raw: bool) {
        let w = self.view.words;
        let label = w.say(Word::TasksTranscript, &[]);
        b.open(Role::Region);
        b.style(look::TASKS_TRANSCRIPT);
        b.name(&label);
        if let Some(thread) = thread
            && thread.reading.is_some()
        {
            b.state(State::Busy);
        }
        b.open(Role::Slot);
        b.style(look::TASKS_TRANSCRIPT_HEAD);
        text(b, Role::Heading { level: 2 }, look::WORK_BYLINE, &label);
        button(b, bindings, &w.say(Word::TasksRaw, &[]), Act::TasksRaw);
        b.style(look::WORK_CHIP);
        if raw {
            b.state(State::Pressed);
            b.style(look::WORK_CURRENT);
        }
        b.close();
        if let Some(thread) = thread {
            if !thread.lines.edges.reaches(End::After) {
                button(b, bindings, &w.say(Word::TasksEarlierTurns, &[]), Act::TasksEarlier);
                if thread.reading.is_some() {
                    b.state(State::Disabled);
                }
                b.close();
            }
            if !thread.lines.edges.reaches(End::Before) {
                button(b, bindings, &w.say(Word::TasksLaterTurns, &[]), Act::Newer);
                if thread.reading.is_some() {
                    b.state(State::Disabled);
                }
                b.close();
            }
        }
        b.close();
        let browser = w.shell == Shell::Browser;
        b.open(Role::Slot);
        b.key(key(125, u64::from(self.view.project), self.task.chip.task));
        if browser {
            b.style(look::TASKS_TRANSCRIPT_BOX);
            b.open(Role::Region);
            b.style(look::TASKS_TRANSCRIPT_SCROLL);
            b.name(&w.say(Word::TasksTranscriptTurns, &[]));
        }
        if let Some(thread) = thread {
            if thread.read_failed.is_some() {
                text(b, Role::Status, look::TASKS_SIGNAL, &w.say(Word::TasksTranscriptUnavailable, &[]));
            }
            transcript::draw(b, self.view, self.task, thread, raw);
            if thread.lines.edges.reaches(End::Before) {
                if self.state == Read::Live {
                    self.now_line(b);
                }
                b.open(Role::Slot);
                b.style(look::TASKS_TRANSCRIPT_TAIL);
                b.close();
            }
        }
        if browser {
            b.close();
            // Its visibility and press belong to the native scrollport, not to the task's reads.
            b.open(Role::Button);
            b.style(look::WORK_CHIP);
            b.style(look::TASKS_TRANSCRIPT_LATEST);
            b.name(&w.say(Word::TasksLatest, &[]));
            b.close();
        }
        b.close();
        b.close();
    }

    fn now_line(&self, b: &mut Builder) {
        let chip = &self.task.chip;
        if tasks::phase(chip) == Some(Phase::Running)
            && let c::ChipPhase::Active(run) = chip.details.phase
        {
            let detail = &chip.details.details;
            let since = match &detail.observation {
                Some(observation) => observation.since,
                None => detail.phase_since,
            };
            let w = self.view.words;
            let doing = since_words(w, facts::observed(chip, w, run), since);
            text(b, Role::Paragraph, look::TASKS_AGE, &w.say(Word::TasksNow, &[Hole::Name(doing)]));
        }
    }

    fn result(&self, b: &mut Builder) {
        let w = self.view.words;
        let job = match self.task.chip.executor {
            c::ChipExecutor::Job { .. } => true,
            c::ChipExecutor::Agent { .. }
            | c::ChipExecutor::Procedure { .. }
            | c::ChipExecutor::Party { .. }
            | c::ChipExecutor::Role { .. } => false,
        };
        let word = match self.state {
            Read::Ended => {
                super::super::task::result(b, self.task, w, look::TASKS_RESULT);
                return;
            }
            Read::ReadingEnd => Word::TasksResultReading,
            Read::EndUnavailable => Word::TasksResultUnavailable,
            Read::Pending | Read::Unavailable(_) | Read::Live if job => Word::TasksResultPending,
            Read::Pending | Read::Unavailable(_) | Read::Live => return,
        };
        let label = w.say(Word::GoalResult, &[]);
        b.open(Role::Region);
        b.style(look::TASKS_RESULT);
        b.name(&label);
        text(b, Role::Heading { level: 2 }, look::WORK_BYLINE, &label);
        w.text(b, word, &[]);
        b.close();
    }
}

fn no_run(task: &c::Task) -> bool {
    match task.chip.executor {
        c::ChipExecutor::Procedure { .. } => true,
        c::ChipExecutor::Agent { .. }
        | c::ChipExecutor::Job { .. }
        | c::ChipExecutor::Party { .. }
        | c::ChipExecutor::Role { .. } => false,
    }
}

fn own_work(task: &c::Task) -> bool {
    let number = task.chip.task;
    !task.flags.conversation
        && (task.work == number || task.goal == Some(number) || temper_client_domain::milestones::is(&task.chip))
}

fn fact(b: &mut Builder, w: &Words, label: Word, value: &[u8], signal: bool) {
    fact_start(b, w, label, false);
    if signal {
        text(b, Role::Text, look::TASKS_SIGNAL, value);
    } else {
        b.text(Run::Plain, value);
    }
    b.close();
}

fn fact_link(b: &mut Builder, bindings: &mut Bindings, w: &Words, label: Word, value: &[u8], task: u64) {
    fact_start(b, w, label, true);
    b.open(Role::Text);
    super::super::ask::link(b, bindings, value, Address::Work { task });
    b.close();
    b.close();
}

fn fact_start(b: &mut Builder, w: &Words, label: Word, linked: bool) {
    b.open(Role::Paragraph);
    b.style(look::TASKS_FACT);
    if linked && w.shell == Shell::Terminal {
        b.state(State::InlineActs);
    }
    text(b, Role::Text, look::TASKS_FACT_LABEL, &w.say(label, &[]));
    if w.shell == Shell::Terminal {
        w.text(b, Word::ToolSeparator, &[]);
    }
}

fn since_words(w: &Words, what: Box<[u8]>, since: Wall) -> Box<[u8]> {
    w.say(Word::TasksSince, &[Hole::Name(what), Hole::Name(w.turn_clock(since))])
}
