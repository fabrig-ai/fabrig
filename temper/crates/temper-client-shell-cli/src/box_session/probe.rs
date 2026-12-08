//! A socket-only ctl host. Its conversations have no directory, kept records,
//! tool runner or output stream (temper/docs/design/protocol/setup/box-connect.md, 3).
use super::Error;
use crate::{limits, transport::Memory};
use jig_client::{self as client, contract as c};
use jig_client_protocol_link as link;
use skein_io::{
    self as io,
    kernel::{Complete, Submit},
};
use skein_lib::{Env, List, Queue, Secret, Time, Wall};
use skein_shell::Host;
use std::net::SocketAddr;

const ME: client::Handle = client::Handle { asker: client::Asker::JIG, number: 0 };
pub(super) const NO_MINT_ANSWER: &str =
    "the link exchange gave no definite answer; it may already occupy a sign-in slot";

pub(super) fn operations() -> u32 {
    io::operations(&limits::native().io).expect("ctl's checked io limits")
}

pub(super) enum Answer {
    Owner(Box<c::Me>),
    Exchange(link::Signing, Option<Secret>),
}

enum Dialog {
    Owner { client: Box<client::Client>, credential: Option<Secret>, party: Option<u64> },
    Mint { link: Box<link::Link>, secret: Option<Secret> },
}

pub(super) struct Probe {
    memory: Memory,
    io: io::Io,
    env: Env<io::Limits>,
    complete: Queue<Complete>,
    submit: Queue<Submit>,
    told: Queue<io::Event>,
    dialog: Dialog,
    until: Time,
    answer: Option<Result<Answer, Error>>,
    closing: bool,
}

impl Probe {
    pub(super) fn owner(address: SocketAddr, until: Time, credential: &Secret, party: Option<u64>) -> Self {
        let limits = limits::native();
        let client = client::Client::new(&limits.root.domain.client, 0).expect("ctl's checked client limits");
        Self::new(
            address,
            until,
            &limits,
            Dialog::Owner { client: Box::new(client), credential: Some(credential.clone()), party },
        )
    }

    pub(super) fn mint(address: SocketAddr, until: Time, secret: Secret) -> Self {
        let limits = limits::native();
        let client = limits.root.domain.client;
        let bounds = link::Limits::new(client.domain, client.exchanges).expect("ctl's checked link limits");
        let link = link::Link::new(&bounds).expect("ctl's checked link");
        Self::new(address, until, &limits, Dialog::Mint { link: Box::new(link), secret: Some(secret) })
    }

    fn new(address: SocketAddr, until: Time, limits: &limits::Limits, dialog: Dialog) -> Self {
        let capacity = limits.io.sockets.checked_mul(64).expect("queue bound");
        Self {
            memory: Memory::new(io::Addr::Ip(address), &limits.connections),
            io: io::Io::new(&limits.io),
            env: Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits.io },
            complete: Queue::with_capacity(capacity),
            submit: Queue::with_capacity(capacity),
            told: Queue::uncapped(),
            dialog,
            until,
            answer: None,
            closing: false,
        }
    }

    pub(super) fn stop(&mut self, now: Time) {
        if !self.closing {
            self.closing = true;
            self.memory.close(now);
        }
    }

    pub(super) const fn closing(&self) -> bool {
        self.closing
    }

    pub(super) fn take(&mut self) -> Result<Answer, Error> {
        self.answer.take().expect("settled probe has an answer")
    }
}

impl Host for Probe {
    fn iterate(&mut self, now: Time, wall: Wall) {
        self.env.now = now;
        self.env.wall = wall;
        while self.io.is_ready() && self.submit.room() >= io::MAX_OUT_RESUME.submissions {
            io::resume(&mut self.io, &self.env, &mut self.told, &mut self.submit);
        }
        while !self.io.is_ready() && self.submit.room() >= io::MAX_OUT_UP.submissions {
            let Some(complete) = self.complete.pop() else { break };
            io::up(&mut self.io, &self.env, complete, &mut self.told, &mut self.submit);
        }
        while self.io.is_due(now) && self.submit.room() >= io::MAX_OUT_FIRE.submissions {
            io::fire(&mut self.io, &self.env, &mut self.told, &mut self.submit);
        }
        while let Some(event) = self.told.pop() {
            self.memory.event(now, event);
        }
        self.memory.progress(now);
        if self.closing {
            self.memory.events.clear();
        } else {
            self.answer = if now >= self.until {
                Some(Err(self.dialog.timed_out()))
            } else {
                self.dialog.progress(now, wall, &mut self.memory)
            };
            if self.answer.is_some() {
                self.stop(now);
            }
        }
        while self.io.takes() && self.submit.room() >= io::MAX_OUT_DOWN.submissions {
            let Some(request) = self.memory.request() else { break };
            io::down(&mut self.io, &self.env, request, &mut self.submit);
        }
        self.io.reclaim();
    }

