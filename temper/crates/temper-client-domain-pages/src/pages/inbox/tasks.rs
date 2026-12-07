//! A task document read once for a shown card, filter or requester (client/pages/needs-you.md, 1).
use super::{Request, handle};
use alloc::boxed::Box;
use jig_client::{Handle, Readable, Told, contract as c};
use skein_lib::Queue;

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
