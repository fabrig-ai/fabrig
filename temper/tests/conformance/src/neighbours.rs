//! Temper's independent systems: forge, protocol codecs, and story-side clients.
use crate::{
    Config, Delivery, Domain, Event, Temper, chat, link, observations, oracle, scenarios, start_work, stories,
    systems::FakeForge, work_caller,
};
use jig_conformance::{Clock, Opaque, Reading, Systems, peers::Peers, referee as r};
use jig_domain_contract::ops;
use jig_domain_core::engine::{Event as Port, host, party};
use jig_domain_people as people;
use observations::Store;
use skein_lib::{Duration, ReplyTo, Token, Wall};
use std::collections::{BTreeMap, BTreeSet};
use temper_engine_domain::{self as root, Event as Input, PartyInput, Request, StoreRequest, WorkerRequest};
use temper_engine_domain_forge as forge;
use temper_engine_domain_world::protocol::Protocol;

type Scenario = jig_conformance::scenarios::Scenario;

pub struct Neighbours {
    pub forge: FakeForge,
    pub(crate) state: StoryState,
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "forge attachment and caller bootstrap have independent lifecycle flags"
)]
pub(crate) struct StoryState {
    pub(crate) seed: u64,
    pub(crate) scenario: Option<Scenario>,
    pub(crate) story: Option<stories::Story>,
    pub(crate) oracle: oracle::Replies,
    pub(crate) protocol: Protocol,
    opaque: BTreeSet<Box<[u8]>>,
    pub(crate) push_reply: Option<(root::wire::Asking, Result<(), String>)>,
    pub(crate) sign_in: Option<u64>,
    pub(crate) adopted: bool,
    adopting: bool,
    chatted: bool,
    connected: bool,
    replies: usize,
    reads: usize,
    watches: usize,
    delivered: Vec<Token>,
    pub(crate) ask_bodies: BTreeMap<u64, (u64, [u8; 16], people::PartyIntent)>,
    ask_retries: BTreeMap<u64, u64>,
    pub(crate) calls: BTreeMap<u64, (u64, u64, root::Call)>,
    pub(crate) retries: BTreeMap<u64, u64>,
    pub(crate) answers: Vec<root::CallAnswer>,
    pub(crate) assignments: Vec<root::Assignment>,
    pub(crate) pending_proposal: Option<u64>,
    pub(crate) saved_deadline: Option<Wall>,
    pub(crate) initial_assignments: usize,
    pub(crate) changes: Vec<u64>,
    pub(crate) children: Vec<u64>,
    pub(crate) lifecycle: scenarios::lifecycle::State,
    pub(crate) query: scenarios::queries::State,
    pub(crate) branches: Vec<Box<[u8]>>,
    pub(crate) reported: BTreeMap<u64, skein_forge::api::Commit>,
    pub(crate) uncertain: BTreeMap<r::EffectKey, u16>,
    pub(crate) observed: Vec<r::Observed>,
    expenses: observations::Expenses,
    expense_commit: Option<u64>,
    #[cfg(test)]
    inspected: u64,
}

impl StoryState {
    fn new(config: &Config) -> Self {
        Self {
            seed: config.seed,
            scenario: config.scenario,
            story: config.story,
            oracle: oracle::Replies::default(),
            protocol: Protocol::default(),
            opaque: BTreeSet::new(),
            push_reply: None,
            sign_in: None,
            adopted: false,
            adopting: false,
            chatted: false,
            connected: false,
            replies: 0,
            reads: 0,
            watches: 0,
            delivered: Vec::new(),
            ask_bodies: BTreeMap::new(),
            ask_retries: BTreeMap::new(),
            calls: BTreeMap::new(),
            retries: BTreeMap::new(),
            assignments: Vec::new(),
            answers: Vec::new(),
            pending_proposal: None,
            saved_deadline: None,
            initial_assignments: 0,
            changes: Vec::new(),
            children: Vec::new(),
            lifecycle: scenarios::lifecycle::State::new(config.seed),
            query: scenarios::queries::State::default(),
            branches: Vec::new(),
            reported: BTreeMap::new(),
            uncertain: BTreeMap::new(),
            observed: Vec::new(),
            expenses: observations::Expenses::default(),
            expense_commit: None,
            #[cfg(test)]
            inspected: 0,
        }
    }

