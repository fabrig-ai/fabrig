//! Owner reads and their bounded, exclusive continuations (temper/docs/design/client/pages/piece.md, 4).

use super::{Context, End, newest};
use crate::pages::{self, Request};
use alloc::boxed::Box;
use core::cmp::Reverse;
use jig_client::{Family, Handle, Readable, Readout, contract as c};
use skein_lib::{List, Map, Queue, Wall, bytes::copy_of};
use temper_client_domain_forge::forge::{findings, history};
use temper_client_protocol_wire::{self as wire, v1 as w};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Source {
    Jig,
    Forge(u64),
    Reds,
    Fallback,
}

/// The owner's event identity is scoped to the source task. Red identities
/// additionally distinguish filing and clearing when they have the same wall.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Key {
    pub wall: Reverse<Wall>,
    pub task: u64,
    pub number: u64,
    pub source: Source,
    pub kind: u8,
}

#[derive(Debug)]
pub(super) struct Event {
    pub key: Key,
    pub fact: Fact,
}

#[derive(Debug)]
pub(super) enum Fact {
    Jig(c::TimelineEvent),
    Forge(w::HistoryEvent),
    Red(findings::RedEventKind),
    Fallback(End),
}

impl Event {
    pub(super) const fn is_fallback_end(&self) -> bool {
        match &self.fact {
            Fact::Jig(c::TimelineEvent {
                kind: c::TimelineKind::Ended { ending: c::TimelineEnding::Done }, ..
            })
            | Fact::Fallback(_) => true,
            Fact::Jig(_) | Fact::Forge(_) | Fact::Red(_) => false,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Cursor {
    Jig(Box<[u8]>),
    Forge([u8; 17]),
    Reds(Box<[u8]>),
}

#[derive(Debug)]
#[expect(clippy::partial_pub_fields, reason = "the merge owns heads and handles, the stream owns its cursor")]
pub(super) struct Stream {
    pub source: Source,
    pub handle: Option<Handle>,
    pub rows: Queue<Event>,
    pub ended: bool,
    pub blocked: bool,
    after: Option<Cursor>,
    last: Option<Key>,
}

impl Stream {
    pub(super) fn new(source: Source) -> Self {
        Self { source, handle: None, rows: Queue::uncapped(), ended: false, blocked: false, after: None, last: None }
    }

    pub(super) fn head(&self) -> Option<&Event> {
        self.rows.iter().next()
    }

    pub(super) fn read(&mut self, context: &Context, next: &mut u64, out: &mut Queue<Request>) {
        let Some(read) = self.source.read(context, self.after.as_ref()) else {
            self.finish_page(None);
            return;
        };
        let handle = pages::handle(next);
        self.handle = Some(handle);
        out.push(Request::Client(jig_client::Event::Read { handle, read }));
    }

    fn valid(&mut self, rows: &List<Event>, after: Option<&Cursor>) -> bool {
        if after.is_some() && self.after.as_ref() == after {
            return false;
        }
        let mut last = self.last;
        for row in rows {
            if let Some(key) = last
                && key >= row.key
            {
                return false;
            }
            last = Some(row.key);
        }
        self.last = last;
        true
    }

    pub(super) fn finish_page(&mut self, after: Option<Cursor>) {
        self.ended = after.is_none();
        self.after = after;
    }

    const fn continuation(&self) -> bool {
        self.after.is_some()
    }
}

#[derive(Debug)]
pub(super) enum Reply {
    Page { rows: List<Event>, after: Option<Cursor> },
    Unavailable,
    Busy,
    Expired,
}

impl Source {
    fn read(self, context: &Context, after: Option<&Cursor>) -> Option<Readable> {
        let project = context.project;
        let bytes = match self {
            Self::Jig => {
                let after = match after {
                    None => None,
                    Some(Cursor::Jig(cursor)) => Some(cursor.clone()),
                    Some(Cursor::Forge(_) | Cursor::Reds(_)) => return None,
                };
                return Some(Readable::Jig(c::Read::Timeline { task: context.task, after }));
            }
            Self::Forge(task) => {
                let after = match after {
                    None => None,
                    Some(Cursor::Forge(cursor)) => Some(*cursor),
                    Some(Cursor::Jig(_) | Cursor::Reds(_)) => return None,
                };
                history::change_wall_read(project, task, after)?
            }
            Self::Reds => {
                let after = match after {
                    None => None,
                    Some(Cursor::Reds(cursor)) => Some(cursor.clone()),
                    Some(Cursor::Jig(_) | Cursor::Forge(_)) => return None,
                };
                findings::red_history_read(project, context.task, after)?
            }
            Self::Fallback => return None,
        };
        Some(Readable::Family {
            scope: c::Scope::Project(project),
            window: c::Window { rows: 0, after: None },
            record: Family { family: wire::FORGE, version: wire::CLIENT_VERSION, bytes },
        })
    }

    pub(super) fn reply(self, page: &Readout, context: &Context, stream: &mut Stream) -> Reply {
        let reply = match page {
            Readout::Jig(c::ReadResult::Value(c::ReadValue::Timeline(page))) if self == Self::Jig => {
                self.jig(page, context)
            }
            Readout::Jig(c::ReadResult::None(c::ReadNone::Gone)) if stream.continuation() => Reply::Expired,
            Readout::Limit | Readout::Jig(c::ReadResult::None(c::ReadNone::Busy | c::ReadNone::Unreachable)) => {
                Reply::Busy
            }
            Readout::Family { family: wire::FORGE, record: Some(bytes) } => match self {
                Self::Forge(task) => self.forge(bytes, context, task, stream.continuation()),
                Self::Reds => self.reds(bytes, context.task, stream.continuation()),
                Self::Jig | Self::Fallback => Reply::Unavailable,
            },
            Readout::Jig(_) | Readout::Family { .. } | Readout::NotServed { .. } => Reply::Unavailable,
        };
        if let Reply::Page { rows, after } = &reply
            && !stream.valid(rows, after.as_ref())
        {
            return if stream.continuation() { Reply::Expired } else { Reply::Unavailable };
        }
        reply
    }

    fn jig(self, page: &c::TimelinePage, context: &Context) -> Reply {
        let mut rows = List::with_capacity(page.events.len());
        for event in &page.events {
            if event.task.task == 0 {
                continue;
            }
            let own = event.task.task == context.task;
            let visible = match &event.kind {
                c::TimelineKind::Made { .. }
                | c::TimelineKind::Delegated { .. }
                | c::TimelineKind::Words { .. }
                | c::TimelineKind::Amended { .. }
                | c::TimelineKind::Held { .. }
                | c::TimelineKind::Released { .. } => own,
                // Jig supplies only direct public lifecycle, and visible
                // needs at any depth. A retained row can lack a current link.
                c::TimelineKind::FirstStart
                | c::TimelineKind::Ended { .. }
                | c::TimelineKind::NeedAsked { .. }
                | c::TimelineKind::NeedAnswered { .. } => true,
            };
            if visible {
                let key = self.key(event.at, event.task.task, event.number, 0);
                rows.push(Event { key, fact: Fact::Jig(event.clone()) }).expect("subset of the Jig page");
            }
        }
        let after = match &page.next {
            Some(cursor) => Some(Cursor::Jig(copy_of(cursor))),
            None => None,
        };
        Reply::Page { rows, after }
    }

    fn forge(self, bytes: &[u8], context: &Context, task: u64, continuation: bool) -> Reply {
        let page = match history::decode(bytes) {
            Some(w::HistoryReply::Page(page)) => page,
            Some(w::HistoryReply::Gone(_)) if continuation => return Reply::Expired,
            Some(w::HistoryReply::Busy) => return Reply::Busy,
            Some(w::HistoryReply::Gone(_)) | None => return Reply::Unavailable,
        };
        let mut rows = List::with_capacity(page.events.len());
        for event in page.events.into_boxed() {
            if event.project != context.project || event.change != task {
                return Reply::Unavailable;
            }
            if super::projection::forge_line(&event.what, task == context.task) {
                let key = self.key(Wall::from_nanos(event.at), task, event.number, 0);
                rows.push(Event { key, fact: Fact::Forge(event) }).expect("subset of the forge page");
            }
        }
        let after = match page.after {
            Some(after) => Some(Cursor::Forge(after)),
            None => None,
        };
        Reply::Page { rows, after }
    }

    fn reds(self, bytes: &[u8], task: u64, continuation: bool) -> Reply {
        let page = match findings::decode_red_history(bytes) {
            Some(Ok(page)) => page,
            Some(Err(findings::RedHistoryRefusal::Stale)) if continuation => return Reply::Expired,
            // A fresh history can be temporarily refused under contention by the owner.
            Some(Err(findings::RedHistoryRefusal::Refused | findings::RedHistoryRefusal::Stale)) | None => {
                return Reply::Unavailable;
            }
        };
        let mut rows = List::uncapped();
        for event in page.events {
            let kind = match event.kind {
                findings::RedEventKind::Filed { .. } => 0,
                findings::RedEventKind::Cleared => 1,
            };
            let key = self.key(event.at, task, u64::from(event.finding), kind);
            rows.push(Event { key, fact: Fact::Red(event.kind) }).expect("bounded red page");
        }
        let after = match page.next {
            Some(next) => Some(Cursor::Reds(next)),
            None => None,
        };
        Reply::Page { rows, after }
    }

    const fn key(self, wall: Wall, task: u64, number: u64, kind: u8) -> Key {
        Key { wall: newest(wall), task, number, source: self, kind }
    }
}

pub(super) fn fallback(context: &Context) -> Stream {
    let mut ordered = Map::uncapped();
    for (task, subject) in &context.direct {
        if let Some(end) = subject.end
            && let Some(at) = end.at
        {
            ordered.insert(Source::Fallback.key(at, *task, u64::MAX, 0), end).expect("one local end");
        }
    }
    if let Some(end) = context.head.end
        && let Some(at) = end.at
    {
        ordered.insert(Source::Fallback.key(at, context.task, u64::MAX, 0), end).expect("head's local end");
    }
    let mut stream = Stream::new(Source::Fallback);
    // Map iteration is key order, the same exclusive order as the owner pages.
    for (key, end) in &ordered {
        stream.rows.push(Event { key: *key, fact: Fact::Fallback(*end) });
    }
    stream.finish_page(None);
    stream
}
