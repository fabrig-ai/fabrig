//! Home and Work share the branch status watch; only Home opens a sitting (temper/docs/design/client/pages/work.md, 1).
use super::super::Request;
use crate::{forge, owner::Owner};
use alloc::boxed::Box;
use jig_client::{Client, Event, Handle, Latest, Told};
use skein_lib::{Queue, Wall};

#[derive(Debug)]
pub(in crate::pages) struct BranchWatch {
    project: u32,
    handle: Option<Handle>,
    branch: Option<Branch>,
}

#[derive(Debug)]
pub struct Branch {
    pub name: Box<[u8]>,
    pub last_main: Option<Wall>,
    pub red: bool,
}

impl BranchWatch {
    pub fn open(project: u32, limits: forge::Limits, next: &mut u64, out: &mut Queue<Request>) -> Self {
        let handle = if let Some(subject) = forge::status::watch(project, &limits) {
            let handle = Handle { asker: Owner::Pages.asker(), number: *next };
            *next = next.checked_add(1).expect("page handles fit");
            out.push(Request::Client(Event::Watch { handle, subject }));
            Some(handle)
        } else {
            None
        };
        Self { project, handle, branch: None }
    }

    pub const fn handle(&self) -> Option<Handle> {
        self.handle
    }

    pub const fn branch(&self) -> Option<&Branch> {
        self.branch.as_ref()
    }

    pub fn told(&mut self, told: &Told, client: &Client, limits: forge::Limits, out: &mut Queue<Request>) -> bool {
        if let Told::Changed { handle } = told
            && Some(*handle) == self.handle
        {
            self.branch = None;
            if let Some(document) = client.document(*handle)
                && document.too_large.is_none()
                && let Some(Latest::Family(record)) = document.latest
                && let Some(status) = forge::status::document(record, limits)
                && status.project == self.project
            {
                self.branch = Some(Branch {
                    name: status.branch,
                    last_main: match status.last_main {
                        Some(at) => Some(Wall::from_nanos(at)),
                        None => None,
                    },
                    red: status.red,
                });
            }
            return true;
        }
        if let Told::Ended { handle, .. } = told
            && Some(*handle) == self.handle
        {
            self.leave(out);
            self.branch = None;
            return true;
        }
        false
    }

    pub fn leave(&mut self, out: &mut Queue<Request>) {
        if let Some(handle) = self.handle.take() {
            out.push(Request::Client(Event::Unwatch { handle }));
        }
    }
}
