//! A task document read once for a shown card, filter or requester (client/pages/needs-you.md, 1).
use super::{Request, activity, handle};
use alloc::boxed::Box;
use jig_client::{Client, Handle, Readable, Told, contract as c};
use skein_lib::{Queue, Time};

#[derive(Clone, Debug)]
#[expect(clippy::partial_pub_fields, reason = "only the reader distinguishes a missing task from an unfinished read")]
pub struct TaskRead {
    pub number: u64,
    pub handle: Handle,
    pub document: Option<Box<c::Task>>,
    end: End,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum End {
    Out,
    Absent,
    Failed,
}

impl TaskRead {
    pub(crate) fn new(number: u64, next: &mut u64, out: &mut Queue<Request>) -> Self {
        let handle = handle(*next);
        *next = next.checked_add(1).expect("page handles fit");
        out.push(Request::Client(jig_client::Event::Read {
            handle,
            read: Readable::Jig(c::Read::Task { task: number }),
        }));
        Self { number, handle, document: None, end: End::Out }
    }
    pub(super) const fn answered(&self) -> bool {
        match self.end {
            End::Absent => true,
            End::Out | End::Failed => self.document.is_some(),
        }
    }
    pub(super) fn failed(&self) -> bool {
        self.document.is_none() && self.end != End::Out
    }
    pub(crate) fn told(&mut self, told: &Told) -> bool {
        if let Told::Page { handle, page } = told
            && *handle == self.handle
        {
            self.document = match super::super::decided::task_read(page, self.number) {
                Some((task, _)) => Some(Box::new(task.clone())),
                None => None,
            };
            self.end =
                if let jig_client::Readout::Jig(c::ReadResult::None(c::ReadNone::Unknown | c::ReadNone::Gone)) = page {
                    End::Absent
                } else if self.document.is_some() || super::super::launchpad::interrupted(page) {
                    End::Out
                } else {
                    End::Failed
                };
            return true;
        }
        false
    }
    pub(crate) fn leave(&self, out: &mut Queue<Request>) {
        out.push(Request::Client(jig_client::Event::Unwatch { handle: self.handle }));
    }
}

/// The original asker of the addressed card, with the ordinary read's transient backoff.
#[derive(Debug)]
pub(super) struct Asker {
    project: u32,
    task: u64,
    handle: Handle,
    asking: activity::Asking,
    document: Option<Box<c::Task>>,
}

impl Asker {
    pub(super) fn new(project: u32, task: u64, handle: Handle, out: &mut Queue<Request>) -> Self {
        let mut asking = activity::Asking::new();
        asking.ask(handle, c::Read::Task { task }, out);
        Self { project, task, handle, asking, document: None }
    }

    pub(super) const fn target(&self) -> (u32, u64) {
        (self.project, self.task)
    }

    pub(super) fn document(&self) -> Option<&c::Task> {
        self.document.as_deref()
    }

    pub(super) fn told(&mut self, client: &Client, now: Time, told: &Told) -> bool {
        if let Told::Page { handle, page } = told
            && *handle == self.handle
            && self.asking.reading()
        {
            if activity::read_end(client, page).transient() {
                self.asking.ended(now);
            } else {
                self.asking.answered();
                if let Some((task, _)) = super::super::decided::task_read(page, self.task)
                    && task.chip.task == self.task
                    && task.project == self.project
                {
                    self.document = Some(Box::new(task.clone()));
                }
            }
            return true;
        }
        false
    }

    pub(super) const fn next_deadline(&self) -> Option<Time> {
        self.asking.next_deadline()
    }

    pub(super) fn fire(&mut self, now: Time, out: &mut Queue<Request>) {
        self.asking.fire(now, self.handle, out);
    }

    pub(super) fn leave(&self, out: &mut Queue<Request>) {
        if self.asking.reading() {
            out.push(Request::Client(jig_client::Event::Unwatch { handle: self.handle }));
        }
    }
}
