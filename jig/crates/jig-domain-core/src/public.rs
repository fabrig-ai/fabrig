//! Public reading's documents and messages (jig/docs/design/domain/people/public-reading.md).

pub use jig_domain_core_vocabulary::public::*;

pub(crate) mod index;
mod line;
pub(crate) mod reads;

use crate::Limits;
use alloc::boxed::Box;
use index::Index;
pub(crate) use index::{follow, publish, restored};
use skein_lib::{Id, ReplyTo, Slab, Token};

/// The public index and the reads waiting on it (jig/docs/design/domain/engine/state.md, 2).
#[derive(Hash, Debug)]
pub(crate) struct Reading {
    index: Index,
    reads: Slab<Option<Pending>>,
}

/// One read, bounded by `Limits::load_slots`, apart from authenticated loads.
#[derive(Hash, Debug)]
struct Pending {
    reply: ReplyTo,
    read: PublicRead,
    state: State,
}

#[derive(Hash, Debug)]
enum State {
    Asking { public: Box<[u64]> },
    Waiting { document: Option<PublicDocument>, after: u64 },
}

#[expect(clippy::large_enum_variant, reason = "completion moves the document to the route without a heap allocation")]
enum Barrier {
    Ignore,
    Hold,
    Ready { reply: ReplyTo, query: PublicRead, document: Option<PublicDocument> },
}

impl Reading {
    pub(crate) fn new(limits: &Limits) -> Self {
        Self {
            index: Index::new(limits.people.projects, limits.tasks.depth),
            reads: Slab::with_capacity(limits.load_slots),
        }
    }

    pub(crate) fn index(&self) -> &Index {
        &self.index
    }

    pub(crate) fn index_mut(&mut self) -> &mut Index {
        &mut self.index
    }

    fn keep(&mut self, pending: Pending) -> Result<Token, ReplyTo> {
        match self.reads.insert(Some(pending)) {
            Ok(id) => Ok(id.token()),
            Err(Some(pending)) => Err(pending.reply),
            Err(None) => unreachable!("a read owns its pending value"),
        }
    }

    fn read(&self, token: Token) -> Option<&Pending> {
        self.reads.get(Id::from_token(token))?.as_ref()
    }

    fn answer(&mut self, token: Token, answer: Option<PublicApplication>, commits: u64) -> bool {
        let Some(Some(pending)) = self.reads.get_mut(Id::from_token(token)) else { return false };
        let public = match &pending.state {
            State::Asking { public } => public,
            State::Waiting { .. } => return false,
        };
        let document = match answer {
            Some(answer) => {
                let mut allowed = true;
                for task in &answer.tasks {
                    allowed &= public.binary_search(task).is_ok();
                }
                if allowed { Some(PublicDocument::Application(answer)) } else { None }
            }
            None => None,
        };
        pending.state = State::Waiting { document, after: commits };
        true
    }

    fn barrier(&mut self, token: Token, commits: u64) -> Barrier {
        let id = Id::from_token(token);
        let Some(slot) = self.reads.get_mut(id) else { return Barrier::Ignore };
        let Some(pending) = slot.as_mut() else { return Barrier::Ignore };
        match &mut pending.state {
            State::Asking { .. } => return Barrier::Ignore,
            State::Waiting { after, .. } if *after != commits => {
                // Cover every commit preceding the completing step (public-reading.md, 10).
                *after = commits;
                return Barrier::Hold;
            }
            State::Waiting { .. } => {}
        }
        let Pending { reply, read: query, state } = slot.take().expect("live public read");
        self.reads.retire(id);
        self.reads.reclaim();
        let document = match state {
            State::Waiting { document, .. } => document,
            State::Asking { .. } => unreachable!("only a waiting read completes"),
        };
        Barrier::Ready { reply, query, document }
    }

    #[cfg(test)]
    pub(crate) fn pending_reads(&self) -> u32 {
        self.reads.len()
    }

    #[cfg(test)]
    pub(crate) fn reset_read_addresses(&mut self) {
        assert!(self.reads.is_empty(), "only address history is reset");
        self.reads = Slab::with_capacity(self.reads.capacity());
    }
}

#[cfg(test)]
#[path = "tests/public.rs"]
mod tests;
