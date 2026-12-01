//! Scripted peers played at the engine's ports (`jig/docs/design/domain/testing.md`, 5.1).
use crate::core::{self, Observer};
use crate::referee::{Observed, Promise, Violation};
use engine::engine::{application, host, party as port};
use jig_domain_accounts as accounts;
use jig_domain_core_vocabulary as engine;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use jig_fake_parties as parties;
use jig_fake_workers as workers;
use skein_lib::{Duration, Token, Wall};
use std::collections::BTreeMap;

type OpaqueFlight = (u64, u64, Box<[u8]>);
type OpaqueAnswer = (u64, u32, bool);

pub mod party;
mod worker;
pub(crate) use worker::Arrival;
pub use worker::{scripted_brief, scripted_end, scripted_message, scripted_operation, tool_operation};

/// A scripted worker's link, membership position, and scripts for assignments.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Worker {
    pub channel: u64,
    pub position: u32,
    pub slots: u32,
    pub local: bool,
    pub bounds: jig_domain_link::Bounds,
    pub scripts: Vec<Box<[workers::Script]>>,
}

/// A scripted party, with its create template already filled from the fixture's role.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Party {
    pub project: u32,
    pub role: parties::Role,
    pub first_to: u64,
    pub script: Box<[parties::Act]>,
    pub create: Option<jig_domain_contract::ops::party::Member>,
    pub goal_label: u32,
}

/// The start's replayable opening inputs. A fixture must not retain reply capabilities.
#[derive(Clone)]
pub(crate) enum Opening {
    Period { project: u32, period: u64, budget: u64, next: Option<Wall> },
    Account(accounts::Event),
}

impl Opening {
    pub(crate) fn describe(event: engine::engine::Event) -> Self {
        match event {
            engine::engine::Event::Application(application::In::Period { project, period, budget, next }) => {
                Self::Period { project, period, budget, next }
            }
            engine::engine::Event::Account(
                event @ (accounts::Event::Component(accounts::FromComponent::Granted { .. })
                | accounts::Event::Credential { .. }),
            ) => Self::Account(event),
            other => panic!("unsupported conformance fixture opening input: {other:?}"),
        }
    }

    pub(crate) fn input(&self, store: &core::Store<'_>) -> Option<engine::engine::Event> {
        match *self {
            Self::Period { project, period, budget, next } => {
                let held = engine::Key::Tasks(tasks::Key::Ledger(tasks::Funder::Period { project, period }));
                (!store.rows.contains_key(&held)).then_some(engine::engine::Event::Application(
                    application::In::Period { project, period, budget, next },
                ))
            }
            Self::Account(ref event) => Some(engine::engine::Event::Account(event.clone())),
        }
    }
}

/// Independent peers and the evidence a story reads. Addresses in the ledgers
/// are names, not reply capabilities.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Peers {
    pub workers: Vec<workers::Worker>,
    pub parties: Vec<parties::Party>,
    pub observer: Observer,
    pub start_phases: Vec<engine::start::Phase>,
    pub phase: Option<engine::start::Phase>,
    pub refused: Option<(engine::start::Phase, engine::start::Failure)>,
    pub ready: bool,
    pub drained: Vec<u64>,
    pub acts: Vec<people::Outcome>,
    pub projects: Vec<u32>,
    pub assignments: Vec<(u64, u64)>,
    pub calls: Vec<engine::CallPart>,
    pub upstream: Vec<workers::Up>,
    pub requests: Vec<parties::Up>,
    pub replies: Vec<(u64, people::Reply)>,
    pub reads: Vec<(u64, engine::reads::Answer)>,
    pub watches: Vec<(Token, Box<engine::documents::Document>)>,
    party_flights: BTreeMap<u64, usize>,
    party_marks: BTreeMap<usize, (u64, Option<u64>, parties::Role)>,
    call_hosts: BTreeMap<engine::CallKey, (u64, u32)>,
    opaque: BTreeMap<OpaqueFlight, OpaqueAnswer>,
}

impl Peers {
    pub(crate) fn new(observer: Observer, workers: &[Worker], parties: &[Party]) -> Self {
        Self {
            workers: workers
                .iter()
                .map(|worker| workers::Worker::new(worker.channel, worker.slots, worker.scripts.clone()))
                .collect(),
            parties: parties
                .iter()
                .map(|party| parties::Party::new(party.project, party.role, party.first_to, party.script.clone()))
                .collect(),
            observer,
            start_phases: Vec::new(),
            phase: None,
            refused: None,
            ready: false,
            drained: Vec::new(),
            acts: Vec::new(),
            projects: Vec::new(),
            assignments: Vec::new(),
            calls: Vec::new(),
            upstream: Vec::new(),
            requests: Vec::new(),
            replies: Vec::new(),
            reads: Vec::new(),
            watches: Vec::new(),
            party_flights: BTreeMap::new(),
            party_marks: BTreeMap::new(),
            call_hosts: BTreeMap::new(),
            opaque: BTreeMap::new(),
        }
    }

