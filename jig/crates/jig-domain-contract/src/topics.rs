//! Connector news classes (jig/docs/design/domain/connectors.md, 2).

use crate::ops::{CallKey, DeferUntil, DeferralRefusal, SubscriptionKind, Word};
use alloc::boxed::Box;
use skein_lib::{ReplyTo, Token, Wall};

/// Numbered subscription kept with its owner task.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Subscription {
    pub number: u64,
    pub kind: SubscriptionKind,
}

/// Connector-classified news can be lowered by a task policy.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum NewsClass {
    Wakes,
    Kept,
    Dropped,
}

/// Notifications about a connector-owned holding.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum HoldingNews {
    Heard { attempt: u32, at: Wall },
    Refused,
    Ended,
    Deferred { attempt: u32, until: DeferUntil, words: Box<[u8]> },
    DeferralEnded { met: bool },
    DeferRefused { refusal: DeferralRefusal },
}

/// Topic notifications.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Ask {
    /// Notification: a self-numbered topic is ready for connector preflight.
    TopicNumbered { request: Token, task: u64, subscription: u64, topic: u64 },
    /// Notification: a call's self-numbered topic is ready for connector preflight.
    CallNumbered { request: Token, key: CallKey, reply: Token, subscription: u64, topic: u64 },
    /// Notification: install the preflighted subscription with this task-hub reply.
    CallReserved { request: Token, reply: Token },
    /// Notification: a topic subscription was accepted; no answer.
    Subscribed { request: Token, key: CallKey, subscription: u64, topic: u64 },
    /// Notification: a topic unsubscription was accepted; no answer.
    Unsubscribed { request: Token, key: CallKey, subscription: u64, topic: u64 },
    /// Notification: numbering, reservation, or installation was refused; no answer.
    Refused { request: Token },
    /// Notification: a task's interest in a topic ended; no answer.
    Ended { task: u64, subscription: u64 },
    /// Notification: a named generation was heard, refused, ended, or deferred.
    Holding { holder: u64, subject: Box<[u8]>, generation: u64, news: HoldingNews },
}

/// What a topic connector says to the engine.
#[derive(PartialEq, Eq, Hash, Debug)]
pub enum Up {
    /// Take a number for a task's topic interest, using that number as the topic too.
    NumberTopic { request: Token, task: u64 },
    /// Take a number for a named call's topic interest, before connector preflight.
    NumberCall { request: Token, reply: ReplyTo, key: CallKey },
    /// Reserve the call after connector preflight, before queuing the installation.
    ReserveCall { request: Token, reply: ReplyTo, key: CallKey, subscription: u64, topic: u64 },
    /// Unasked: classified news for a subscription. `each` asks for a separate entry if the inbox has room.
    News { task: u64, subscription: u64, topic: u64, class: NewsClass, each: bool, words: Box<[u8]> },
    /// Install a task's interest in a topic.
    Subscribe { reply: ReplyTo, task: u64, subscription: Subscription },
    /// Remove a task's interest in a topic.
    Unsubscribe { reply: ReplyTo, task: u64, subscription: u64 },
    /// Deliver a word already numbered by the root.
    Notice { task: u64, word: Word },
    /// Unasked: start a generation of a holding, or repeat the current generation.
    Hold { task: u64, subject: Box<[u8]>, generation: u64, line: Box<[u8]>, wakes: bool },
    /// Unasked: retire the holding if this generation is still current.
    Settle { task: u64, subject: Box<[u8]>, generation: u64 },
    /// Unasked: defer the named generation on behalf of its holder.
    Defer { task: u64, subject: Box<[u8]>, generation: u64, attempt: u32, until: DeferUntil, words: Box<[u8]> },
}
