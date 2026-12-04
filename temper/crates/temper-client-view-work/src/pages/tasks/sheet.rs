//! The selected task's facts and committed calls (temper/docs/design/client/pages/tasks.md, 3).
use super::{Census, button, facts, key, text};
use crate::{
    accounts::words::join,
    bindings::{self, Bindings},
    look,
    words::{Shell, Times, Word, Words},
};
use alloc::boxed::Box;
use jig_client::{
    contract as c,
    thread::{Line, Thread, window::End},
};
use skein_lib::{Decimal, Duration, Wall};
use skein_ui::{Builder, Role, Run, Shortcut, State, phrases::Hole};
use temper_client_domain::{
    Address,
    pages::{
        Act,
        task_sheet::{State as Read, TaskSheet},
        tasks::{self, Phase},
    },
};

pub(super) fn draw(
    b: &mut Builder,
    view: &Census<'_>,
    sheet: Option<&TaskSheet>,
    number: u64,
    bindings: &mut Bindings,
    times: &Times,
) {
    let (state, task, thread) = match sheet {
        Some(sheet) => (sheet.state(), sheet.task(), sheet.thread()),
        None => (Read::Pending, None, None),
    };
    let w = view.words;
    let task_name = w.say(Word::Task, &[Hole::Number(number)]);
    let title = match task {
        Some(task) => Some(facts::title(&task.chip, w)),
        None => None,
    };
    b.open(Role::Slot);
    b.key(key(124, u64::from(view.project), number));
    b.open(Role::Dialog);
    b.style(look::TASKS_SHEET);
    if let Some(task) = task
        && let c::ChipExecutor::Agent { .. } = task.chip.executor
    {
        b.style(look::TASKS_AGENT);
    }
    b.state(State::FoldsAway);
    b.name(match &title {
        Some(title) => &title.words,
        None => &task_name,
    });
    head(b, view, task, number, &task_name, bindings);
    if let (Some(task), Some(title)) = (task, title) {
        b.open(Role::Heading { level: 2 });
        b.style(look::TASKS_SHEET_TITLE);
        b.style(title.style());
        b.name(&title.words);
        b.text(Run::Plain, &title.words);
        b.close();
        let wall = match view.tasks.row_clock(number) {
            Some(clock) => clock.wall_at(view.tasks.now()),
            None => times.now,
        };
        let facts = Sheet { view, task, state, wall };
        facts.facts(b);
        if let c::ChipExecutor::Agent { .. } = task.chip.executor {
            facts.calls(b, bindings, thread);
        }
        facts.result(b);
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

fn head(b: &mut Builder, view: &Census<'_>, task: Option<&c::Task>, number: u64, name: &[u8], bindings: &mut Bindings) {
    let w = view.words;
    b.open(Role::Slot);
    b.style(look::TASKS_SHEET_HEAD);
    if let Some(task) = task {
        if let Some(kind) = tasks::kind(&task.chip, view.me) {
            let label = join(&[kind, &w.say(Word::ToolSeparator, &[]), name]);
            view.kind_text(b, kind, &label);
        }
        let open = w.say(Word::TasksOpenTask, &[]);
        bindings::link(b, &open, bindings.insert(Act::Go { address: Address::Task { task: number } }));
        b.text(Run::Plain, &open);
        b.close();
    } else {
        text(b, Role::Text, look::TASKS_KIND, name);
    }
    let close = w.say(Word::TasksCloseSheet, &[]);
    button(b, bindings, &close, Act::Go { address: Address::Tasks { project: view.project, task: None } });
    b.shortcut(Shortcut::ESCAPE);
    if w.shell == Shell::Browser {
        w.text(b, Word::TasksCross, &[]);
    }
    b.close();
    b.close();
}

struct Sheet<'a> {
    view: &'a Census<'a>,
    task: &'a c::Task,
    state: Read,
    wall: Wall,
}

impl Sheet<'_> {
    fn facts(&self, b: &mut Builder) {
        let w = self.view.words;
        let task = self.task;
        let phase = tasks::phase(&task.chip);
        b.open(Role::Group);
        b.style(look::TASKS_SHEET_FACTS);
        fact(b, w, Word::TasksState, &self.state_words(phase), phase == Some(Phase::Stuck) && self.state == Read::Live);
        if let Some(piece) = self.view.piece_title(task.chip.task) {
            fact(b, w, Word::TasksInLabel, &piece, false);
        }
        if let Some(by) = self.requester() {
            fact(b, w, Word::TasksAskedBy, &by, false);
        }
        match task.chip.executor {
            c::ChipExecutor::Job { .. } => {
                fact(b, w, Word::TasksJob, &crate::common::chat::task_row_title(&task.chip, w), false);
                fact(b, w, Word::TasksDeadline, &w.say(Word::TasksNotAvailable, &[]), false);
            }
            c::ChipExecutor::Agent { .. } => {
                if let Some(llm) = &task.llm {
                    let choice = &llm.main;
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
        if super::super::budgets(self.view.me) == c::Budgets::On {
            fact(b, w, Word::TasksSpent, Decimal::of(task.budget.numbers.spent).as_bytes(), false);
        }
        if self.state == Read::Live
            && let Some(Phase::Queued | Phase::Waiting | Phase::Paused | Phase::Stuck) = phase
        {
            let wait = facts::Wait { first: task.waits.get(0).or(task.wait.as_ref()), on: &task.waits_on };
            let why = facts::why(self.view, &task.chip, wait, self.wall);
            if !why.is_empty() {
                text(
                    b,
                    Role::Paragraph,
                    if phase == Some(Phase::Stuck) { look::TASKS_SIGNAL } else { look::WORK_BYLINE },
                    &why,
                );
            }
        }
        b.close();
    }

    fn state_words(&self, phase: Option<Phase>) -> Box<[u8]> {
        let w = self.view.words;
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
        let (label, _) = facts::section(phase);
        join(&[&w.say(label, &[]), &w.say(Word::ToolSeparator, &[]), &age])
    }

    fn requester(&self) -> Option<Box<[u8]>> {
        match self.task.requester {
            c::Requester::Task(number) => {
                let mut from = None;
                for chip in &self.task.lineage_chips {
                    if chip.task == number {
                        from = Some(chip);
                        break;
                    }
                }
                Some(facts::task_name(self.view, number, from))
            }
            c::Requester::Person(number) => Some(facts::person_name(self.view, number)),
            c::Requester::Deployment { .. } => None,
        }
    }

    fn calls(&self, b: &mut Builder, bindings: &mut Bindings, thread: Option<&Thread>) {
        let w = self.view.words;
        let label = w.say(Word::TasksCalls, &[]);
        b.open(Role::Slot);
        b.style(look::TASKS_CALL_ACTS);
        text(b, Role::Heading { level: 3 }, look::WORK_BYLINE, &label);
        if let Some(thread) = thread {
            if !thread.lines.edges.reaches(End::After) {
                button(b, bindings, &w.say(Word::TasksEarlierCalls, &[]), Act::TasksEarlier);
                if thread.reading.is_some() {
                    b.state(State::Disabled);
                }
                b.close();
            }
            if !thread.lines.edges.reaches(End::Before) {
                button(b, bindings, &w.say(Word::TasksLaterCalls, &[]), Act::Newer);
                if thread.reading.is_some() {
                    b.state(State::Disabled);
                }
                b.close();
            }
        }
        b.close();
        b.open(Role::Slot);
        b.key(key(125, u64::from(self.view.project), self.task.chip.task));
        b.style(look::TASKS_LOG_SLOT);
        b.open(Role::Log);
        b.style(look::TASKS_CALLS);
        if w.shell == Shell::Browser {
            b.name(&label);
        }
        if let Some(thread) = thread {
            if !thread.lines.edges.reaches(End::Before) {
                b.state(State::Continues);
                if w.shell == Shell::Browser {
                    b.bind(bindings.reading_later());
                }
            }
            if thread.reading.is_some() {
                b.state(State::Busy);
            }
            if thread.read_failed.is_some() {
                text(b, Role::Status, look::TASKS_SIGNAL, &w.say(Word::TasksCallsUnavailable, &[]));
            }
            committed(b, w, thread);
            if thread.lines.edges.reaches(End::Before) && self.state == Read::Live {
                self.now_line(b);
            }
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
        b.open(Role::Region);
        b.style(look::TASKS_RESULT);
        b.name(&w.say(Word::GoalResult, &[]));
        w.text(b, word, &[]);
        b.close();
    }
}

fn fact(b: &mut Builder, w: &Words, label: Word, value: &[u8], signal: bool) {
    b.open(Role::Paragraph);
    b.style(look::TASKS_FACT);
    text(b, Role::Text, look::TASKS_FACT_LABEL, &w.say(label, &[]));
    if w.shell == Shell::Terminal {
        w.text(b, Word::ToolSeparator, &[]);
    }
    if signal {
        text(b, Role::Text, look::TASKS_SIGNAL, value);
    } else {
        b.text(Run::Plain, value);
    }
    b.close();
}

fn since_words(w: &Words, what: Box<[u8]>, since: Wall) -> Box<[u8]> {
    w.say(Word::TasksSince, &[Hole::Name(what), Hole::Name(w.turn_clock(since))])
}

fn committed(b: &mut Builder, w: &Words, thread: &Thread) {
    for line in &thread.lines() {
        if let Line::Turn { name, turn, at } = line {
            let clock = w.call_clock(*at);
            let mut opened = false;
            for message in &turn.messages {
                for block in &message.blocks {
                    if let c::Block::Call(call) = block {
                        if !opened {
                            b.open(Role::Slot);
                            b.key(key(126, name.attempt, u64::from(name.number)));
                            opened = true;
                        }
                        call_entry(b, w, &clock, call);
                    }
                }
            }
            if opened {
                b.close();
            }
        }
    }
}

fn call_entry(b: &mut Builder, w: &Words, clock: &[u8], call: &c::Call) {
    let separator = w.say(Word::ToolSeparator, &[]);
    let tool = facts::one_line(call.tool.bytes());
    let input = facts::one_line(call.input.bytes());
    b.open(Role::Group);
    b.style(look::TASKS_CALL);
    b.open(Role::Paragraph);
    b.style(look::TASKS_CALL_INPUT);
    b.text(Run::Plain, clock);
    b.text(Run::Plain, &separator);
    b.text(Run::Plain, &tool);
    if !input.is_empty() {
        b.text(Run::Plain, &separator);
        b.text(Run::Plain, &input);
    }
    b.close();
    if let Some(outcome) = &call.outcome {
        b.open(Role::Paragraph);
        b.style(look::TASKS_CALL_OUTCOME);
        if call.failed {
            b.style(look::TASKS_SIGNAL);
        }
        b.text(Run::Plain, &facts::one_line(outcome.bytes()));
        b.close();
    }
    b.close();
}
