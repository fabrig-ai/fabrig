//! The host component: the plans run inside a service (skein/docs/design/forge/setup/README.md, 4.3).
//! Runtime membership follows skein/docs/design/forge/setup/README.md, 4.3.
mod boundary;
pub(crate) mod connection;
#[cfg(test)]
#[path = "tests/github_host.rs"]
mod install_tests;
mod limits;
pub(crate) mod run;
mod runs;
mod sender;
mod settings;
#[cfg(test)]
#[path = "tests/github_states.rs"]
mod state_tests;
mod states;
use crate::item::Bounds;
use crate::reconcile::{Failure, Stage, Why};
pub use boundary::{Answer, Event, File, Need, Plan, Repository, Request};
pub use limits::{Limits, Stacked, Unusable, documents, github, http};
pub use runs::{Out, Outgoing, Runs};
pub use sender::{Heard, Order, Sender};
pub use settings::{Forge, Kind, Settings, Transport};
use skein_lib::{CryptoRng, Env, List, Queue, Time, earliest};

/// A service's setup plans with their transport: `Runs` and `Sender` wired together (4.3).
pub struct Host {
    pub(crate) plans: Runs,
    sender: Sender,
    out: Queue<Out>,
    heard: Queue<Heard>,
}
impl Host {
    pub fn new(limits: &Limits, settings: Settings, crypto: CryptoRng) -> Result<Self, Unusable> {
        let (plans, sender) = split(limits, settings, crypto)?;
        Ok(Self { plans, sender, out: Queue::uncapped(), heard: Queue::uncapped() })
    }
    pub fn down(
        &mut self,
        env: &Env<Limits>,
        request: Request,
        up: &mut Queue<Event>,
        io: &mut Queue<skein_io::Request>,
    ) {
        let order = match &request {
            Request::Add(forge) => Some(Order::Add(forge.clone())),
            Request::Remove { forge } => Some(Order::Remove { forge: *forge }),
            Request::Close | Request::Abort => Some(Order::Close),
            Request::Run { .. } | Request::Answer { .. } => None,
        };
        self.plans.down(env, request, &mut self.out);
        if let Some(order) = order {
            self.sender.down(env, order, &mut self.heard, io);
        }
        self.route(env, up, io);
    }
    pub fn up(
        &mut self,
        env: &Env<Limits>,
        event: skein_io::Event,
        up: &mut Queue<Event>,
        io: &mut Queue<skein_io::Request>,
    ) {
        self.sender.up(env, event, &mut self.heard, io);
        self.route(env, up, io);
    }
    pub fn fire(&mut self, env: &Env<Limits>, up: &mut Queue<Event>, io: &mut Queue<skein_io::Request>) {
        self.plans.fire(env, &mut self.out);
        self.sender.fire(env, &mut self.heard, io);
        self.route(env, up, io);
    }
    #[must_use]
    pub fn next_deadline(&self) -> Option<Time> {
        earliest(self.plans.next_deadline(), self.sender.next_deadline())
    }
    /// Hands each send to the transport and each reply back to its run, until both are quiet.
    fn route(&mut self, env: &Env<Limits>, up: &mut Queue<Event>, io: &mut Queue<skein_io::Request>) {
        loop {
            if let Some(out) = self.out.pop() {
                match out {
                    // The host is closed once its transport has settled every socket.
                    Out::Event(Event::Closed) => {}
                    Out::Event(event) => up.push(event),
                    Out::Send { run, forge, send } => {
                        self.sender.down(env, Order::Send { run, forge, send }, &mut self.heard, io);
                    }
                    Out::Cancel { run } => self.sender.down(env, Order::Cancel { run }, &mut self.heard, io),
                }
                continue;
            }
            if let Some(heard) = self.heard.pop() {
                match heard {
                    Heard::Said { run, words } => self.plans.said(run, words, &mut self.out),
                    Heard::Replied { run, reply } => self.plans.reply(env, run, reply, &mut self.out),
                    Heard::Closed => up.push(Event::Closed),
                }
                continue;
            }
            return;
        }
    }
}
/// The plans and their transport, checked as the host's construction checks them (4.1), for an owner that
/// routes between them itself (4.3).
pub fn split(limits: &Limits, settings: Settings, crypto: CryptoRng) -> Result<(Runs, Sender), Unusable> {
    limits::check(limits, &settings)?;
    let mut forges = List::with_capacity(limits.forges);
    for forge in &settings.forges {
        forges.push(forge.clone()).expect("checked forge count");
    }
    let transport = Settings { forges, user_agent: settings.user_agent.clone() };
    Ok((Runs::checked(limits, settings, crypto), Sender::checked(limits, transport)))
}
impl core::fmt::Debug for Host {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Host").field("plans", &self.plans).field("sender", &self.sender).finish_non_exhaustive()
    }
}

#[expect(clippy::manual_find, reason = "step code uses explicit traversal instead of closures")]
fn configured(settings: &Settings, number: u16) -> Option<&Forge> {
    for forge in &settings.forges {
        if forge.number() == number {
            return Some(forge);
        }
    }
    None
}

pub(super) fn bounds(env_limits: &Limits, forge: &Forge) -> Bounds {
    match &forge.kind {
        Kind::Forgejo(_) => {
            Bounds { token_bytes: env_limits.token_bytes, name_bytes: 0, key_bytes: 0, installations: 0 }
        }
        Kind::GitHub(given) => Bounds {
            token_bytes: env_limits.token_bytes,
            name_bytes: given.limits.name_bytes,
            key_bytes: given.limits.key_bytes,
            installations: given.limits.installations,
        },
    }
}

/// A host failure is about a Forgejo's admin or a GitHub App, naming the plan.
pub(super) fn about(forge: &Forge, plan: &Plan, why: Why) -> Failure {
    match &forge.kind {
        Kind::Forgejo(given) => {
            Failure { forge: given.forge, step: Stage::Admin, subject: given.admin_name.clone(), why }
        }
        Kind::GitHub(given) => Failure { forge: given.forge, step: Stage::App, subject: plan.name().into(), why },
    }
}

#[cfg(test)]
#[path = "host/tests.rs"]
mod tests;
