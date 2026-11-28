//! Typed host requests and deliveries of the engine root.
use crate::{Call, SeeAnswer};
use alloc::boxed::Box;
use jig_domain_core::SettledCall;
use jig_domain_fleet as fleet;
use skein_lib::{ReplyTo, Token};
use temper_engine_domain_see::{ForgePerson, OfferedModel, ProjectPerson, RepositoryIdentity};
use temper_engine_domain_store::{CallAnswer, CallKey};

/// Root to protocol: a relayed call to decode, or one the fleet dropped.
#[derive(PartialEq, Eq, Hash, Debug)]
pub enum HostRequest {
    /// Decode an application ask already fenced by jig.
    Ask {
        channel: Token,
        run: Token,
        attempt: Token,
        number: u64,
        bytes: Box<[u8]>,
    },
    Decode {
        to: ReplyTo,
        task: u64,
        attempt: u64,
        call: fleet::Call,
    },
    Dropped {
        call: fleet::Call,
    },
    /// Decode a whole authorized settings note, without the model call's payload ceiling.
    SettingsNote {
        to: ReplyTo,
        call: Box<Call>,
        body: Box<[u8]>,
    },
}

/// The caller's current asking route, beside its stored judgement
/// (temper/docs/design/domain/agent/tools.md, HOW names the one way its caller can ask).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum AskHow {
    Message,
    Person(u64),
    None,
}

/// Root to protocol after the decision commits: render a decided call's
/// answer, or carry a workspace delivery's settled answer to its host, which
/// the hub's link names only as text (jig's `domain/hosts/README.md`, 2).
#[derive(PartialEq, Eq, Hash, Debug)]
pub enum HostDelivery {
    /// A push admission's answer, after its write record has committed.
    Asked {
        asking: crate::wire::Asking,
        answer: crate::wire::Answer,
    },
    /// Settings reads have no durable call part; inventories include project repositories and people.
    Settings {
        to: ReplyTo,
        answer: Box<jig_domain_core::SettingsAnswer>,
        repositories: Box<[RepositoryIdentity]>,
        people: Box<[ProjectPerson]>,
        forge_people: Box<[ForgePerson]>,
        offer: Box<[OfferedModel]>,
        application: Option<temper_engine_domain_forge::settings::SizedValue>,
        from: u32,
        requested: Option<u64>,
    },
    /// A `see` read's answer (domain/agent/ask-temper.md, 1).
    See {
        to: ReplyTo,
        line: Box<[u8]>,
        from: u32,
        answer: Box<SeeAnswer>,
    },
    Render {
        to: ReplyTo,
        key: CallKey,
        name: Box<[u8]>,
        tool: Box<[u8]>,
        read: Option<Box<skein_forge::api::Read>>,
        job: Option<skein_forge::api::JobAttempt>,
        page: Option<(u32, u32)>,
        ask: AskHow,
        answer: CallAnswer,
    },
    Answer {
        channel: Token,
        task: u64,
        attempt: u64,
        name: Box<[u8]>,
        call: SettledCall,
    },
}
