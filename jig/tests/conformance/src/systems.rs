//! The testing connectors' two systems and the test application's protocol stand.
use crate::{Config, Delivery, Engine, Testing, core, finding, root, scenarios};
use core::engine::host::{self, Assemble};
use jig_conformance::{
    Clock, Opaque, Peers, Reading, Systems,
    referee::{Observed, Violation},
};
use jig_core_kit::{
    Store,
    conformance::Observer,
    protocol::{ObservedCall, Stand},
};
use jig_domain_contract as jig;
use jig_test_connector as connector;
use jig_test_store::{StoreOut, Up};
use jig_test_system::System;
use skein_lib::Duration;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Neighbours {
    pub fakes: [System; 2],
    observer: Observer,
    protocol: Stand,
    pub creating: jig_test_profile::fixtures::Creating,
    pub busy_events: Vec<String>,
    pub hold_writes: bool,
    pub pending_writes: Vec<(u16, connector::SystemRequest)>,
    pub pending_asks: Vec<(u8, jig_domain_people::PartyIntent)>,
    pub next_fault: jig_test_system::Fault,
    pub scenario: Option<jig_conformance::scenarios::Scenario>,
    pub children: Vec<u64>,
    pub initial_assignments: usize,
    pub pending_proposal: Option<u64>,
    pub saved_deadline: Option<skein_lib::Wall>,
    fault: crate::negative::Fault,
    pub(crate) routes: Vec<Observed>,
    pub(crate) query: scenarios::queries::State,
    pub(crate) lifecycle: scenarios::lifecycle::State,
    reads: usize,
    watches: usize,
    replies: usize,
    limits: core::Limits,
}

impl Neighbours {
    pub(super) fn inbound(
        &mut self,
        store: &Store,
        clock: Clock,
        mut event: root::Event,
    ) -> Result<root::Event, Violation> {
        self.observer.inbound(store, clock.now, &mut event).map_err(finding)?;
        Ok(event)
    }
}

impl Systems<Testing> for Neighbours {
    fn new(config: &Config, seed: u64) -> Self {
        use jig_conformance::scenarios::Scenario;
        let (configuration, limits) = config.root();
        let mut fakes = [System::new(), System::new()];
        if matches!(config.scenario, Some(Scenario::ChangedJudge | Scenario::NarrowingPolicy)) {
            fakes[1].other_hand(&jig_test_connector_kit::path(1, 1), 13);
        }
        Self {
            fakes,
            protocol: Stand::new(limits.engine),
            creating: jig_test_profile::fixtures::Creating::new(&configuration.core, limits.engine.tasks.tree_tasks),
            observer: Observer::recording(&configuration),
            busy_events: Vec::new(),
            hold_writes: false,
            pending_writes: Vec::new(),
            pending_asks: Vec::new(),
            next_fault: jig_test_system::Fault::None,
            scenario: config.scenario,
            children: Vec::new(),
            initial_assignments: 0,
            pending_proposal: None,
            saved_deadline: None,
            fault: config.fault,
            routes: Vec::new(),
            query: scenarios::queries::State::default(),
            lifecycle: scenarios::lifecycle::State::new(seed),
            limits: limits.engine,
            reads: 0,
            watches: 0,
            replies: 0,
        }
    }

    fn deliver(&mut self, store: &mut Store, clock: Clock, delivery: Delivery) -> Result<Vec<root::Event>, Violation> {
        let delivery = crate::negative::delivery(self.fault, delivery);
        let mut delivery = match delivery {
            Delivery::Busy(event) => {
                self.busy_events.push(format!("{event:?}"));
                return Ok(Vec::new());
            }
            Delivery::Staged(ask) => return Ok(self.protocol.scripted_take_up(ask)),
            Delivery::Held(delivery) => delivery,
            Delivery::Peer(_) => unreachable!("peer deliveries are played by the kit"),
        };
        self.observer.delivered(clock.now, &mut delivery).map_err(finding)?;
        let input = match delivery {
            root::Delivery::Projection { connector, feed } if feed.closing => Some(root::Event::connector_up(
                connector,
                jig::Up::Projections(jig::projections::Up::Settled { goal: feed.goal.number }),
            )),
            root::Delivery::System { connector: number, call } => {
                if self.fault == crate::negative::Fault::RepeatedEffect {
                    crate::negative::repeat(&mut self.fakes[usize::from(number - 1)], &call);
                }
                let mut fault = jig_test_system::Fault::None;
                if matches!(call, connector::SystemRequest::Apply { .. }) {
                    if self.hold_writes {
                        self.pending_writes.push((number, call));
                        return Ok(Vec::new());
                    }
                    fault = std::mem::replace(&mut self.next_fault, jig_test_system::Fault::None);
                }
                let event = self.fakes[usize::from(number - 1)].answer(call, fault);
                Some(root::Event::Connector { number, event: connector::Event::System(event) })
            }
            root::Delivery::LostRead { connector, resource, call, .. } => Some(root::Event::WriterRead {
                connector,
                resource,
                event: self.fakes[usize::from(connector - 1)].answer(call, jig_test_system::Fault::None),
            }),
            root::Delivery::Procedure { connector: number, code, context, .. } => Some(root::Event::Connector {
                number,
                event: root::procedure_input(&context, code, jig_test_connector_kit::path(1, 1)),
            }),
            root::Delivery::ConnectorLoad { number, after } => {
                store.ask(StoreOut::ConnectorLoad { number, after });
                None
            }
            _ => None,
        };
        input.into_iter().map(|event| self.inbound(store, clock, event)).collect()
    }

