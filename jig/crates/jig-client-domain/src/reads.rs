//! One terminal page per handle's current read (jig/docs/design/client/domain/client/README.md, 6).
use crate::{
    Domain, Down, Handle, Limits, Readable, Readout, Request, Told,
    domain::{down, tell},
};
use skein_lib::{Env, List, Queue, Token};

#[derive(Debug)]
pub(crate) struct PendingRead {
    pub token: Token,
    pub family: Option<u16>,
}

impl Domain {
    /// Whether the handle has a read awaiting its terminal page.
    #[must_use]
    pub fn reading(&self, handle: Handle) -> bool {
        self.reads.contains_key(&handle)
    }

    /// Reads awaiting a terminal, across all handles and askers.
    #[must_use]
    pub fn reads_out(&self) -> u32 {
        self.reads.len()
    }

    /// Whether this token still owns a current read, before a queued transport admission.
    #[must_use]
    pub fn has_read(&self, read: Token) -> bool {
        for (_, pending) in &self.reads {
            if pending.token == read {
                return true;
            }
        }
        false
    }

    pub(crate) fn refuse_reads(&mut self, family: Option<u16>, out: &mut Queue<Request>) {
        let mut refused = List::with_capacity(self.reads.len());
        for (handle, pending) in &self.reads {
            if family.is_none() || pending.family == family {
                refused.push(*handle).expect("one refusal per read");
            }
        }
        for handle in &refused {
            self.reads.remove(handle);
            tell(out, Told::Page { handle: *handle, page: Readout::NotServed { family } });
        }
    }

    pub(crate) fn read(&mut self, env: &Env<Limits>, handle: Handle, what: Readable, out: &mut Queue<Request>) {
        self.reads.remove(&handle);
        let refused = match &what {
            Readable::Family { record, .. } => {
                let owner = self.family(record);
                (!owner.served).then_some(Readout::NotServed { family: Some(record.family) })
            }
            Readable::Jig(_) => None,
        };
        let refused =
            if self.link == crate::Link::OutOfDate { Some(Readout::NotServed { family: None }) } else { refused };
        if let Some(page) = refused {
            tell(out, Told::Page { handle, page });
            return;
        }
        if self.reads.len() == env.limits.reads {
            tell(out, Told::Page { handle, page: Readout::Limit });
            return;
        }
        let read = self.token();
        let family = match &what {
            Readable::Family { record, .. } => Some(record.family),
            Readable::Jig(_) => None,
        };
        self.reads.insert(handle, PendingRead { token: read, family }).expect("read admitted");
        down(out, Down::Read { read, what });
    }

    pub(crate) fn end_reads(&mut self, out: &mut Queue<Request>) {
        for _ in 0..self.reads.len() {
            let (handle, _) = (&self.reads).into_iter().next().expect("pending read");
            let handle = *handle;
            let pending = self.reads.remove(&handle).expect("pending read exists");
            let page = match pending.family {
                Some(family) => Readout::Family { family, record: None },
                None => Readout::Jig(crate::contract::ReadResult::None(crate::contract::ReadNone::SignedOut)),
            };
            tell(out, Told::Page { handle, page });
        }
    }

    pub(crate) fn read_done(&mut self, read: Token, page: Readout, out: &mut Queue<Request>) {
        let mut owner = None;
        for (handle, pending) in &self.reads {
            if pending.token == read {
                owner = Some(*handle);
            }
        }
        if let Some(handle) = owner {
            self.reads.remove(&handle);
            tell(out, Told::Page { handle, page });
        }
    }
}