    fn party(&mut self, store: &Store, clock: Clock, peers: &Peers) {
        for (name, reply) in &peers.replies[self.replies..] {
            match reply {
                people::Reply::SignedIn { sign_in, .. } => self.sign_in = Some(*sign_in),
                people::Reply::Again(_) | people::Reply::Full { .. } if self.ask_bodies.contains_key(name) => {
                    self.ask_retries.insert(*name, clock.now + 1_000_000_000);
                }
                _ => {
                    self.ask_bodies.remove(name);
                }
            }
            scenarios::lifecycle::delivered(
                self,
                &root::Delivery::WebReply { to: address(*name), reply: reply.clone() },
            );
        }
        self.replies = peers.replies.len();
        for (name, answer) in &peers.reads[self.reads..] {
            scenarios::queries::delivered(
                self,
                store,
                &root::Delivery::Read { reply: address(*name), answer: answer.clone() },
            );
        }
        self.reads = peers.reads.len();
        for (watcher, document) in &peers.watches[self.watches..] {
            self.delivered.push(*watcher);
            scenarios::queries::delivered(
                self,
                store,
                &root::Delivery::Document { watcher: *watcher, document: document.clone() },
            );
        }
        self.watches = peers.watches.len();
    }
}

fn address(name: u64) -> ReplyTo {
    ReplyTo::new(Token::new(name))
}

pub(crate) fn act(name: u64, sign_in: u64, key: [u8; 16], intent: people::PartyIntent) -> Port {
    Port::Party(party::In::Act {
        act: Box::new(ops::Act {
            by: ops::Actor::Party { reply: address(name), sign_in, key },
            scope: intent.scope,
            ops: intent.ops,
            compound: intent.compound,
        }),
        carrying: None,
        models: Box::new([]),
    })
}

fn adoption(sign_in: u64) -> Input {
    Input::Party(PartyInput::Application {
        scope: people::ApplicationScope::Project(1),
        reply_to: address(91),
        sign_in,
        key: [91; 16],
        digest: [5; 32],
        carried: None,
        request: root::Application::Forge(forge::Ask::Adopt(forge::Adoption {
            project: 1,
            home: true,
            forge: temper_engine_forge_world::REPO.forge,
            host: b"forge.example".as_slice().into(),
            owner: b"org".as_slice().into(),
            name: b"repo".as_slice().into(),
            prefix: b"temper/".as_slice().into(),
            role: forge::Role::Owned,
            landing: b"main".as_slice().into(),
            ci: true,
            checks: Box::new([]),
        })),
    })
}

impl Systems<Temper> for Neighbours {
    fn new(config: &Config, seed: u64) -> Self {
        let mut forge = FakeForge::with_method(
            seed,
            if config.story == Some(stories::Story::RepairCi) { 0 } else { 1000 },
            work_caller(config.scenario, config.story),
        );
        forge.lose_merge_answer = config.story == Some(stories::Story::LostMerge);
        forge.lose_issue_answer = config.story == Some(stories::Story::IssueCreation);
        forge.merge_only = config.story == Some(stories::Story::OtherHand)
            || matches!(config.scenario, Some(Scenario::OtherHand | Scenario::ChangedJudge));
        Self { forge, state: StoryState::new(config) }
    }

