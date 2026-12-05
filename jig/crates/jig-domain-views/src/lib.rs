//! Level-triggered volatile watches (`domain/engine/views.md`).
//! The child keeps opaque subjects, windows and pacing marks. Its parent owns
//! documents and authorization; changes coalesce while a delivery is in flight.
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
extern crate alloc;
mod boundary;
mod domain;
mod facts;
mod limits;
#[cfg(test)]
mod tests;
mod text;
mod watch;
pub use boundary::{
    Background, Call, CallIdentity, End, Event, Follow, Made, Refusal, Request, TurnName, Window, Writing, WritingCall,
};
pub use domain::{Domain, step};
pub use facts::Fact;
pub use limits::{Limits, valid};
pub use text::{
    RetainedRun, background, background_mark, current_call, has_current_call, position, retained_attempt, revision,
    writing,
};