    fn completions(&mut self) -> &mut Queue<Complete> {
        &mut self.complete
    }
    fn submissions(&mut self) -> &mut Queue<Submit> {
        &mut self.submit
    }

    fn work_pending(&self, now: Time) -> bool {
        !self.complete.is_empty()
            || !self.submit.is_empty()
            || self.io.is_ready()
            || self.io.is_due(now)
            || self.memory.pending(now)
            || self.next_policy_deadline().is_some_and(|at| now >= at)
    }

    fn next_mechanism_deadline(&self) -> Option<Time> {
        self.io.next_deadline().into_iter().chain(self.memory.next_deadline()).min()
    }

    fn next_policy_deadline(&self) -> Option<Time> {
        if self.closing {
            return None;
        }
        let client = match &self.dialog {
            Dialog::Owner { client, credential, .. } => {
                credential.as_ref().map(|_| Time::ZERO).or_else(|| client.next_deadline())
            }
            Dialog::Mint { secret, .. } => secret.as_ref().map(|_| Time::ZERO),
        };
        Some(client.map_or(self.until, |at| at.min(self.until)))
    }

    fn is_empty(&self) -> bool {
        self.closing
            && self.io.is_empty()
            && self.memory.is_empty()
            && self.complete.is_empty()
            && self.submit.is_empty()
    }

    fn operations(&self) -> u32 {
        io::operations(&self.env.limits).expect("ctl's checked io limits")
    }
}

impl Dialog {
    fn timed_out(&self) -> Error {
        match self {
            Self::Owner { client, .. } if client.link().streams_full.is_some() => {
                Error::other("the Box was busy past the owner check deadline")
            }
            Self::Owner { .. } => Error::other("the Box did not provide a live owner document before the deadline"),
            Self::Mint { .. } => Error::other(NO_MINT_ANSWER),
        }
    }

    fn progress(&mut self, now: Time, wall: Wall, memory: &mut Memory) -> Option<Result<Answer, Error>> {
        match self {
            Self::Owner { client, credential, party } => owner(now, wall, memory, client, credential, *party),
            Self::Mint { link, secret } => mint(now, memory, link, secret),
        }
    }
}

fn owner(
    now: Time,
    wall: Wall,
    memory: &mut Memory,
    client: &mut client::Client,
    credential: &mut Option<Secret>,
    party: Option<u64>,
) -> Option<Result<Answer, Error>> {
    let mut out = Queue::uncapped();
    if let Some(credential) = credential.take() {
        client.step(now, wall, client::Event::Start { kept: List::with_capacity(0) }, &mut out);
        client.step(
            now,
            wall,
            client::Event::Watch { handle: ME, subject: client::Watchable::Jig(c::Subject::Me) },
            &mut out,
        );
        client.step(now, wall, client::Event::SignIn { with: client::With::Held(credential) }, &mut out);
    }
    while let Some(event) = memory.events.pop() {
        client.step(now, wall, event, &mut out);
    }
    if memory.refused() && !memory.connected() {
        return Some(Err(Error::other("the Box clients listener was unreachable")));
    }
    // Judge the current document only after consuming the whole turn: a later
    // event in this turn can put a previously live document behind.
    if let Some(answer) = verified(client, party) {
        return Some(answer.map(Answer::Owner));
    }
    client.fire(now, wall, &mut out);
    client.settle(now, wall, &mut out);
    client.reclaim();
    while let Some(request) = out.pop() {
        match request {
            client::Request::OpenStream { .. }
            | client::Request::CloseStream
            | client::Request::Exchange { message: link::Message::StreamGone(_), .. } => memory.down(now, request),
            client::Request::Told { .. } => (),
            client::Request::Exchange { .. }
            | client::Request::Save { .. }
            | client::Request::Erase { .. }
            | client::Request::Authorized(_)
            | client::Request::Approval(_)
            | client::Request::AskedLink(_)
            | client::Request::ServiceCredential { .. } => unreachable!("an empty owner probe only watches me"),
        }
    }
    None
}