    fn deliver(&mut self, store: &mut Store, clock: Clock, output: Delivery) -> Result<Vec<Event>, r::Violation> {
        let request = match output {
            Delivery::Workspace(assignment) => {
                if !self.state.assignments.iter().any(|a| (a.task, a.attempt) == (assignment.task, assignment.attempt))
                {
                    self.state.assignments.push(*assignment);
                }
                return Ok(Vec::new());
            }
            Delivery::StoryCall { name, answer } => {
                self.state.relayed(name, &answer);
                return Ok(Vec::new());
            }
            Delivery::Root(request) => request,
        };
        let request = match *request {
            Request::Worker(WorkerRequest::Deliver(root::Delivery::Host(host))) => {
                if let root::HostDelivery::Asked { asking, answer, .. } = *host {
                    link::push_answer(&mut self.state, asking, &answer);
                    return Ok(Vec::new());
                }
                Request::Worker(WorkerRequest::Deliver(root::Delivery::Host(host)))
            }
            request => request,
        };
        let rendered_by_codec = match &request {
            Request::Worker(WorkerRequest::Deliver(root::Delivery::Host(delivery))) => {
                if let root::HostDelivery::Render { name, .. } = delivery.as_ref() {
                    self.state.opaque.remove(name)
                } else {
                    false
                }
            }
            _ => false,
        };
        self.state.protocol.host_calls = rendered_by_codec;
        let reply = self.state.protocol.play(request);
        self.state.protocol.host_calls = false;
        let request = match reply {
            Ok(events) => return Ok(events.into_iter().map(Event::Root).collect()),
            Err(request) => *request,
        };
        let events = match request {
            Request::Store(StoreRequest::Load { owner, range, after, most, .. }) => {
                let (rows, next) = store.page(&range, after.as_ref(), most);
                let mut replies = store.take_missing(owner);
                replies.push(root::StoreInput::Loaded { owner, rows, next });
                replies.into_iter().map(Input::Store).collect()
            }
            Request::Store(StoreRequest::Checkpoint { token }) => vec![Input::Store(store.checkpoint(token))],
            Request::Store(StoreRequest::Catalogue { names }) => {
                store.catalogue(names);
                Vec::new()
            }
            Request::Forge { call, repository, op } => self.forge.call(store, clock, call, repository, op),
            Request::Party(root::PartyRequest::Deliver(delivery)) => {
                if let root::Delivery::Application { to, outcome } = &delivery
                    && *to == address(91)
                {
                    assert!(matches!(
                        outcome,
                        Some(root::ApplicationAnswer::Adopt(forge::ApplicationOutcome::Adopted(_)))
                    ));
                    self.state.adopted = true;
                    self.state.observed.push(r::Observed::Released { requires: vec![r::Receipt::Party(1, [91; 16])] });
                }
                if let root::Delivery::Application { to, outcome } = &delivery
                    && (*to == address(92)
                        || (*to == address(82) && self.state.story == Some(stories::Story::GoalIssue)))
                {
                    assert!(
                        matches!(outcome, Some(root::ApplicationAnswer::Work(forge::WorkOutcome::Started { .. }))),
                        "work caller: {outcome:?}"
                    );
                }
                self.state.oracle.receive(&delivery);
                Vec::new()
            }
            _ => Vec::new(),
        };
        Ok(events.into_iter().map(Event::Root).collect())
    }

    fn hosting(&mut self, _: &Store, _: Clock, assemble: host::Assemble) -> Result<Vec<Event>, r::Violation> {
        // The root owns preparation and translates its renders to HostDelivery.
        unreachable!("Temper keeps its own hosting continuation: {assemble:?}")
    }

    fn call(&mut self, _: &Store, _: Clock, call: Opaque, _: u32) -> Result<Vec<Event>, r::Violation> {
        self.state.opaque.insert(call.name.clone());
        Ok(vec![Event::Call(
            call.channel.0,
            Box::new(jig_domain_link::LinkUp::Call {
                contract: Protocol::TOOL_CONTRACT,
                run: call.run,
                attempt: call.attempt,
                call: call.name,
                tool: call.tool,
                writes: call.writes,
                input: call.input,
                deadline: Duration::from_secs(10),
            }),
        )])
    }

    fn ended(
        &mut self,
        domain: &Domain,
        _: &Store,
        _: Clock,
        channel: host::Channel,
        ended: Box<host::Ended>,
    ) -> Result<Reading<Temper>, r::Violation> {
        let parts = self.state.parts(ended.run.raw());
        let (event, end, invalid) = Protocol::scripted_end(&domain.root, channel.0, *ended, parts);
        Ok(Reading { event: Event::Root(event), end, invalid })
    }

    fn poll(
        &mut self,
        store: &mut Store,
        clock: Clock,
        ready: bool,
        ports: &mut Vec<Port>,
    ) -> Result<Vec<Event>, r::Violation> {
        let mut events = self.forge.poll(clock);
        if !self.state.connected {
            self.state.connected = true;
            events.push(Input::Credential { number: 1, generation: 1, valid: Duration::from_secs(3600) });
            events.push(Input::Forge(Box::new(forge::Event::Connection {
                forge: temper_engine_forge_world::REPO.forge,
                state: forge::Connection::Connected { id: 1, login: b"bot".as_slice().into() },
            })));
        }
        if ready {
            ports.extend(self.state.delivered.drain(..).map(|watcher| Port::Party(party::In::Delivered { watcher })));
            self.state.retry_parties(clock.now, ports);
            events.extend(link::retried(&mut self.state, clock.now));
            if let Some(sign_in) = self.state.sign_in {
                if !self.state.adopting {
                    self.state.adopting = true;
                    events.push(adoption(sign_in));
                }
                if self.state.adopted && !self.state.chatted {
                    if work_caller(self.state.scenario, self.state.story) {
                        if let Some(revision) = store.rows.values().find_map(|record| match record {
                            root::Record::Forge { row } => match row.as_ref() {
                                forge::Stored::DotTemperRevision(revision) => Some(revision),
                                _ => None,
                            },
                            root::Record::Core(_) => None,
                        }) {
                            if let Some(refused) = &revision.refused {
                                panic!("fixture ways: {}", String::from_utf8_lossy(&refused.words));
                            }
                            assert!(revision.number > 0, "fixture ways read");
                            self.state.chatted = true;
                            events.push(start_work(sign_in, 92, b"caller", b"work"));
                        }
                    } else {
                        self.state.chatted = true;
                        ports.push(act(92, sign_in, [92; 16], chat(&self.state, store, 1, b"work")));
                    }
                }
            }
        }
        Ok(events.into_iter().map(Event::Root).collect())
    }

