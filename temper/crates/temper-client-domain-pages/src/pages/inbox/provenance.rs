//! The addressed card's independent part read (temper/docs/design/client/forge/parts.md, 5).
use super::{Request, client};
use alloc::boxed::Box;
use jig_client::{Event, Handle, Told};
use skein_lib::Queue;
use temper_client_domain_forge::parts;
use temper_client_protocol_wire::v1::NeedPart;

#[derive(Debug)]
pub(super) struct Read {
    pub task: u64,
    pub project: u32,
    pub part: Option<Box<NeedPart>>,
    pub pending: Option<Handle>,
}

impl Read {
    pub(super) fn new(task: u64, project: u32, handle: Handle, out: &mut Queue<Request>) -> Self {
        client(out, Event::Read { handle, read: parts::read_need(project, task) });
        Self { task, project, part: None, pending: Some(handle) }
    }

    pub(super) fn told(&mut self, told: &Told) -> bool {
        let Some(waiting) = self.pending else { return false };
        if let Told::Page { handle, page } = told
            && *handle == waiting
        {
            self.pending = None;
            if let Some(part) = parts::need_answer(page) {
                self.part = Some(Box::new(part));
            }
            return true;
        }
        false
    }

    pub(super) fn leave(&self, out: &mut Queue<Request>) {
        if let Some(handle) = self.pending {
            client(out, Event::Unwatch { handle });
        }
    }
}
