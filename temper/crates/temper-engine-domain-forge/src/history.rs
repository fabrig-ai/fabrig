//! The one event writer (temper/docs/design/domain/landing-history.md, 3.1).
use crate::{Domain, Key, Request, Stored};
use alloc::boxed::Box;
use skein_lib::{List, Queue, Wall};
pub use temper_engine_domain_forge_vocabulary::history::*;

impl Domain {
    /// Save an event and its indexes in the caller's decision. No event is retained.
    #[expect(clippy::too_many_lines, reason = "one atomic event and its history indexes and landing timestamp")]
    pub fn write_event(&mut self, wall: Wall, change: u64, step: Step, out: &mut Queue<Request>) -> Option<u64> {
        let mut row = self.changes.get(&change)?.clone();
        if row.frozen() && !after_end(&row, &step) {
            return None;
        }
        let project = self.repository(row.repository)?.project;
        let mut history = match self.history_projects.get(&project) {
            Some(row) => row.clone(),
            None => Project {
                project,
                next: 1,
                kept: 0,
                whole_since: None,
                marks: Box::new([]),
                sweeping: None,
                removing: false,
            },
        };
        let number = history.next;
        history.next = number.checked_add(1).expect("history event numbers fit u64");
        history.kept = history.kept.checked_add(1).expect("history event count fits u64");
        let hour =
            Wall::from_nanos(wall.as_nanos().checked_div(HOUR_NS).expect("nonzero hour").saturating_mul(HOUR_NS));
        let mut marked = false;
        for mark in &history.marks {
            marked |= mark.hour == hour;
        }
        if !marked {
            let mut marks = List::with_capacity(MARKS);
            let full = history.marks.len() >= usize::try_from(MARKS).expect("marks bound fits usize");
            for (index, mark) in history.marks.iter().enumerate() {
                if full && index == 0 {
                    continue;
                }
                marks.push(*mark).expect("bounded history marks");
            }
            marks.push(Mark { hour, first: number }).expect("room for hour mark");
            history.marks = marks.into_boxed();
        }
        let Step { what, landing, head, base, operation, attempt, source_at } = step;
        let (operation, attempt) = match operation {
            Operation::Own => (number, 0),
            Operation::Of(operation) => (operation, attempt),
        };
        save(
            out,
            Stored::HistoryEvent(Event {
                project,
                number,
                at: wall,
                source_at,
                change,
                repository: row.repository,
                landing,
                head,
                base,
                operation,
                attempt,
                what,
            }),
        );
        save(
            out,
            Stored::HistoryChange(ChangeIndex {
                project,
                change,
                number,
                landing: match landing {
                    Some(landing) => Some(landing.task),
                    None => None,
                },
            }),
        );
        if let Some(landing) = landing {
            if let Some(row) = self.landing.rows.get_mut(&landing.task) {
                row.last_event = Some(wall);
                let row = row.clone();
                crate::landing::save_row(self, wall, row, out);
            }
            save(out, Stored::HistoryLanding(LandingIndex { project, landing: landing.task, number, change }));
        }
        if let Some(previous) = row.history {
            out.push(Request::Erase { key: Key::HistoryLast { project, number: previous.last, change } });
        }
        save(out, Stored::HistoryLast(Last { project, number, change, at: wall }));
        save(out, Stored::HistoryProject(history.clone()));
        self.history_projects.insert(project, history).expect("one history row per project");
        let mut changed = row.history.unwrap_or(ChangeHistory {
            last: number,
            ready: None,
            queued: None,
            paused: None,
            held: None,
            landing_held: None,
            delivered: None,
        });
        changed.last = number;
        row.history = Some(changed);
        self.changes.insert(change, row.clone()).expect("existing change row");
        crate::domain::save_change(self, out, row);
        sweep::written(self, project, wall, out);
        Some(number)
    }
}

// The ending step writes its own end; interval writers pair and retire their open starts.
// After its end, only verification and those interval ends remain (landing-history.md, 2.2).
fn after_end(row: &crate::ChangeRow, step: &Step) -> bool {
    match step.what {
        What::Landed
        | What::Ended { .. }
        | What::JobEnded { .. }
        | What::Answered { .. }
        | What::Released { .. }
        | What::RoundEnded { .. }
        | What::LandingEnded { .. } => true,
        What::After { .. } => crate::domain::landed_commit(&row.change.state).is_some(),
        What::Recorded { .. } => {
            crate::domain::landed_commit(&row.change.state).is_some()
                && match step.operation {
                    Operation::Of(number) => row.pull == Some(number),
                    Operation::Own => false,
                }
        }
        What::Ready
        | What::Unready { .. }
        | What::Joined { .. }
        | What::Departed { .. }
        | What::Selected
        | What::Update { .. }
        | What::Updated { .. }
        | What::Job { .. }
        | What::Conflict { .. }
        | What::Settled { .. }
        | What::Asked { .. }
        | What::Pushed
        | What::Delivered { .. }
        | What::Paused { .. }
        | What::Resumed
        | What::Formed { .. }
        | What::Gate { .. }
        | What::GateEnded { .. }
        | What::Proved { .. }
        | What::Search
        | What::Searched { .. }
        | What::Probe
        | What::ProbeEnded { .. }
        | What::Turn { .. }
        | What::Held { .. } => false,
    }
}

fn save(out: &mut Queue<Request>, record: Stored) {
    out.push(Request::Save { record, release: None, read_afresh: None });
}

pub(crate) mod read;
pub(crate) mod sweep;
