//! The askers sharing a copy's pinned tree read (temper/docs/design/domain/copies/ways.md, 2 and 5).
use super::super::forge;
use alloc::boxed::Box;
use jig_domain_core_vocabulary::people::Kind;
use skein_forge::api::{Commit, Error};
use skein_lib::{Decimal, Map, ReplyTo, Token, bytes};

#[derive(Clone, Copy, Debug, Hash)]
pub struct Reader {
    pub party: u64,
    pub kind: Kind,
}

#[derive(Debug, Hash)]
pub enum Asker {
    View { name: Box<[u8]>, reader: Reader },
    Copy { from: u32, reader: Reader },
    Take { name: Box<[u8]>, from: u32 },
}

#[derive(Debug, Hash)]
pub struct Ask {
    pub project: u32,
    pub task: u64,
    pub asker: Asker,
}

/// The first waiter starts the read; further waiters take the same result.
#[derive(Debug)]
pub enum Join {
    Start,
    Joined,
    Busy(Ask),
}

#[derive(Debug, Hash)]
pub struct Waiting(Map<(forge::CopyTree, Token), Ask>);

impl Waiting {
    #[must_use]
    pub fn new(capacity: u32) -> Self {
        Self(Map::with_capacity(capacity))
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    #[must_use]
    pub fn len(&self) -> u32 {
        self.0.len()
    }

    /// Join the read at this commit, or tell the root to start the first read.
    pub fn join(&mut self, key: forge::CopyTree, reply: Token, ask: Ask) -> Join {
        let shared = self.first(key).is_some();
        if self.0.len() == self.0.capacity() || self.0.contains_key(&(key, reply)) {
            return Join::Busy(ask);
        }
        let _prior = self.0.insert((key, reply), ask).expect("room for another asker");
        if shared { Join::Joined } else { Join::Start }
    }

    /// Take the next asker in token order, leaving other commits in flight.
    pub fn take(&mut self, key: forge::CopyTree) -> Option<(ReplyTo, Ask)> {
        let slot = self.first(key)?;
        let ask = self.0.remove(&slot).expect("joined asker");
        Some((ReplyTo::new(slot.1), ask))
    }

    fn first(&self, key: forge::CopyTree) -> Option<(forge::CopyTree, Token)> {
        let (&first, _) = self.0.range((key, Token::new(0))..=(key, Token::new(u64::MAX))).next()?;
        Some(first)
    }
}

#[derive(Debug)]
pub enum Refusal {
    Busy,
    MissingReader,
    Words(Box<[u8]>),
}

/// A failed pinned tree read: busy, or the same words for the view and the tool.
#[must_use]
pub fn failed(task: u64, commit: Commit, error: Error) -> Refusal {
    if error == Error::Busy {
        return Refusal::Busy;
    }
    let commit = forge::commit_text(&commit);
    Refusal::Words(bytes::concat(&[
        b"chat ",
        Decimal::of(task).as_bytes(),
        b"'s copy couldn't be read at ",
        commit.get(..12).expect("short commit"),
        b": ",
        &forge::forge_error_words(error),
    ]))
}
