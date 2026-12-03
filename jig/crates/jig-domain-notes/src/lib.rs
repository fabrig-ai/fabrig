//! Notes learned by tasks and corrected by parties, in the store (jig's
//! domain/engine/briefs.md, section 2). Entries are loaded on demand and every
//! entry's scope has a durable index line. A write compares the recalled
//! revision, then emits both records in one decision. The parent commits them
//! together. Notes know neither a connector's system nor the parent's store
//! encoding. [`step`] is the only entry point; there are no timers. Scope
//! indexes are bounded and evicted by least recent use; recall loads bodies
//! only for the page asked for.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

extern crate alloc;

mod boundary;
mod domain;
mod drop_project;
mod erase_charter;
mod limits;
mod lines;
mod read;
#[cfg(test)]
mod tests;

pub use boundary::{
    Author, Change, CharterRefusal, Entry, Erased, Event, Key, Last, Line, New, Pattern, Range, Recall, Record,
    Refusal, Request, Rows, Scope,
};
pub use domain::{Domain, new_refusal, step, valid_entry, valid_line, valid_new, valid_scope};
pub use limits::{Limits, valid};
pub use lines::{LineChange, LineRange, line_change, splice};
pub use read::valid_recall;
