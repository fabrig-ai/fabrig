//! Real Ops domain on the conformance loop, retaining scripted non-person peers
//! (client/domain/testing.md, 5; examples.md, 10).
use crate::conformance::Store;
use crate::conformance::{self, Config, Ops, Systems as OpsSystems};
use jig_client_kit::harness::Observed;
use jig_client_kit::joint::truth::Truth;
use jig_conformance::Systems as Ports;
use jig_conformance::{Application, Clock, Harness, Input, Opaque, Output, Played, Reading, referee};
use jig_domain_core as core;
use jig_domain_core::engine::host;
use jig_domain_people as people;
use jig_ops_domain as root;
use skein_lib::Time;

pub type Rows = Store;

/// Commit positions read from durable owner rows, for replaying actual cuts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Milestone {
    Acceptance(u64),
    Outbox(u64),
    Made,
    MoveEnd,
}

pub struct Systems {
    pub conformance: OpsSystems,
    pub packets: Vec<root::Output>,
    pub truth: Truth,
    pub observations: Vec<Observed>,
    pub protocol: jig_client_kit::joint::referee::Referee,
    /// Whole authenticated requests observed at the actual root boundary.
    pub keyed_asks: Vec<(u64, [u8; 16], jig_domain_people::PartyIntent)>,
    pub application_asks: Vec<(u64, [u8; 16], jig_ops_domain_infrastructure::ApplicationRequest, [u8; 32])>,
    /// Opaque family request bytes that crossed the native component boundary.
    pub application_bytes: Vec<([u8; 16], Box<[u8]>)>,
    pub milestones: Vec<(Milestone, u64)>,
    /// The outside alert sender retains its whole notifications across a
    /// receiver crash; cold recovery redelivers without inventing new facts.
    pub alert_news: Vec<(bool, jig_ops_domain_observability::Alert)>,
    replay_news: bool,
    applied: u64,
    delayed_infrastructure: Vec<(u64, root::Output)>,
}

pub struct OpsApplication;

fn client_owned(delivery: &root::Output) -> bool {
    match delivery {
        root::Output::Party(
            core::engine::party::Out::Reply { .. }
            | core::engine::party::Out::Read { .. }
            | core::engine::party::Out::Delivery { .. }
            | core::engine::party::Out::WatchEnded { .. }
            | core::engine::party::Out::ApplicationWatchEnded { .. }
            | core::engine::party::Out::CarriedUnused { .. },
        )
        | root::Output::ApplicationDocument { .. }
        | root::Output::ApplicationRead { .. }
        | root::Output::Application { .. }
        | root::Output::PartyNow(
            core::engine::party::Out::RunText { .. }
            | core::engine::party::Out::WatchRefused { .. }
            | core::engine::party::Out::SignInRefused { .. },
        ) => true,
        root::Output::Party(_)
        | root::Output::PartyNow(_)
        | root::Output::IncidentAssociationRefused { .. }
        | root::Output::Account(_)
        | root::Output::Commit { .. }
        | root::Output::ConnectorLoad(_)
        | root::Output::Store(_)
        | root::Output::Observability(_)
        | root::Output::Infrastructure(_)
        | root::Output::Read { .. }
        | root::Output::Host { .. }
        | root::Output::ToChild(_)
        | root::Output::EngineApplication(_)
        | root::Output::ProjectMade { .. }
        | root::Output::Assemble(_)
        | root::Output::Stop => false,
    }
}

impl Application for OpsApplication {
    type Domain = root::Domain;
    type Store = Store;
    type Config = Config;
    type Systems = Systems;
    type Event = root::Event;
    type Output = Box<root::Output>;

    fn build(config: &Config) -> root::Domain {
        Ops::build(config)
    }
    fn step(domain: &mut root::Domain, config: &Config, clock: Clock, input: Input<root::Event>) {
        Ops::step(domain, config, clock, input);
    }
    fn release(domain: &mut root::Domain, config: &Config, clock: Clock) -> Vec<Output<root::Write, Self::Output>> {
        Ops::release(domain, config, clock)
    }
    fn due(domain: &root::Domain, config: &Config, clock: Clock) -> Option<root::Event> {
        Ops::due(domain, config, clock)
    }
    fn reclaim(domain: &mut root::Domain) {
        Ops::reclaim(domain);
    }
    fn peer(output: Self::Output) -> Played<Self> {
        if client_owned(&output) {
            return Played::Own(output);
        }
        match Ops::peer(output) {
            Played::Peer(peer) => Played::Peer(peer),
            Played::Back(event) => Played::Back(event),
            Played::Own(output) => Played::Own(output),
        }
    }
    fn event(event: core::Event) -> root::Event {
        Ops::event(event)
    }
}

