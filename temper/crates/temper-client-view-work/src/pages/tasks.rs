//! The live census, shared by the browser and text terminal (temper/docs/design/client/pages/tasks.md, 2).
mod facts;
mod sheet;
#[cfg(test)]
mod tests;

use crate::{
    bindings::{self, Bindings},
    look,
    words::{Shell, Times, Word, Words},
};
use alloc::boxed::Box;
use jig_client::contract as c;
use skein_lib::{Map, bytes::copy_of};
use skein_ui::{Builder, Key, Role, Run, State, Style, phrases::Hole};
use temper_client_domain::{
    Address, Domain,
    pages::{
        Act,
        tasks::{self, Phase, RowsState, Tasks},
    },
};

const PHASES: [Phase; 7] =
    [Phase::Running, Phase::Queued, Phase::Idle, Phase::Waiting, Phase::Closing, Phase::Paused, Phase::Stuck];

pub fn main(b: &mut Builder, root: &Domain, words: &Words, bindings: &mut Bindings, project: u32, times: &Times) {
    let Some(census) = root.pages().tasks() else { return };
    let view = Census { tasks: census, words, me: root.pages().me(root.client()), project };
    view.list(b, bindings);
    if let Address::Tasks { task: Some(number), .. } = root.pages().address() {
        sheet::draw(b, &view, root.pages().task_sheet(), *number, bindings, times);
    }
}

struct Census<'a> {
    tasks: &'a Tasks,
    words: &'a Words,
    me: Option<&'a c::Me>,
    project: u32,
}