fn verified(client: &client::Client, party: Option<u64>) -> Option<Result<Box<c::Me>, Error>> {
    let state = client.link();
    match state.state {
        client::Link::SignedOut => return Some(Err(Error::SignedOut)),
        client::Link::OutOfDate => return Some(Err(Error::other("the Box and ctl use incompatible client layouts"))),
        client::Link::Offline if state.streams_full.is_none() => {
            return Some(Err(Error::other("the Box owner stream was lost")));
        }
        client::Link::Starting | client::Link::Offline => return None,
        client::Link::Live => (),
    }
    let document = client.document(ME)?;
    if document.state != client::State::Live {
        return None;
    }
    let Some(client::Latest::Jig(c::Delivery::Me(me))) = document.latest else { return None };
    if party.is_some_and(|party| me.party.number != party) {
        return Some(Err(Error::other("the Box signed in a different party")));
    }
    if me.party.kind != c::PartyKind::Person || me.deployment_role != Some(c::HeldRole::Owner) {
        return Some(Err(Error::other("the Box sign-in is not a person with deployment owner access")));
    }
    Some(Ok(me.clone()))
}

// The protocol link owns its wire codec, but unlike Client::signing this has
// no automatic retry machinery. Each probe can submit at most one mint.
fn mint(
    now: Time,
    memory: &mut Memory,
    link: &mut link::Link,
    secret: &mut Option<Secret>,
) -> Option<Result<Answer, Error>> {
    let mut out = Queue::uncapped();
    if let Some(secret) = secret.take() {
        link.step(now, link::Event::SignIn { with: link::With::Link { secret, held: None } }, &mut out);
    }
    while let Some(event) = memory.events.pop() {
        let event = match event {
            client::Event::Reply { exchange, message } => link::Event::Reply { exchange, message },
            client::Event::Part { exchange, message } => link::Event::Part { exchange, message },
            client::Event::Done { exchange } => link::Event::Done { exchange },
            client::Event::Lost { exchange } => link::Event::Lost { exchange },
            client::Event::Start { .. }
            | client::Event::StartUnlinked { .. }
            | client::Event::SignIn { .. }
            | client::Event::SignOut
            | client::Event::Authorize { .. }
            | client::Event::AskLink
            | client::Event::AskApproval { .. }
            | client::Event::ReadApproval { .. }
            | client::Event::DecideApproval { .. }
            | client::Event::ApprovalAnswer { .. }
            | client::Event::SignOutLost
            | client::Event::Watch { .. }
            | client::Event::Unwatch { .. }
            | client::Event::Read { .. }
            | client::Event::Send { .. }
            | client::Event::Carry { .. }
            | client::Event::Streamed { .. }
            | client::Event::StreamGone
            | client::Event::StreamLetGo
            | client::Event::StreamResume
            | client::Event::Stored
            | client::Event::NotStored
            | client::Event::Up { .. } => unreachable!("a mint probe only has one exchange"),
        };
        link.step(now, event, &mut out);
    }
    link.settle(&mut out);
    while let Some(request) = out.pop() {
        match request {
            link::Request::Exchange { exchange, credential: None, message: message @ link::Message::SignInLink(_) } => {
                memory.down(now, client::Request::Exchange { exchange, credential: None, message });
            }
            link::Request::Signing { signing } => {
                return Some(Ok(Answer::Exchange(signing, link.credential().cloned())));
            }
            link::Request::CloseStream => (),
            link::Request::Exchange { .. }
            | link::Request::StreamsFull { .. }
            | link::Request::Authorized(_)
            | link::Request::Approval(_)
            | link::Request::AskedLink(_)
            | link::Request::Save { .. }
            | link::Request::Erase { .. }
            | link::Request::Kept { .. }
            | link::Request::Dropped
            | link::Request::NotKept { .. }
            | link::Request::NotWritten { .. }
            | link::Request::Answer { .. }
            | link::Request::ServiceCredential { .. }
            | link::Request::OpenStream { .. }
            | link::Request::Watch { .. }
            | link::Request::FamilyDelivery { .. }
            | link::Request::Ended { .. }
            | link::Request::Hello { .. }
            | link::Request::ReadAgain { .. }
            | link::Request::Read { .. }
            | link::Request::Fact { .. } => unreachable!("mint probes only exchange the link"),
        }
    }
    None
}
