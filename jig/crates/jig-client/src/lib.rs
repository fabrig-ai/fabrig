//! The application-held client (client/domain/client/README.md, 3, and client/domain/client/vocabulary.md, 1).
#![cfg_attr(test, expect(clippy::manual_map, reason = "step code matches optional fields without closures"))]
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
extern crate alloc;
pub mod accounts;
mod client;
pub mod facts;
mod limits;
pub mod output;
pub mod shapes;
mod store;
pub mod thread;
pub mod words;
pub mod workers;
pub use client::{
    APPROVAL_AGAIN, Admission, ApprovalAct, Client, Event, LinkView, NotSignedIn, PromptRetry, Request, UnlinkedRequest,
};
pub use jig_client_domain::Limits as DomainLimits;
pub use jig_client_domain::contract::TooLarge;
pub use jig_client_domain::{
    AccountCounts, Answered, Ask, Asker, Backoff, Document, Down, Family, FullTable, Handle, Held, Key, Latest, Link,
    Outcome, Pending, Progress, Readable, Readout, Retry, Spoken, State, StreamBound, StreamsFull, TableFull, Told, Up,
    Watchable, Why, contract,
};
pub use jig_client_protocol_link::{
    Approval, ApprovalCode, ApprovalKind, ApprovalState, AskedLink, AuthorizeWhy, Authorized, Decided, Loopback,
    Message, NotAsked, Record, STREAM_KEY, Signing, Streamed, Taking, With,
};
pub use limits::{Limits, Unusable, valid};
#[cfg(test)]
mod tests;
