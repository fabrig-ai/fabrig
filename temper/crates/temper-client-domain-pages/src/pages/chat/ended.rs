//! The chat's ended direct delegates (temper/docs/design/client/tui/pages/waiting.md, 3).
use super::{Chat, Request, handle, unwatch};
use crate::pages::ended::EndedRead;
use jig_client::{Client, Handle, Readable, Readout, Told, Watchable, contract as c};
use skein_lib::{List, Queue};

#[derive(Debug)]
pub(super) struct Ended {
    handle: Handle,
    query: c::TaskQuery,
    window: u32,
    read: EndedRead,
    rows: Option<List<c::TaskLine>>,
}

impl Chat {
    /// The chat's ended direct delegates, newest ended first, once the TUI's read answers.
    #[must_use]
    pub fn ended_delegates<'a>(&'a self, _client: &'a Client) -> Option<&'a [c::TaskLine]> {
        Some(self.ended.as_ref()?.rows.as_ref()?.as_slice())
    }

    pub(in crate::pages) fn watch_ended(&mut self, project: u32, window: u32, out: &mut Queue<Request>) {
        if self.ended.is_some() {
            return;
        }
        let handle = handle(self.next);
        self.next = self.next.checked_add(1).expect("chat handles fit");
        let query = c::TaskQuery {
            project: Some(project),
            requester: Some(c::Requester::Task(self.task)),
            phase: Some(c::PhaseClass::Ended),
            order: c::QueryOrder::Ended,
            root: None,
            parent: None,
            label: None,
            executor: None,
            tracked: None,
            work_roots: false,
            parts: List::with_capacity(0),
        };
        out.push(Request::Client(jig_client::Event::Watch {
            handle,
            subject: Watchable::Jig(c::Subject::Tasks { query: query.clone(), window }),
        }));
        self.ended = Some(Ended { handle, query, window, read: EndedRead::new(), rows: None });
    }
}

impl Ended {
    pub(super) const fn reading(&self) -> bool {
        self.read.reading()
    }

    pub(super) fn leave(&self, out: &mut Queue<Request>) {
        // Both the watch and any outstanding page read use this handle.
        unwatch(self.handle, out);
    }

    pub(super) fn told(&mut self, client: &Client, told: Told, out: &mut Queue<Request>) -> Option<Told> {
        match told {
            Told::Changed { handle } if handle == self.handle => {
                // The watch carries the ended index's mark, not its stored rows.
                if self.read.changed(client, self.handle) {
                    self.read_page(out);
                }
                None
            }
            Told::Page { handle, page } if handle == self.handle => {
                let again = if let Readout::Jig(c::ReadResult::Value(c::ReadValue::Tasks(page))) = page {
                    self.rows = match page.ended {
                        c::EndedGroup::Rows { mut rows, .. } => {
                            rows.truncate(rows.len().min(self.window));
                            Some(rows)
                        }
                        c::EndedGroup::None => Some(List::with_capacity(0)),
                    };
                    self.read.answered(Some(page.ended_mark))
                } else {
                    self.read.answered(None)
                };
                if again {
                    self.read_page(out);
                }
                None
            }
            Told::Ended { handle, .. } if handle == self.handle => None,
            Told::Changed { .. }
            | Told::Page { .. }
            | Told::Ended { .. }
            | Told::Link { .. }
            | Told::Text { .. }
            | Told::Pending { .. }
            | Told::Kept { .. }
            | Told::Dropped { .. }
            | Told::Answered { .. } => Some(told),
        }
    }

    fn read_page(&mut self, out: &mut Queue<Request>) {
        self.read.start();
        out.push(Request::Client(jig_client::Event::Read {
            handle: self.handle,
            read: Readable::Jig(c::Read::Tasks { query: self.query.clone(), live: None, ended: None }),
        }));
    }
}