    pub(crate) fn cold(&mut self, now: u64, store: &core::Store<'_>, workers: &[Worker]) -> Result<(), Violation> {
        self.observer.cold_ports(now, store).map_err(finding)?;
        self.phase = None;
        self.refused = None;
        self.ready = false;
        self.party_flights.clear();
        self.party_marks.clear();
        self.call_hosts.clear();
        self.opaque.clear();
        for (worker, spec) in self.workers.iter_mut().zip(workers) {
            worker.restart_engine(spec.local);
        }
        for party in &mut self.parties {
            party.restart_engine();
        }
        Ok(())
    }

    pub(crate) fn application(&mut self, now: u64, applied: u64, output: &application::Out) -> Result<(), Violation> {
        self.observer.application_delivered(now, output).map_err(finding)?;
        match output {
            application::Out::Start { phase } => {
                self.phase = *phase;
                self.ready = phase.is_none();
                if let Some(phase) = phase {
                    self.start_phases.push(*phase);
                    if let Some(position) =
                        core::peers::restart_position(*phase, &self.observer.start_connectors).map_err(finding)?
                    {
                        self.observer.observe(now, Observed::RestartStage { position }).map_err(finding)?;
                    }
                }
            }
            application::Out::Refused { phase, failure } => {
                self.refused.get_or_insert_with(|| (*phase, failure.clone()));
            }
            application::Out::Drained => {
                self.drained.push(applied);
                self.observer.observe(now, Observed::Drained { at: applied }).map_err(finding)?;
            }
            application::Out::Acted { outcome, .. } => self.acts.push(outcome.clone()),
            application::Out::ProjectMade { project, .. } => self.projects.push(*project),
            _ => {}
        }
        Ok(())
    }

    pub(crate) fn account(request: &accounts::Request, validity: Duration) -> Option<engine::engine::Event> {
        if let accounts::Request::Component(request) = request {
            core::peers::account(*request, validity).map(engine::engine::Event::Account)
        } else {
            None
        }
    }

    pub(crate) fn inbound<'a>(
        &mut self,
        input: &mut engine::engine::Event,
        now: u64,
        store: impl FnOnce() -> core::Store<'a>,
    ) -> Result<(), Violation> {
        let observer = &mut self.observer;
        match input {
            engine::engine::Event::Party(value) => observer.inbound_party(store, now, value),
            engine::engine::Event::Hosting(host::Hosting::Act { act, carrying, .. })
            | engine::engine::Event::Application(application::In::Act { act, carrying, .. }) => {
                observer.inbound(store, now, act, carrying.as_ref())
            }
            engine::engine::Event::Host(_, host::In::Call(call)) => {
                if let host::Decoded::Act { completion, position, op, .. } = &call.decoded {
                    let key = engine::CallKey {
                        task: call.run.raw(),
                        attempt: call.attempt.raw(),
                        completion: *completion,
                        position: *position,
                    };
                    observer.run_act(store, now, key, op)
                } else {
                    Ok(())
                }
            }
            engine::engine::Event::Host(_, host::In::Up(jig_domain_link::LinkUp::Turn { run, attempt, turn })) => {
                observer.completion(now, run.raw(), attempt.raw(), turn.spent)
            }
            engine::engine::Event::Host(_, host::In::Ended(ended)) => {
                let end = ended.end.as_ref().filter(|_| !ended.invalid);
                return self.ended(now, ended.run, ended.attempt, run_spend(&ended.answer), end);
            }
            _ => Ok(()),
        }
        .map_err(finding)
    }

    pub(crate) fn ended(
        &mut self,
        now: u64,
        run: Token,
        attempt: Token,
        spent: Option<u64>,
        end: Option<&tasks::End>,
    ) -> Result<(), Violation> {
        let (run, attempt) = (run.raw(), attempt.raw());
        if let Some(end) = end {
            for seen in self.observer.intents.terminal(run, attempt, end) {
                self.observer.observe(now, seen).map_err(finding)?;
            }
        }
        if let Some(spent) = spent {
            self.observer.completion(now, run, attempt, spent).map_err(finding)?;
        }
        Ok(())
    }
}

pub(crate) fn run_spend(answer: &host::Answer) -> Option<u64> {
    match answer {
        host::Answer::Run(answer) => Some(answer.spent),
        host::Answer::Job(_) => None,
    }
}

pub(crate) fn finding(why: String) -> Violation {
    Violation { promise: Promise::Commit, why }
}
