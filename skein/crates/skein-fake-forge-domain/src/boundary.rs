//! The boundary between the fake forge's domain and its protocol layer, or a
//! world standing in for it (programming-model.md, 4.4): one kind of call up,
//! and its replies and the forge's webhooks down. What the calls ask and
//! answer is the forge's API, in the `api` module.
//!
//! The contract:
//!
//! - Every [`Event::Call`] is answered by exactly one [`Request::Reply`],
//!   which consumes its `ReplyTo`: at once when the forge holds as many
//!   calls as it may (as unavailable), and otherwise when the call's
//!   latency is past. A copy creates its empty destination at arrival and
//!   fills it at its alarm (testing/fakes/forge.md, 2.6); a timeout leaves it empty.
//!   Other calls act when they arrive, before a possible timeout.
//! - [`Event::UpdateAfter`] is answered once like a call. If accepted, the
//!   merge update is made after the answer, without a second reply
//!   (skein/docs/design/testing/fakes/github.md, 1.4).
//! - A [`Request::Hook`] has no terminal event: the forge sends it and hears
//!   nothing back, as a real forge's webhook deliveries go. Hooks are best
//!   effort: late, lost, or in another order than the changes they tell of.
//! - A call names its repository and its user, and the forge echoes
//!   neither: a reply goes back on its `ReplyTo`.

use alloc::boxed::Box;

use skein_lib::ReplyTo;

use crate::api::{Answer, Change, Ended, Error, Op};

/// protocol -> domain
#[derive(PartialEq, Eq, Debug)]
pub enum Event {
    /// A call by `user`: do `op` on `repository`, named in full.
    Call { reply_to: ReplyTo, user: u64, repository: Box<[u8]>, op: Op },
    /// Accept a pull's merge update now; make it after the answer and the given span.
    UpdateAfter { reply_to: ReplyTo, user: u64, repository: Box<[u8]>, number: u64, after: skein_lib::Duration },
}

/// domain -> protocol
#[derive(PartialEq, Eq, Debug)]
pub enum Request {
    /// Terminal for `Call`: its answer, exactly one per call.
    Reply { to: ReplyTo, result: Result<Answer, Error> },
    /// A webhook to `repository`'s subscriber: something of `change` changed,
    /// about the item `number` if it names one; a push names its `branch`
    /// and the `commit` it moved to (none if it was deleted). A job names
    /// its end; a pull head move sets `head_moved`. Other items carry their
    /// body, except pulls. No event answers it.
    Hook {
        queue: Option<crate::api::QueueHook>,
        head_moved: bool,
        repository: Box<[u8]>,
        change: Change,
        number: Option<u64>,
        branch: Option<Box<[u8]>>,
        commit: Option<u64>,
        by: Option<u64>,
        body: Option<Box<[u8]>>,
        ended: Option<Ended>,
    },
}
