//! Live workers of the Work page, in the census' order and words (temper/docs/design/client/pages/piece.md, 2).
use super::{Census, facts, key, list, text};
use crate::{
    bindings::{self, Bindings},
    look,
    words::{Word, Words},
};
use jig_client::contract as c;
use skein_lib::Map;
use skein_ui::{Builder, Role, Run, phrases::Hole};
use temper_client_domain::{
    address::{self, TasksView, tasks_kind_key, tasks_state_name},
    pages::{
        Act,
        tasks::{self, Phase},
        work::piece::Piece,
    },
};

pub(in crate::pages) fn draw(
    b: &mut Builder,
    piece: &Piece,
    project: u32,
    words: &Words,
    bindings: &mut Bindings,
    me: Option<&c::Me>,
) {
    let Some(tasks) = piece.live() else { return };
    let Some(window) = tasks.rows() else { return };
    let mut rows = Map::uncapped();
    for row in window {
        if !tasks.in_work(row) {
            continue;
        }
        let Some(kind) = tasks::kind(&row.chip, me) else { continue };
        let Some(phase) = tasks::phase(&row.chip) else { continue };
        let order = (list::phase_index(phase), tasks_kind_key(kind), row.chip.task);
        rows.insert(order, (row, kind, phase)).expect("work rows fit");
    }
    if rows.is_empty() {
        return;
    }
    let title = words.say(Word::PieceLiveCount, &[Hole::Number(u64::from(rows.len()))]);
    super::super::work::section(b, words, &title, Some(&words.say(Word::PieceLive, &[])), None);
    b.close();
    b.style(look::PIECE_LIVE);
    b.open(Role::Slot);
    b.style(look::FLIGHT_ROWS);
    let view = Census { tasks, words, me, project, addressed: &TasksView::all() };
    for (_, (row, kind, phase)) in &rows {
        view.work_row(b, bindings, piece.number(), row, kind, *phase);
    }
    b.close();
    b.close();
}

impl Census<'_> {
    fn work_row(
        &self,
        b: &mut Builder,
        bindings: &mut Bindings,
        work: u64,
        row: &c::TaskLine,
        kind: &[u8],
        phase: Phase,
    ) {
        let task = row.chip.task;
        b.open(Role::Slot);
        b.style(look::FLIGHT_LINE);
        b.key(key(362, u64::from(self.project), task));
        b.open(Role::Text);
        b.style(look::FLIGHT_TAG);
        b.style(look::FLIGHT_RECIPE);
        b.style(look::PIECE_KIND);
        self.dot(b, kind);
        b.run(Run::Plain, kind);
        b.close();
        b.open(Role::Slot);
        b.style(look::FLIGHT_NAME);
        let title = facts::live_title(self, row, work);
        if let Some(me) = self.me
            && address::project_name(me, row.project).is_some()
        {
            bindings::link(
                b,
                &title.words,
                bindings.insert(Act::Go { address: tasks::detail_address(row.project, task) }),
            );
            b.text(Run::Plain, &title.words);
        } else {
            b.open(Role::Text);
            b.run(Run::Plain, &title.words);
        }
        b.style(look::FLIGHT_LINK);
        b.style(title.style());
        b.hint(&title.words);
        b.close();
        let clock = self.tasks.row_clock(task);
        let now = self.tasks.now();
        let wall = match clock {
            Some(clock) => clock.wall_at(now),
            None => row.changed,
        };
        let why = facts::live_why(self, row, wall, &title.words);
        if !why.is_empty() {
            text(b, Role::Text, look::PIECE_WHY, &why);
        }
        b.close();
        if let Some(clock) = clock {
            let age = clock.age(row.chip.details.details.phase_since, now);
            super::super::work::flight::count_cell(b, &facts::age(self.words, age));
        }
        b.open(Role::Text);
        b.style(look::FLIGHT_STATE);
        match phase {
            Phase::Running => {}
            Phase::Stuck => b.style(look::FLIGHT_SIGNAL),
            Phase::Queued | Phase::Idle | Phase::Waiting | Phase::Closing | Phase::Paused => {
                b.style(look::FLIGHT_MUTED);
            }
        }
        b.run(Run::Plain, tasks_state_name(phase));
        b.close();
        b.close();
    }
}
