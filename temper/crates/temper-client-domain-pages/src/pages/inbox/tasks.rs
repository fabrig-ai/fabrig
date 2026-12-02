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
    absent: bool,
}
impl TaskRead {
    pub(crate) fn new(number: u64, next: &mut u64, out: &mut Queue<Request>) -> Self {
        let handle = handle(*next);
        *next = next.checked_add(1).expect("page handles fit");
        out.push(Request::Client(jig_client::Event::Read {
            handle,
            read: Readable::Jig(c::Read::Task { task: number }),
        }));
        Self { number, handle, document: None, absent: false }
    }
    pub(super) const fn answered(&self) -> bool {
        self.document.is_some() || self.absent
    }
    pub(crate) fn told(&mut self, told: &Told) -> bool {
        if let Told::Page { handle, page } = told
            && *handle == self.handle
        {
            self.absent = absent(page);
            self.document = match super::super::decided::task_read(page, self.number) {
                Some((task, _)) => Some(Box::new(task.clone())),
                None => None,
            };
            return true;
        }
        false
    }
    pub(crate) fn leave(&self, out: &mut Queue<Request>) {
        out.push(Request::Client(jig_client::Event::Unwatch { handle: self.handle }));
    }
}
fn absent(page: &jig_client::Readout) -> bool {
    let jig_client::Readout::Jig(c::ReadResult::None(why)) = page else { return false };
    match why {
        c::ReadNone::Unknown | c::ReadNone::Gone => true,
        c::ReadNone::TooLarge { .. }
        | c::ReadNone::TooLinked { .. }
        | c::ReadNone::Malformed
        | c::ReadNone::Refused
        | c::ReadNone::Unreachable
        | c::ReadNone::Busy
        | c::ReadNone::SignedOut => false,
    }
}
