//! The engine's in-process parties' port (`jig/docs/design/domain/engine/peers.md`, 1).

use super::Class;
use crate::{Carrying, WatchRefusal, reads};
use alloc::boxed::Box;
use jig_domain_contract::ops;
use jig_domain_link::{SignOutResult, SourceName};
use jig_domain_people as people;
use jig_domain_views as views;
use skein_lib::{ReplyTo, Token, Wall};

/// A party's input, decoded at the edge.
#[derive(Hash, Debug)]
#[expect(clippy::large_enum_variant, reason = "the read keeps both bounded owner cursors inline")]
pub enum In {
    /// Allocate the person and session named by a new party sign-in.
    SignIn {
        reply_to: ReplyTo,
        identity: people::Identity,
        held: Option<u64>,
        until: Option<Wall>,
    },
    /// Check which identity holds a live sign-in.
    Whose {
        reply_to: ReplyTo,
        sign_in: u64,
    },
    /// Renew one live sign-in.
    Renew {
        reply_to: ReplyTo,
        sign_in: u64,
    },
    /// End one sign-in.
    SignOut {
        reply_to: ReplyTo,
        sign_in: u64,
    },
    /// A keyed act from a party.
    Act {
        act: Box<ops::Act>,
        carrying: Option<Carrying>,
        models: Box<[Box<[u8]>]>,
    },
    /// An unkeyed one-shot read on the supplied live sign-in.
    Read {
        reader: reads::Reader,
        read: reads::Read,
    },
    /// An application-only read; there is no client wire form.
    ReadFacts {
        reply: ReplyTo,
        read: super::application::Read,
    },
    /// Watch a projectless person's Task document as its payer. `account` is
    /// the payer's fallback when a refused run has not kept an account.
    WatchTaskForApplication {
        task: u64,
        party: u64,
        account: u32,
    },
    UnwatchTaskForApplication {
        task: u64,
    },
    /// Admit a visible subject on a live sign-in, without a request key.
    Watch {
        watcher: Token,
        sign_in: u64,
        subject: crate::documents::Watched,
        window: crate::documents::Window,
    },
    /// Follow a task's live run from the client's acknowledged turn and offset.
    WatchRun {
        watcher: Token,
        sign_in: u64,
        task: u64,
        turn: Option<views::TurnName>,
        offset: u32,
    },
    /// The client leaves one volatile watch.
    Unwatch {
        watcher: Token,
    },
    /// The protocol took a watch's held document.
    Delivered {
        watcher: Token,
    },
    /// The protocol took one provisional stream delivery.
    StreamDelivered {
        watcher: Token,
    },
    /// An unsigned public read (jig/docs/design/protocol/client/public-reads.md).
    PublicRead {
        reply: ReplyTo,
        read: crate::PublicRead,
    },
}

impl In {
    /// This input's admission class.
    #[must_use]
    pub const fn class(&self) -> Class {
        match self {
            Self::SignIn { .. }
            | Self::Whose { .. }
            | Self::Renew { .. }
            | Self::SignOut { .. }
            | Self::Act { .. }
            | Self::Read { .. }
            | Self::ReadFacts { .. }
            | Self::WatchTaskForApplication { .. }
            | Self::Watch { .. }
            | Self::WatchRun { .. } => Class::New,
            Self::PublicRead { .. } => Class::Public,
            Self::Unwatch { .. }
            | Self::UnwatchTaskForApplication { .. }
            | Self::Delivered { .. }
            | Self::StreamDelivered { .. } => Class::Taken,
        }
    }
}

/// An answer or delivery for a party, marked held or now by the engine.
#[derive(Hash, Debug)]
pub enum Out {
    /// A party's keyed terminal, released after its decision is durable.
    Reply { to: ReplyTo, reply: people::Reply },
    /// A settings item refused before making a decision or writing a reply record.
    CharterRoom {
        to: ReplyTo,
        at: u32,
        setting: crate::settings::Setting,
        failure: crate::settings::charter_room::Refusal,
    },
    /// One authenticated read answer after every preceding commit is durable.
    Read { reply: ReplyTo, answer: reads::Answer },
    /// Current subject document, held until every preceding commit is durable.
    Delivery { watcher: Token, document: Box<crate::documents::Document> },
    /// A watch has ended after every outstanding terminal.
    WatchEnded { watcher: Token, why: views::End },
    /// A volatile watch refused before any durable decision.
    WatchRefused { watcher: Token, why: WatchRefusal },
    /// A sign-in whose core-owned person or session counter is exhausted.
    SignInRefused { to: ReplyTo },
    /// A provisional run suffix leaves through the journal door, without a commit.
    RunText {
        watcher: Token,
        turn: views::TurnName,
        revision: u64,
        from: u32,
        to: u32,
        text: Box<[u8]>,
        cut: bool,
        call: Option<views::Call>,
        writing: Option<views::WritingCall>,
    },
    /// An ended task's result is delivered to its person requester.
    Result { person: u64, task: u64, words: Box<[u8]> },
    /// A task-derived need reached this party, released after its decision is durable
    /// (domain/people/README.md, section 8). The application's use is its own.
    NeedArrived { party: u64, project: u32, project_name: Option<Box<str>>, task: u64, needs: u32 },
    /// A request's carried value went unused (refused, sent again, joined
    /// or stopped): the clients' component erases it, if its own decode
    /// kept it, before the request's answer (`protocol/store/secrets.md`).
    CarriedUnused { number: u64 },
    /// End one source sign-out; None means the channel could not confirm it.
    SourceSignedOut { to: ReplyTo, channel: Token, name: SourceName, result: Option<SignOutResult> },
    /// A public read's answer after durability (jig/docs/design/domain/people/public-reading.md, 10).
    PublicRead { reply: ReplyTo, answer: crate::PublicAnswer },
    /// Assemble the connector-owned document prepared for this delivery in the same decision.
    ApplicationDelivery { watcher: Token, connector: u16, subject: Token },
    /// Drop the connector-owned subject binding and deliver its paced ending.
    ApplicationWatchEnded { watcher: Token, connector: u16, subject: Token, why: views::End },
    /// The root assembles the outcome retained by its numbered connector.
    Applied { to: ReplyTo, connector: u16, token: Token },
}