#[must_use]
pub fn world(config: Config, seed: u64) -> Harness<OpsApplication> {
    let fixture = conformance::fixture(&config);
    Harness::with_trace(config, fixture, seed, false)
}

impl std::ops::Deref for Systems {
    type Target = OpsSystems;
    fn deref(&self) -> &Self::Target {
        &self.conformance
    }
}
impl std::ops::DerefMut for Systems {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.conformance
    }
}

impl Systems {
    pub(super) fn inbound(&mut self, store: &Rows, event: &mut root::Event) {
        if let root::Event::Party(core::engine::party::In::Act { act, carrying: None, .. }) = event
            && let jig_domain_contract::ops::Actor::Party { sign_in, key, .. } = &act.by
        {
            let intent = people::PartyIntent { scope: act.scope, ops: act.ops.clone(), compound: act.compound };
            self.keyed_asks.push((*sign_in, *key, intent));
        }
        if let root::Event::Application { sign_in, key, value, digest, .. } = event {
            self.application_asks.push((*sign_in, *key, value.clone(), *digest));
        }
        if let root::Event::Party(core::engine::party::In::Delivered { watcher }) = event {
            self.protocol.acknowledged(*watcher);
        }
        self.conformance.inbound(store, event);
    }
}

impl Ports<OpsApplication> for Systems {
    fn new(config: &Config, seed: u64) -> Self {
        Self {
            conformance: OpsSystems::new(config, seed),
            packets: Vec::new(),
            truth: Truth::default(),
            observations: Vec::new(),
            protocol: jig_client_kit::joint::referee::Referee::default(),
            keyed_asks: Vec::new(),
            application_asks: Vec::new(),
            application_bytes: Vec::new(),
            milestones: Vec::new(),
            alert_news: Vec::new(),
            replay_news: false,
            applied: 0,
            delayed_infrastructure: Vec::new(),
        }
    }

    fn cold(&mut self, store: &Rows, clock: Clock) -> Result<(), referee::Violation> {
        self.packets.clear();
        self.protocol.restarted();
        self.replay_news = true;
        self.conformance.cold(store, clock)
    }