    fn observed(&mut self, store: &Store, clock: Clock, peers: &Peers) -> Result<Vec<r::Observed>, r::Violation> {
        self.state.party(store, clock, peers);
        #[cfg(test)]
        if self.state.inspected != store.applied {
            self.state.inspected = store.applied;
            observations::verify_projection(store, &peers.observer);
        }
        let mut observations = std::mem::take(&mut self.state.observed);
        observations.extend(self.forge.take_observed());
        let expenses = &peers.workers[0].expenses;
        if self.state.expenses.refresh(expenses) || self.state.expense_commit != Some(store.applied) {
            // A new budget must be checked even when the worker hasn't spent again.
            self.state.expense_commit = Some(store.applied);
            #[cfg(test)]
            let before = observations.len();
            self.state.expenses.observe(&mut observations);
            #[cfg(test)]
            {
                let mut expected = Vec::new();
                observations::expenses(expenses, &mut expected);
                assert_eq!(&observations[before..], &expected);
            }
        }
        Ok(observations)
    }

    fn cold(&mut self, store: &Store, _: Clock) -> Result<(), r::Violation> {
        for record in store.rows.values() {
            if let root::Record::Forge { row } = record
                && let forge::Stored::Entry { entry, held: false } = row.as_ref()
                && entry.attempt.is_some()
            {
                let key = observations::key(store, entry);
                self.state.uncertain.insert(key, observations::parts(&entry.effect.write).0);
                self.state.observed.push(r::Observed::Uncertain { connector: 0, key });
            }
        }
        self.forge.generation += 1;
        self.state.connected = false;
        self.state.expense_commit = None;
        self.state.opaque.clear();
        self.state.retries.extend(self.state.calls.keys().map(|name| (*name, 0)));
        self.state.ask_retries.extend(self.state.ask_bodies.keys().map(|name| (*name, 0)));
        if !self.state.adopted {
            self.state.adopting = false;
        }
        Ok(())
    }
}

impl StoryState {
    pub(crate) fn parts(&self, task: u64) -> root::Parts {
        self.reported.get(&task).map_or_else(root::Parts::none, |&commit| {
            let repo = temper_engine_forge_world::REPO;
            Protocol::pushed_part(forge::tag(repo.forge, repo.repository), commit)
        })
    }

    fn retry_parties(&mut self, now: u64, ports: &mut Vec<Port>) {
        let due: Vec<_> = self.ask_retries.iter().filter_map(|(name, at)| (*at <= now).then_some(*name)).collect();
        for name in due {
            self.ask_retries.remove(&name);
            if let Some((sign_in, key, intent)) = self.ask_bodies.get(&name) {
                ports.push(act(name, *sign_in, *key, intent.clone()));
            }
        }
    }

    fn relayed(&mut self, name: u64, body: &[u8]) {
        let Some((task, attempt, body_at_call)) = self.calls.remove(&name) else {
            return;
        };
        let answer = &self
            .protocol
            .answers
            .iter()
            .rev()
            .find(|(named, _)| named.as_ref() == body)
            .expect("the stand rendered the relayed answer")
            .1;
        self.retries.remove(&name);
        if let root::CallAnswer::Proposed { proposal, .. } = answer {
            self.pending_proposal = Some(*proposal);
        }
        if !matches!(answer, root::CallAnswer::ForgeEffectDenied { answer: jig_domain_authority::Answer::Wait, .. }) {
            self.observed.push(r::Observed::Released {
                requires: vec![r::Receipt::Call(task, attempt, body_at_call.completion, body_at_call.position)],
            });
        }
        self.answers.push(answer.clone());
    }
}
