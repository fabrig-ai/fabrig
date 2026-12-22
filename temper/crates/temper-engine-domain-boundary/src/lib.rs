//! The engine root's typed ports and journal barrier.
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

extern crate alloc;

mod admission;
mod boundary;
pub mod budget;
pub mod decision;
mod host;
mod journal_stop;
mod laying;
mod parts;
pub mod wire;
pub mod worker_workspace;

pub use admission::completes;
pub use boundary::Request as Output;
pub use boundary::*;
pub use decision::{
    BaseRow, Counters, Decision, Delivery, Journal, JournalOutput, Limits as JournalLimits, accept_routed, commit,
    committed, fresh, resume,
};
pub use host::{
    AskHow, CallInput, HostDelivery, HostRequest, IncomingCall, StockKind, TakenFile, TakenStock, WaysAnswer,
};
pub use journal_stop::JournalStop;
pub use laying::{PersonPool, Site, Standing};
use temper_engine_domain_forge::Push;
pub use temper_engine_domain_room::bindings::ModelRoutes;
use temper_engine_domain_see::SeeAnswer;
use temper_engine_domain_store as store;
use temper_engine_domain_store::{CallRecord, Range, WorkerStatement};
pub use temper_engine_domain_store::{Deployment, Family, Key, Record, Write};

pub mod routing;
#[cfg(test)]
mod tests;