    fn hosting(&mut self, _: &Store, _: Clock, assemble: Assemble) -> Result<Vec<root::Event>, Violation> {
        let answer = match assemble {
            Assemble::Read { to, key, kind: core::reads::RunReadKind::Settings, answer, .. } => {
                self.protocol.settings_answer(
                    to.into_token(),
                    key,
                    &core::SettingsAnswer::from_read(*answer).expect("settings answer"),
                )
            }
            Assemble::Effect { to, key, part } => self.protocol.answer(to.into_token(), key, &part, false),
            Assemble::Answer { to, key, part, .. } => self.protocol.answer(to.into_token(), key, &part, true),
            _ => None,
        };
        Ok(answer.into_iter().collect())
    }

    fn call(&mut self, _: &Store, _: Clock, call: Opaque, number: u32) -> Result<Vec<root::Event>, Violation> {
        let Opaque { channel, run, attempt, name, tool, input, writes } = call;
        Ok(vec![self.protocol.arrival(
            channel.0,
            run,
            attempt,
            ObservedCall { name, tool, input, writes },
            Some(number),
            Duration::from_secs(1),
        )])
    }

    fn ended(
        &mut self,
        _: &Engine,
        _: &Store,
        _: Clock,
        channel: host::Channel,
        mut ended: Box<host::Ended>,
    ) -> Result<Reading<Testing>, Violation> {
        use jig_domain_tasks::{End, TaskResult};
        if let Some(end) = &ended.end {
            if matches!(end, End::Finished { result: TaskResult::Report { words , .. }, .. } if words.as_ref() == b"with part")
            {
                // The test connector accepts Left and Forget without needing any resource state.
                ended.part = Some((jig::Connector(1), skein_lib::Token::new(1)));
            }
            return Ok(Reading::forward(channel, ended));
        }
        let host::Answer::Run(answer) = &ended.answer else { return Ok(Reading::forward(channel, ended)) };
        let jig_domain_link::Ending::Ended { outcome, .. } = &answer.ending else {
            return Err(finding("expected a scripted outcome".into()));
        };
        assert!(ended.end.is_none() && !ended.invalid, "the kit leaves the outcome to this stand");
        let (words, invalid) = if let Some(words) = outcome.strip_prefix(b"report:") {
            (words, false)
        } else if let Some(words) = outcome.strip_prefix(b"invalid:") {
            (words, true)
        } else {
            return Err(finding("expected report: or invalid: in the scripted outcome".into()));
        };
        ended.end = Some(End::Finished {
            result: TaskResult::Report { raised: Box::new([]), words: words.into() },
            cancel_delegates: false,
        });
        ended.invalid = invalid;
        Ok(Reading::forward(channel, ended))
    }

    fn poll(
        &mut self,
        store: &mut Store,
        clock: Clock,
        ready: bool,
        ports: &mut Vec<core::Event>,
    ) -> Result<Vec<root::Event>, Violation> {
        let inputs = store
            .answers()
            .into_iter()
            .map(|answer| match answer {
                Up::Root(event) => self.inbound(store, clock, event),
                Up::Ask(_) => panic!("adapter follows its own page continuations"),
            })
            .collect::<Result<Vec<_>, _>>()?;
        if ready {
            for (key, ask) in std::mem::take(&mut self.pending_asks) {
                let event = scenarios::party_ask(store, key, ask);
                ports.push(root::port_input(event).expect("scripted party uses its port"));
            }
        }
        Ok(inputs)
    }

    fn observed(&mut self, store: &Store, clock: Clock, peers: &Peers) -> Result<Vec<Observed>, Violation> {
        self.observer.systems(clock.now, &self.fakes).map_err(finding)?;
        for (reply, answer) in &peers.replies[self.replies..] {
            scenarios::lifecycle::delivered(self, *reply, answer);
        }
        self.replies = peers.replies.len();
        let reads = self.reads;
        let watches = self.watches;
        scenarios::queries::delivered(self, store, &peers.watches[watches..], &peers.reads[reads..]);
        self.reads = peers.reads.len();
        self.watches = peers.watches.len();
        let pending = std::mem::take(&mut self.routes);
        Ok(pending.into_iter().chain(self.observer.take()).collect())
    }

    fn cold(&mut self, _: &Store, _: Clock) -> Result<(), Violation> {
        self.pending_writes.clear();
        self.protocol = Stand::new(self.limits);
        Ok(())
    }
}
