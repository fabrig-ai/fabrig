//! The addressed view of the census (temper/docs/design/client/pages/tasks.md, 2).
use super::{Census, button, facts, key, text};
use crate::{
    bindings::{self, Bindings},
    look,
    words::{Shell, Word},
};
use alloc::boxed::Box;
use core::cmp::Reverse;
use jig_client::contract as c;
use skein_lib::{List, Map, bytes::copy_of};
use skein_ui::{Builder, Role, State, phrases::Hole};
use temper_client_domain::{
    Address,
    address::{TASKS_STATES, TasksOrder, TasksView, tasks_kind_cmp, tasks_kind_key, tasks_state_name},
    pages::{
        Act,
        tasks::{self, Phase, RowsState},
    },
};

// The codec's kind order: byte names, with the job bucket last.
type Kind<'a> = (bool, &'a [u8]);
type KindCounts<'a> = Map<Kind<'a>, u64>;
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
enum RowOrder<'a> {
    State(usize, Kind<'a>, u64),
    Kind(Kind<'a>, usize, u64),
    Recent(Reverse<u64>, Reverse<u64>),
}
type PhaseCounts = [u64; TASKS_STATES.len()];

impl Census<'_> {
    pub(super) fn list(&self, b: &mut Builder, bindings: &mut Bindings) {
        b.open(Role::Main);
        b.style(look::MAIN);
        b.style(look::WORK_PAGE);
        b.style(look::TASKS_PAGE);
        let mut rows = Map::uncapped();
        let mut kinds = Map::uncapped();
        let mut phases = PhaseCounts::default();
        let complete = self.tasks.complete();
        for kind in &self.addressed.kinds {
            let _: Option<u64> = kinds.insert(tasks_kind_key(kind), 0).expect("picked kinds fit");
        }
        if let Some(window) = self.tasks.rows() {
            for row in window {
                let Some(kind) = tasks::kind(&row.chip, self.me) else { continue };
                let Some(phase) = tasks::phase(&row.chip) else { continue };
                let kind_order = tasks_kind_key(kind);
                let state_order = phase_index(phase);
                if complete {
                    let count = kinds.get(&kind_order).copied().unwrap_or(0_u64);
                    let _: Option<u64> = kinds.insert(kind_order, count.saturating_add(1)).expect("census kinds fit");
                    let count = phases.get_mut(state_order).expect("census phase");
                    *count = count.saturating_add(1);
                }
                if self.includes(kind, phase) {
                    let order = row_order(self.addressed.order, kind_order, state_order, row);
                    let _: Option<(&[u8], &c::TaskLine, Phase)> =
                        rows.insert(order, (kind, row, phase)).expect("census rows fit");
                }
            }
        }
        self.head(b, bindings, &kinds, phases);
        b.open(Role::Slot);
        b.key(key(122, u64::from(self.project), 0));
        b.open(Role::List);
        b.style(look::WORK_ROWS);
        for (_, (kind, row, phase)) in &rows {
            self.row(b, bindings, kind, row, *phase);
        }
        b.close();
        b.close();
        match self.tasks.rows_state() {
            RowsState::Pending => self.status(b, Word::TasksLoading, true),
            RowsState::CatchingUp => self.status(b, Word::TasksCatchingUp, true),
            RowsState::Unavailable => self.status(b, Word::TasksUnavailable, false),
            RowsState::Current if rows.is_empty() => {
                self.status(b, Word::TasksNoMatches, false);
                let view = TasksView { order: self.addressed.order, ..TasksView::all() };
                self.control(b, bindings, &self.words.say(Word::TasksShowAll, &[]), view);
                b.style(look::WORK_CHIP);
                b.close();
            }
            RowsState::Current => {}
        }
        b.close();
    }

    fn includes(&self, kind: &[u8], phase: Phase) -> bool {
        (self.addressed.kinds.is_empty() || self.picked_kind(kind))
            && (self.addressed.states.is_empty() || self.addressed.states.contains(&phase))
    }

    fn picked_kind(&self, kind: &[u8]) -> bool {
        for picked in &self.addressed.kinds {
            if picked.as_ref() == kind {
                return true;
            }
        }
        false
    }

    fn head(&self, b: &mut Builder, bindings: &mut Bindings, kinds: &KindCounts<'_>, rows_phases: PhaseCounts) {
        let w = self.words;
        let name = super::super::project_name(self.me, self.project)
            .unwrap_or(w.say(Word::Project, &[Hole::Number(u64::from(self.project))]));
        b.open(Role::Slot);
        b.style(look::WORK_INTRO);
        text(b, Role::Paragraph, look::WORK_KICKER, &w.say(Word::TasksKicker, &[Hole::Name(name)]));
        let summary = self.tasks.summary();
        let phases = if let Some(summary) = summary {
            let mut running = 0_u64;
            for name in &summary.names {
                running = running.saturating_add(u64::from(name.count));
            }
            let mut phases = PhaseCounts::default();
            for (slot, phase) in phases.iter_mut().zip(TASKS_STATES) {
                *slot = match phase {
                    Phase::Stuck => u64::from(summary.stuck),
                    Phase::Running => running,
                    Phase::Queued => u64::from(summary.queued),
                    Phase::Idle => u64::from(summary.idle),
                    Phase::Waiting => u64::from(summary.waiting),
                    Phase::Closing => u64::from(summary.closing),
                    Phase::Paused => u64::from(summary.paused),
                };
            }
            let total = total(&phases);
            text(
                b,
                Role::Heading { level: 1 },
                look::WORK_HEADLINE,
                &w.say(Word::TasksHeadline, &[Hole::Number(running), Hole::Number(total.saturating_sub(running))]),
            );
            if summary.stuck > 0 {
                let said = if summary.stuck == 1 {
                    w.say(Word::TasksOneStuck, &[])
                } else {
                    w.say(
                        Word::TasksManyStuck,
                        &[Hole::Name(super::super::changes::count_named(u64::from(summary.stuck), w))],
                    )
                };
                let view =
                    TasksView { states: Box::new([Phase::Stuck]), order: self.addressed.order, ..TasksView::all() };
                self.control(b, bindings, &said, view);
                b.style(look::TASKS_SIGNAL);
                b.close();
            }
            Some(phases)
        } else {
            if self.tasks.summary_unavailable() {
                self.status(b, Word::TasksSummaryUnavailable, false);
            } else {
                super::super::work::held_heading(b, w, 1, look::WORK_HEADLINE);
            }
            // A whole row set can still count the knobs if the summary has not arrived.
            self.tasks.complete().then_some(rows_phases)
        };
        self.knobs(b, bindings, kinds, phases);
        b.close();
    }

    fn knobs(&self, b: &mut Builder, bindings: &mut Bindings, kinds: &KindCounts<'_>, phases: Option<PhaseCounts>) {
        let all = match &phases {
            Some(counts) => self.words.say(Word::TasksAll, &[Hole::Number(total(counts))]),
            None => self.words.say(Word::TasksAllUnknown, &[]),
        };
        self.knob(b, Word::TasksKind);
        let view = TasksView { kinds: Box::default(), ..self.addressed.clone() };
        self.chip(b, bindings, &all, self.addressed.kinds.is_empty(), view);
        b.close();
        for ((_, kind), count) in kinds {
            let count = self.tasks.complete().then_some(*count);
            let label = self.counted(kind, count);
            let picked = self.picked_kind(kind);
            let view = TasksView { kinds: self.toggle_kind(kinds.len(), kind, picked), ..self.addressed.clone() };
            self.chip(b, bindings, &label, picked, view);
            self.dot(b, kind);
            b.close();
        }
        finish_knob(b);

        self.knob(b, Word::TasksState);
        let view = TasksView { states: Box::default(), ..self.addressed.clone() };
        self.chip(b, bindings, &all, self.addressed.states.is_empty(), view);
        b.close();
        for phase in TASKS_STATES {
            let picked = self.addressed.states.contains(&phase);
            let count = phase_count(phases.as_ref(), phase);
            if !picked && count.unwrap_or(0) == 0 {
                continue;
            }
            let label = self.counted(tasks_state_name(phase), count);
            let view =
                TasksView { states: self.toggle_state(phases.as_ref(), phase, picked), ..self.addressed.clone() };
            self.chip(b, bindings, &label, picked, view);
            b.close();
        }
        finish_knob(b);

        self.knob(b, Word::TasksOrder);
        for (order, label) in [
            (TasksOrder::State, Word::TasksOrderState),
            (TasksOrder::Kind, Word::TasksOrderKind),
            (TasksOrder::Recent, Word::TasksOrderRecent),
        ] {
            let view = TasksView { order, ..self.addressed.clone() };
            self.chip(b, bindings, &self.words.say(label, &[]), self.addressed.order == order, view);
            b.close();
        }
        finish_knob(b);
    }

    fn toggle_kind(&self, offered: u32, kind: &[u8], picked: bool) -> Box<[Box<[u8]>]> {
        let mut picks = List::with_capacity(offered);
        let mut insert = !picked;
        for name in &self.addressed.kinds {
            if name.as_ref() == kind {
                continue;
            }
            if insert && tasks_kind_cmp(kind, name).is_lt() {
                picks.push(copy_of(kind)).expect("the toggled kind is offered");
                insert = false;
            }
            picks.push(name.clone()).expect("picked kinds remain offered");
        }
        if insert {
            picks.push(copy_of(kind)).expect("the toggled kind is offered");
        }
        if !picked && self.tasks.complete() && picks.len() == offered { Box::default() } else { picks.into_boxed() }
    }

    fn toggle_state(&self, counts: Option<&PhaseCounts>, phase: Phase, picked: bool) -> Box<[Phase]> {
        let mut picks = List::with_capacity(7);
        let mut all = true;
        for state in TASKS_STATES {
            if self.addressed.states.contains(&state) != (state == phase) {
                picks.push(state).expect("one slot per phase");
            } else if phase_count(counts, state).unwrap_or(0) > 0 {
                all = false;
            }
        }
        if !picked && all && counts.is_some() { Box::default() } else { picks.into_boxed() }
    }

    fn counted(&self, name: &[u8], count: Option<u64>) -> Box<[u8]> {
        match count {
            Some(n) => self.words.say(Word::HomeTileNamedCount, &[Hole::Name(copy_of(name)), Hole::Number(n)]),
            None => copy_of(name),
        }
    }

    fn knob(&self, b: &mut Builder, label: Word) {
        let label = self.words.say(label, &[]);
        b.open(Role::Group);
        b.name(&label);
        b.style(look::TASKS_KNOB);
        text(b, Role::Paragraph, look::TASKS_KNOB_LABEL, &label);
        b.open(Role::Slot);
        b.style(look::WORK_FILTERS);
    }

    fn control(&self, b: &mut Builder, bindings: &mut Bindings, words: &[u8], view: TasksView) {
        button(b, bindings, words, Act::Go { address: Address::Tasks { project: self.project, task: None, view } });
    }

    fn chip(&self, b: &mut Builder, bindings: &mut Bindings, label: &[u8], picked: bool, view: TasksView) {
        self.control(b, bindings, label, view);
        b.style(look::WORK_CHIP);
        if picked {
            b.state(State::Pressed);
            b.style(look::WORK_CURRENT);
        }
    }

    pub(super) fn row(&self, b: &mut Builder, bindings: &mut Bindings, kind: &[u8], row: &c::TaskLine, phase: Phase) {
        let task = row.chip.task;
        let title = facts::title(self, &row.chip);
        let clock = self.tasks.row_clock(task);
        let wall = match clock {
            Some(clock) => clock.wall_at(self.tasks.now()),
            None => row.changed,
        };
        let why = facts::row_why(
            self,
            &row.chip,
            facts::Wait { first: row.wait.as_ref(), on: &row.waits_on },
            wall,
            &title.words,
        );
        b.open(Role::Item);
        b.key(key(123, u64::from(self.project), task));
        let to = bindings.insert(Act::Go { address: self.address(Some(task)) });
        bindings::link(b, &title.words, to);
        b.style(look::TASKS_ROW);
        b.open(Role::Slot);
        b.style(look::TASKS_KIND);
        self.dot(b, kind);
        text(b, Role::Text, look::TASKS_KIND_NAME, kind);
        b.close();
        self.terminal_separator(b);
        b.open(Role::Slot);
        b.style(look::TASKS_ROW_WORDS);
        text(b, Role::Text, title.style(), &title.words);
        if !why.is_empty() {
            self.terminal_separator(b);
            text(b, Role::Text, look::TASKS_WHY, &why);
        }
        b.close();
        self.terminal_separator(b);
        b.open(Role::Text);
        b.style(look::TASKS_PHASE);
        match phase {
            Phase::Running => b.style(look::TASKS_ROW_RUNNING),
            Phase::Stuck => b.style(look::TASKS_SIGNAL),
            Phase::Queued | Phase::Idle | Phase::Waiting | Phase::Closing | Phase::Paused => {}
        }
        b.run(skein_ui::Run::Plain, tasks_state_name(phase));
        b.close();
        if let Some(clock) = clock {
            let age = clock.age(row.chip.details.details.phase_since, self.tasks.now());
            self.terminal_separator(b);
            text(b, Role::Text, look::TASKS_AGE, &facts::age(self.words, age));
        }
        b.close();
        b.close();
    }

    fn terminal_separator(&self, b: &mut Builder) {
        if self.words.shell == Shell::Terminal {
            self.words.text(b, Word::ToolSeparator, &[]);
        }
    }
}

fn finish_knob(b: &mut Builder) {
    b.close();
    b.close();
}

fn total(counts: &PhaseCounts) -> u64 {
    let mut total = 0_u64;
    for count in counts {
        total = total.saturating_add(*count);
    }
    total
}

fn phase_count(counts: Option<&PhaseCounts>, phase: Phase) -> Option<u64> {
    counts?.get(phase_index(phase)).copied()
}

fn phase_index(phase: Phase) -> usize {
    for (index, candidate) in TASKS_STATES.into_iter().enumerate() {
        if candidate == phase {
            return index;
        }
    }
    unreachable!("every census phase has a position")
}

fn row_order<'a>(order: TasksOrder, kind: Kind<'a>, phase: usize, row: &c::TaskLine) -> RowOrder<'a> {
    let task = row.chip.task;
    match order {
        TasksOrder::State => RowOrder::State(phase, kind, task),
        TasksOrder::Kind => RowOrder::Kind(kind, phase, task),
        TasksOrder::Recent => {
            let since = row.chip.details.details.phase_since.as_nanos();
            RowOrder::Recent(Reverse(since), Reverse(task))
        }
    }
}