    fn deliver(
        &mut self,
        store: &mut Rows,
        clock: Clock,
        mut delivery: Box<root::Output>,
    ) -> Result<Vec<root::Event>, referee::Violation> {
        match delivery.as_mut() {
            root::Output::ApplicationDocument { document, .. }
            | root::Output::ApplicationRead { answer: Ok(document), .. } => {
                self.conformance.client_document(store, document);
            }
            root::Output::Application { to, outcome } => {
                let reply = std::mem::replace(to, skein_lib::ReplyTo::new(skein_lib::Token::new(0))).into_token();
                *to = skein_lib::ReplyTo::new(reply);
                self.conformance.application_answer(reply.raw(), outcome);
            }
            _ => {}
        }
        // The finite response latency lets the person see the restarting panel.
        if let root::Output::Infrastructure(jig_ops_domain_infrastructure::SystemRequest::Apply { .. }) = *delivery {
            self.delayed_infrastructure
                .push((clock.now.checked_add(1_000_000_000).expect("finite system response"), *delivery));
            return Ok(Vec::new());
        }
        if client_owned(&delivery) {
            self.packets.push(*delivery);
            Ok(Vec::new())
        } else {
            self.conformance.deliver(store, clock, delivery)
        }
    }
    fn hosting(
        &mut self,
        store: &Rows,
        clock: Clock,
        part: host::Assemble,
    ) -> Result<Vec<root::Event>, referee::Violation> {
        self.conformance.hosting(store, clock, part)
    }
    fn call(
        &mut self,
        store: &Rows,
        clock: Clock,
        call: Opaque,
        number: u32,
    ) -> Result<Vec<root::Event>, referee::Violation> {
        self.conformance.call(store, clock, call, number)
    }
    fn ended(
        &mut self,
        domain: &root::Domain,
        store: &Rows,
        clock: Clock,
        channel: host::Channel,
        ended: Box<host::Ended>,
    ) -> Result<Reading<OpsApplication>, referee::Violation> {
        let Reading { event, end, invalid } = self.conformance.ended(domain, store, clock, channel, ended)?;
        Ok(Reading { event, end, invalid })
    }
    fn poll(
        &mut self,
        store: &mut Rows,
        clock: Clock,
        ready: bool,
        ports: &mut Vec<core::Event>,
    ) -> Result<Vec<root::Event>, referee::Violation> {
        let mut events = self.conformance.poll(store, clock, ready, ports)?;
        if ready && self.replay_news {
            self.replay_news = false;
            for (own, alert) in &self.alert_news {
                events.push(root::Event::Observability(jig_ops_domain_observability::Event::System(
                    jig_ops_domain_observability::SystemEvent::Alert { own: *own, alert: alert.clone() },
                )));
            }
        }
        let delayed = std::mem::take(&mut self.delayed_infrastructure);
        for (due, delivery) in delayed {
            if clock.now >= due {
                events.extend(self.conformance.deliver(store, clock, Box::new(delivery))?);
            } else {
                self.delayed_infrastructure.push((due, delivery));
            }
        }
        Ok(events)
    }
    fn observed(
        &mut self,
        store: &Rows,
        clock: Clock,
        peers: &jig_conformance::peers::Peers,
    ) -> Result<Vec<referee::Observed>, referee::Violation> {
        if self.applied != store.applied {
            for row in store.rows.values() {
                let milestone = match row {
                    root::Record::Core(core::Record::Core(core::CoreRecord::ProposalDecision(decision)))
                        if decision.choice == people::ProposalChoice::Accepted =>
                    {
                        match decision.proposer {
                            people::Proposer::Task(task) => Some(Milestone::Acceptance(task)),
                            people::Proposer::Party(_) => None,
                        }
                    }
                    root::Record::Infrastructure(jig_ops_domain_infrastructure::Record::Outbox(entry)) => {
                        Some(Milestone::Outbox(entry.key.task))
                    }
                    root::Record::Infrastructure(jig_ops_domain_infrastructure::Record::Made { .. }) => {
                        Some(Milestone::Made)
                    }
                    root::Record::Infrastructure(jig_ops_domain_infrastructure::Record::ApplicationAnswer {
                        outcome: jig_ops_domain_infrastructure::ApplicationOutcome::MovedEnd { .. },
                        ..
                    }) => Some(Milestone::MoveEnd),
                    root::Record::Core(_) | root::Record::Infrastructure(_) | root::Record::Observability(_) => None,
                };
                if let Some(milestone) = milestone
                    && !self.milestones.iter().any(|(found, _)| *found == milestone)
                {
                    self.milestones.push((milestone, store.applied));
                }
            }
            self.applied = store.applied;
            let rows = conformance::store::projected_rows(store);
            self.observations.extend(self.truth.applied(jig_core_kit::store_peer::DurableSnapshot {
                commit: rows.applied,
                at: Time::from_nanos(clock.now),
                rows: rows.rows,
            }));
        }
        self.conformance.observed(store, clock, peers)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jig_conformance::Durable;

    #[test]
    fn shared_projection_matches_separate_observers_at_one_revision() {
        let mut world = conformance::night(17, jig_conformance::Cut::None);
        let config = Config::new(17, conformance::Story::Night);
        let clock = world.clock();
        let mut joint = Systems::new(&config, 17);
        let expected = world.systems.observed(&world.store, clock, &world.peers).expect("inline observations");
        let mut truth = Truth::default();
        let view = world.store.view(true);
        let client = truth.applied(jig_core_kit::store_peer::DurableSnapshot {
            commit: view.applied,
            at: Time::from_nanos(clock.now),
            rows: view
                .rows
                .values()
                .map(|row| {
                    let row = jig_test_domain::Record::Core((*row).clone());
                    (row.key(), row)
                })
                .collect(),
        });
        let mut inline = OpsSystems::new(&config, 17);
        let observed = joint.observed(&world.store, clock, &world.peers).expect("joint observations");
        assert_eq!(observed, inline.observed(&world.store, clock, &world.peers).expect("isolated inline observations"));
        assert!(expected.is_empty(), "the inline world already observed this revision");
        assert_eq!(joint.observations, client);
    }
}
