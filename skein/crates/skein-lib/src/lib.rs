//! The building blocks every step crate shares (programming-model.md, 10.2):
//! typed handles and the slabs that issue them, capped and uncapped queues, lists, maps,
//! sets and stacks, least-recently-used tables, the per-layer deadline table, the stream vocabulary and
//! the intake that meets its demands, a held buffer serving a stream,
//! a reader and a writer for sized bytes, a reusable bounded byte buffer,
//! and the decimal and hex digits to write and read with them, monotonic and
//! wall time, its civil date and the earlier of two deadlines, randomness, the tokens that
//! cross layer boundaries, a component's lifecycle, the environment a step
//! reads, and keyless state digests.
//!
//! Application code does not hand-roll data structures: what is missing goes
//! here, written once and tested hard.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

extern crate alloc;

pub mod base64;
mod bisection;
mod btree;
mod buffer;
pub mod bytes;
mod crypto_rng;
mod deadlines;
mod decimal;
pub mod diff;
mod digest;
mod env;
mod fixed;
mod growth;
mod id;
mod intake;
mod journal;
pub mod length;
mod lifecycle;
mod list;
mod lossy;
mod lru;
mod map;
mod name;
mod queue;
mod reader;
mod requests;
mod rng;
mod secret;
mod set;
pub mod sha1;
pub mod sha256;
mod slab;
mod stack;
pub mod stream;
mod tail;
#[cfg(test)]
mod tests;
mod time;
mod token;
mod writer;

pub use bisection::Bisection;
pub use buffer::Buffer;
pub use crypto_rng::CryptoRng;
pub use deadlines::Deadlines;
pub use decimal::{Decimal, WideDecimal};
pub use digest::{StateHasher, state_digest};
pub use env::Env;
pub use fixed::{FixedClock, FixedStart};
pub use id::Id;
pub use intake::Intake;
pub use journal::{Commit, Decision, Journal, JournalLimits, Released};
pub use length::{len_u64, usize_of};
pub use lifecycle::Lifecycle;
pub use list::List;
pub use lossy::Lossy;
pub use lru::Lru;
pub use map::{Join, Joined, Map};
pub use name::{Grammar, Name};
pub use queue::Queue;
pub use reader::Reader;
pub use requests::{
    RequestAdmission, RequestAnswered, RequestEnvelope, RequestKey, RequestLimits, RequestNumber, RequestOut,
    RequestProgress, RequestRecord, RequestRefused, RequestTable, RequestTake,
};
pub use rng::Rng;
pub use secret::Secret;
pub use set::Set;
pub use slab::{Iter as SlabIter, IterMut as SlabIterMut, Slab};
pub use stack::Stack;
pub use tail::Tail;
pub use time::{Civil, Duration, Time, Wall, earliest};
pub use token::{ReplyTo, Token};
pub use writer::{Overflow, Writer};