impl Census<'_> {
    fn list(&self, b: &mut Builder, bindings: &mut Bindings) {
        b.open(Role::Main);
        b.style(look::MAIN);
        b.style(look::WORK_PAGE);
        b.style(look::TASKS_PAGE);
        let mut rows = Map::uncapped();
        let mut counts = Map::uncapped();
        if let Some(window) = self.tasks.rows() {
            for row in window {
                if let Some(kind) = tasks::kind(&row.chip, self.me) {
                    let order = (kind == b"job", kind);
                    let _: Option<&c::TaskLine> = rows.insert((order, row.chip.task), row).expect("census rows fit");
                    let count = counts.get(&order).copied().unwrap_or(0_u64);
                    let _: Option<u64> = counts.insert(order, count.saturating_add(1)).expect("census kinds fit");
                }
            }
        }
        self.head(b, bindings, &counts);
        let mut shown = false;
        for (index, phase) in PHASES.into_iter().enumerate() {
            shown |= self.section(b, bindings, &rows, phase, u64::try_from(index).expect("seven phases"));
        }
        match self.tasks.rows_state() {
            RowsState::Pending => self.status(b, Word::TasksLoading, true),
            RowsState::CatchingUp => self.status(b, Word::TasksCatchingUp, true),
            RowsState::Unavailable => self.status(b, Word::TasksUnavailable, false),
            RowsState::Current if !shown && self.tasks.filter().is_some() => self.status(b, Word::TasksNoKind, false),
            RowsState::Current if !shown => self.status(b, Word::TasksEmpty, false),
            RowsState::Current => {}
        }
        b.close();
    }

    fn head(&self, b: &mut Builder, bindings: &mut Bindings, counts: &Map<(bool, &[u8]), u64>) {
        let w = self.words;
        let name = super::project_name(self.me, self.project)
            .unwrap_or(w.say(Word::Project, &[Hole::Number(u64::from(self.project))]));
        b.open(Role::Slot);
        b.style(look::WORK_INTRO);
        text(b, Role::Paragraph, look::WORK_KICKER, &w.say(Word::TasksKicker, &[Hole::Name(name)]));
        let mut total = None;
        if let Some(summary) = self.tasks.summary() {
            let (running, rest) = totals(summary);
            total = Some(running.saturating_add(rest));
            text(
                b,
                Role::Heading { level: 1 },
                look::WORK_HEADLINE,
                &w.say(Word::TasksHeadline, &[Hole::Number(running), Hole::Number(rest)]),
            );
            if summary.stuck > 0 {
                let said = if summary.stuck == 1 {
                    w.say(Word::TasksOneStuck, &[])
                } else {
                    w.say(Word::TasksManyStuck, &[Hole::Name(super::changes::count_named(u64::from(summary.stuck), w))])
                };
                button(b, bindings, &said, Act::TasksStuck);
                b.style(look::TASKS_SIGNAL);
                b.close();
            }
        } else if self.tasks.summary_unavailable() {
            self.status(b, Word::TasksSummaryUnavailable, false);
        } else {
            super::work::held_heading(b, w, 1, look::WORK_HEADLINE);
        }
        if self.tasks.complete() {
            if total.is_none() {
                let mut count = 0_u64;
                for (_, n) in counts {
                    count = count.saturating_add(*n);
                }
                total = Some(count);
            }
            if let Some(total) = total {
                self.chips(b, bindings, counts, total);
            }
        } else if let Some(total) = total {
            // Its total is whole-project, but the cut rows cannot count kinds.
            self.chips(b, bindings, &Map::uncapped(), total);
        }
        b.close();
    }

    fn chips(&self, b: &mut Builder, bindings: &mut Bindings, counts: &Map<(bool, &[u8]), u64>, total: u64) {
        b.open(Role::Group);
        b.style(look::WORK_FILTERS);
        self.chip(b, bindings, &self.words.say(Word::TasksAll, &[Hole::Number(total)]), None);
        for ((_, name), count) in counts {
            let said = self.words.say(Word::HomeTileNamedCount, &[Hole::Name(copy_of(name)), Hole::Number(*count)]);
            self.chip(b, bindings, &said, Some(name));
        }
        b.close();
    }

    fn chip(&self, b: &mut Builder, bindings: &mut Bindings, words: &[u8], kind: Option<&[u8]>) {
        let owned = match kind {
            Some(kind) => Some(copy_of(kind)),
            None => None,
        };
        button(b, bindings, words, Act::TasksKind { kind: owned });
        b.style(look::WORK_CHIP);
        if self.tasks.filter() == kind {
            b.state(State::Pressed);
            b.style(look::WORK_CURRENT);
        }
        if let Some(kind) = kind {
            self.dot(b, kind);
        }
        b.close();
    }

    fn section(
        &self,
        b: &mut Builder,
        bindings: &mut Bindings,
        rows: &Map<((bool, &[u8]), u64), &c::TaskLine>,
        phase: Phase,
        index: u64,
    ) -> bool {
        let mut count = 0_u64;
        for (((_, kind), _), row) in rows {
            if self.includes(kind, row, phase) {
                count = count.saturating_add(1);
            }
        }
        if count == 0 {
            return false;
        }
        let (label, byline) = facts::section(phase);
        let name = self.words.say(Word::TasksSection, &[Hole::Name(self.words.say(label, &[])), Hole::Number(count)]);
        b.open(Role::Slot);
        b.key(key(122, u64::from(self.project), index));
        b.open(Role::Region);
        b.style(look::WORK_SECTION);
        b.open(Role::Slot);
        b.style(look::WORK_SECTION_HEAD);
        b.open(Role::Heading { level: 2 });
        b.name(&name);
        b.text(Run::Plain, &name);
        if phase == Phase::Stuck {
            b.style(look::TASKS_SIGNAL);
            if let Some(count) = self.tasks.stuck_focus() {
                b.focus(count);
            }
        }
        b.close();
        text(b, Role::Paragraph, look::WORK_BYLINE, &self.words.say(byline, &[]));
        b.close();
        b.open(Role::List);
        b.style(look::WORK_ROWS);
        for (((_, kind), _), row) in rows {
            if self.includes(kind, row, phase) {
                self.row(b, bindings, kind, row, phase);
            }
        }
        b.close();
        b.close();
        b.close();
        true
    }

    fn includes(&self, kind: &[u8], row: &c::TaskLine, phase: Phase) -> bool {
        tasks::phase(&row.chip) == Some(phase) && (self.tasks.filter().is_none() || self.tasks.filter() == Some(kind))
    }

    fn row(&self, b: &mut Builder, bindings: &mut Bindings, kind: &[u8], row: &c::TaskLine, phase: Phase) {
        let task = row.chip.task;
        let title = facts::title(&row.chip, self.words);
        b.open(Role::Item);
        b.key(key(123, u64::from(self.project), task));
        let to = bindings.insert(Act::Go { address: Address::Tasks { project: self.project, task: Some(task) } });
        bindings::link(b, &title.words, to);
        b.style(look::TASKS_ROW);
        b.open(Role::Slot);
        b.style(look::TASKS_ROW_TOP);
        self.kind_text(b, kind, kind);
        self.terminal_separator(b);
        text(b, Role::Text, title.style(), &title.words);
        let clock = self.tasks.row_clock(task);
        if let Some(clock) = clock {
            let age = clock.age(row.chip.details.details.phase_since, self.tasks.now());
            self.terminal_separator(b);
            text(b, Role::Text, look::TASKS_AGE, &facts::age(self.words, age));
        }
        b.close();
        let wall = match clock {
            Some(clock) => clock.wall_at(self.tasks.now()),
            None => row.changed,
        };
        let why = facts::why(self, &row.chip, facts::Wait { first: row.wait.as_ref(), on: &row.waits_on }, wall);
        let within = self.piece(task);
        let budgets = super::budgets(self.me);
        let spent = row.budget.numbers.spent;
        if budgets == c::Budgets::Off && why.is_empty() && within.is_empty() {
            b.close();
            b.close();
            return;
        }
        b.open(Role::Slot);
        b.style(look::TASKS_WHY);
        if phase == Phase::Stuck {
            b.style(look::TASKS_SIGNAL);
        }
        let mut joined = false;
        for part in [why.as_ref(), within.as_ref()] {
            if (joined || self.words.shell == Shell::Terminal) && !part.is_empty() {
                self.words.text(b, Word::ToolSeparator, &[]);
            }
            if !part.is_empty() {
                b.text(Run::Plain, part);
                joined = true;
            }
        }
        if budgets == c::Budgets::On && spent > 0 {
            if joined || self.words.shell == Shell::Terminal {
                self.words.text(b, Word::ToolSeparator, &[]);
            }
            self.words.text(b, Word::RowSpent, &[Hole::Number(spent)]);
        }
        b.close();
        b.close();
        b.close();
    }

    fn piece(&self, task: u64) -> Box<[u8]> {
        if let Some(title) = self.piece_title(task) {
            return self.words.say(Word::TasksIn, &[Hole::Name(title)]);
        }
        Box::default()
    }

    fn piece_title(&self, task: u64) -> Option<Box<[u8]>> {
        let (_, parent) = self.tasks.in_piece(task)?;
        let title = crate::common::chat::row_title(parent.title.bytes());
        (!title.is_empty()).then_some(title)
    }

    fn terminal_separator(&self, b: &mut Builder) {
        if self.words.shell == Shell::Terminal {
            self.words.text(b, Word::ToolSeparator, &[]);
        }
    }

    fn kind_text(&self, b: &mut Builder, kind: &[u8], said: &[u8]) {
        b.open(Role::Text);
        b.style(look::TASKS_KIND);
        self.dot(b, kind);
        b.run(Run::Plain, said);
        b.close();
    }

    fn dot(&self, b: &mut Builder, kind: &[u8]) {
        b.style(look::HOME_TILE_KIND);
        if let Some(summary) = self.tasks.summary() {
            for name in &summary.names {
                if name.name.as_ref() == kind
                    && let Some(index) = name.mark.checked_sub(1)
                    && let Some(style) = look::HOME_TILE_KIND_MARKS.get(usize::from(index))
                {
                    b.style(*style);
                    break;
                }
            }
        }
    }

    fn status(&self, b: &mut Builder, word: Word, busy: bool) {
        b.open(Role::Status);
        if busy {
            b.state(State::Busy);
        }
        self.words.text(b, word, &[]);
        b.close();
    }
}

fn totals(summary: &c::ProjectSummary) -> (u64, u64) {
    let mut running = 0_u64;
    for name in &summary.names {
        running = running.saturating_add(u64::from(name.count));
    }
    let [queued, idle, waiting, closing, paused, stuck] =
        [summary.queued, summary.idle, summary.waiting, summary.closing, summary.paused, summary.stuck].map(u64::from);
    (
        running,
        queued
            .saturating_add(idle)
            .saturating_add(waiting)
            .saturating_add(closing)
            .saturating_add(paused)
            .saturating_add(stuck),
    )
}

const fn key(kind: u16, a: u64, b: u64) -> Key {
    Key { owner: look::owner(), kind, a, b }
}

fn text(b: &mut Builder, role: Role, style: Style, words: &[u8]) {
    b.open(role);
    b.style(style);
    b.name(words);
    if role == Role::Text {
        b.run(Run::Plain, words);
    } else {
        b.text(Run::Plain, words);
    }
    b.close();
}

fn button(b: &mut Builder, bindings: &mut Bindings, words: &[u8], act: Act) {
    b.open(Role::Button);
    b.name(words);
    b.bind(bindings.insert(act));
}
