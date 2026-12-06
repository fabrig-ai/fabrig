//! The Work page's inputs and their continuations (temper/docs/design/client/pages/piece.md, 4).

use super::{Context, End, Kind};
use crate::pages::{self, Request};
use alloc::boxed::Box;
use core::cmp::Reverse;
use jig_client::{Family, Readable, Readout, contract as c};
use skein_lib::{List, Map, Queue, Wall};
use temper_client_domain_forge::forge::history;
use temper_client_protocol_wire::{self as wire, v1 as w};

const HISTORY_PAGES: u8 = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Source {
    Jig,
    Document,
    Forge,
    Findings,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Key {
    pub wall: Reverse<Wall>,
    pub task: u64,
    pub source: Source,
    pub number: u64,
    pub kind: u8,
}

impl Source {
    pub(super) const fn key(self, wall: Wall, task: u64, number: u64, kind: u8) -> Key {
        Key { wall: Reverse(wall), task, source: self, number, kind }
    }
}

#[derive(Debug)]
pub(super) enum Fact {
    Jig(c::TimelineEvent),
    Made(Kind),
    End { end: End, closed_by: Option<u64> },
    Forge(w::HistoryEvent),
    RedFiled(Option<u32>),
    RedCleared,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::pages::work::piece) struct Red {
    pub number: u32,
    pub at: Wall,
    pub tests: Option<u32>,
    pub cleared: Option<Wall>,
}

pub(super) fn local(context: &Context) -> Map<Key, Fact> {
    let mut facts = Map::uncapped();
    let key = Source::Document.key(context.made_at, context.task, 0, 0);
    facts.insert(key, Fact::Made(context.making.clone())).expect("piece making");
    for (task, subject) in core::iter::once((&context.task, &context.head)).chain(context.direct.iter()) {
        if let Some(end) = subject.end
            && let Some(at) = end.at
        {
            let key = Source::Document.key(at, *task, 1, 0);
            facts.insert(key, Fact::End { end, closed_by: subject.closed_by }).expect("one document end per task");
        }
    }
    for row in &context.reds {
        let number = u64::from(row.number);
        let key = Source::Findings.key(row.at, context.task, number, 0);
        facts.insert(key, Fact::RedFiled(row.tests)).expect("piece red filing");
        if let Some(at) = row.cleared {
            let key = Source::Findings.key(at, context.task, number, 1);
            facts.insert(key, Fact::RedCleared).expect("piece red clearing");
        }
    }
    facts
}

#[derive(Debug)]
pub(super) struct Jig {
    pub handle: Option<jig_client::Handle>,
    pub blocked: bool,
    pub started: bool,
    pub after: Option<Box<[u8]>>,
    pub oldest: Option<Key>,
}

impl Jig {
    pub(super) const fn new() -> Self {
        Self { handle: None, blocked: false, started: false, after: None, oldest: None }
    }

    pub(super) fn read(&mut self, task: u64, next: &mut u64, out: &mut Queue<Request>) {
        if self.handle.is_none() && !self.blocked {
            self.started = true;
            self.handle = Some(pages::read(c::Read::Timeline { task, after: self.after.clone() }, next, out));
        }
    }

    pub(super) fn retry(&mut self) {
        if self.blocked {
            self.blocked = false;
            self.started = false;
        }
    }

    pub(super) fn page(&mut self, page: &Readout, task: u64, facts: &mut Map<Key, Fact>) {
        self.handle = None;
        if busy(page) {
            self.blocked = true;
            return;
        }
        let Readout::Jig(c::ReadResult::Value(c::ReadValue::Timeline(page))) = page else {
            // A refused continuation leaves the known rows in place until refresh.
            self.after = None;
            return;
        };
        for event in &page.events {
            let key = Source::Jig.key(event.at, event.task.task, event.number, 0);
            self.oldest = Some(match self.oldest {
                Some(held) => held.max(key),
                None => key,
            });
            if event.task.task == 0 {
                continue;
            }
            let visible = match &event.kind {
                c::TimelineKind::Made { .. } | c::TimelineKind::Ended { .. } => false,
                c::TimelineKind::Delegated { .. }
                | c::TimelineKind::Words { .. }
                | c::TimelineKind::Amended { .. }
                | c::TimelineKind::Held { .. }
                | c::TimelineKind::Released { .. } => event.task.task == task,
                // Jig admits only direct first starts, and authorized needs at any depth.
                c::TimelineKind::FirstStart
                | c::TimelineKind::NeedAsked { .. }
                | c::TimelineKind::NeedAnswered { .. } => true,
            };
            if visible {
                facts.insert(key, Fact::Jig(event.clone())).expect("Jig fact");
            }
        }
        if self.after == page.next {
            self.after = None;
        } else {
            self.after.clone_from(&page.next);
        }
    }
}

#[derive(Debug)]
#[expect(clippy::partial_pub_fields, reason = "the build owns admission; Forge owns the continuation")]
pub(super) struct Forge {
    pub handle: Option<jig_client::Handle>,
    pub blocked: bool,
    changes: List<u64>,
    index: u32,
    pages: u8,
    after: Option<[u8; 17]>,
}

impl Forge {
    pub(super) fn new(context: &Context) -> Self {
        let mut changes = List::uncapped();
        if context.head.forge {
            changes.push(context.task).expect("piece change");
        }
        for (task, subject) in &context.direct {
            if subject.forge {
                changes.push(*task).expect("direct change");
            }
        }
        Self { handle: None, blocked: false, changes, index: 0, pages: 0, after: None }
    }

    /// Admit just one history read at a time; each change is read to its end.
    pub(super) fn load(&mut self, project: u32, next: &mut u64, out: &mut Queue<Request>) -> bool {
        while let Some(task) = self.changes.get(self.index) {
            if self.handle.is_none() && !self.blocked {
                if let Some(bytes) = history::change_read(project, *task, self.after) {
                    let handle = pages::handle(next);
                    self.handle = Some(handle);
                    let read = Readable::Family {
                        scope: c::Scope::Project(project),
                        window: c::Window { rows: 0, after: None },
                        record: Family { family: wire::FORGE, version: wire::CLIENT_VERSION, bytes },
                    };
                    out.push(Request::Client(jig_client::Event::Read { handle, read }));
                } else {
                    self.finish_change();
                    continue;
                }
            }
            return true;
        }
        false
    }

    pub(super) fn page(&mut self, page: &Readout, context: &Context, facts: &mut Map<Key, Fact>) {
        self.handle = None;
        let task = *self.changes.get(self.index).expect("a pending change history");
        if busy(page) {
            self.blocked = true;
            return;
        }
        if let Readout::Family { family: wire::FORGE, record: Some(bytes) } = page {
            match history::decode(bytes) {
                Some(w::HistoryReply::Busy) => {
                    self.blocked = true;
                    return;
                }
                Some(w::HistoryReply::Page(page)) => {
                    for event in page.events.into_boxed() {
                        if event.project == context.project
                            && event.change == task
                            && super::projection::forge_line(&event.what, task == context.task)
                        {
                            let key = Source::Forge.key(Wall::from_nanos(event.at), task, event.number, 0);
                            facts.insert(key, Fact::Forge(event)).expect("change history fact");
                        }
                    }
                    self.pages = self.pages.saturating_add(1);
                    if self.pages < HISTORY_PAGES && page.after.is_some() && page.after != self.after {
                        self.after = page.after;
                        return;
                    }
                }
                Some(w::HistoryReply::Gone(_)) | None => {}
            }
        }
        self.finish_change();
    }

    fn finish_change(&mut self) {
        self.index = self.index.checked_add(1).expect("change list position");
        self.pages = 0;
        self.after = None;
    }
}

fn busy(page: &Readout) -> bool {
    match page {
        Readout::Limit | Readout::Jig(c::ReadResult::None(c::ReadNone::Busy | c::ReadNone::Unreachable)) => true,
        Readout::Jig(_) | Readout::Family { .. } | Readout::NotServed { .. } => false,
    }
}
