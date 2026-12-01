//! A scripted store and connector restore peer for engine step fixtures (jig/docs/design/domain/testing.md, 4).
use jig_domain_contract::{Ask, Connector, Up, lifecycle};
use jig_domain_core::test_access;
use jig_domain_core::{
    Limits, Record,
    engine::{self, Engine, Peer, Resume, application, store},
    start::{Failure, Phase},
};
use skein_lib::{Env, Queue, Token};

#[derive(Debug)]
pub enum Exchange {
    Load { load: Token, ranges: Box<[jig_domain_core::RestoreRange]>, after: Option<store::Cursor> },
    Restore(Connector),
    Switch,
    Commit(Resume),
}

/// Play the start's peers by answering their next exchange. Leave writes and ordinary outputs in order.
pub struct Start {
    pub engine: Engine,
    pub env: Env<Limits>,
    pub out: Queue<engine::Request>,
    pub phases: Vec<Option<Phase>>,
    pub next: Option<Exchange>,
}

impl Start {
    #[must_use]
    pub fn new(engine: Engine, env: Env<Limits>, pending: bool) -> Self {
        let mut start = Self { engine, env, out: Queue::uncapped(), phases: Vec::new(), next: None };
        start.step(engine::Event::Store(store::In::Opened { pending }));
        assert_eq!(start.phases, [Some(Phase::LoadCore)]);
        start
    }

    pub fn step(&mut self, input: engine::Event) {
        let mut out = Queue::uncapped();
        engine::step(&mut self.engine, &self.env, input, &mut out);
        while let Some(output) = out.pop() {
            let exchange = match output {
                engine::Request::Now(Peer::Application(application::Out::Start { phase })) => {
                    self.phases.push(phase);
                    continue;
                }
                engine::Request::Held(Peer::Store(store::Out::Load {
                    load,
                    range: store::Range::Start { ranges, after },
                })) => Exchange::Load { load, ranges, after },
                engine::Request::Ask(connector, Ask::Lifecycle(lifecycle::Ask::Restore { .. })) => {
                    Exchange::Restore(connector)
                }
                engine::Request::Held(Peer::Store(store::Out::Switch)) => Exchange::Switch,
                engine::Request::Held(Peer::Resume(resume)) => Exchange::Commit(resume),
                other => {
                    self.out.push(other);
                    continue;
                }
            };
            assert!(self.next.replace(exchange).is_none(), "a start has one outstanding exchange");
        }
    }

    pub fn page(&mut self, items: Box<[store::Item]>, next: Option<store::Cursor>) {
        let Some(Exchange::Load { load, .. }) = self.next.take() else { panic!("the store was asked for a page") };
        self.step(engine::Event::Store(store::In::Loaded {
            load,
            result: store::Answer::Rows(store::Rows::Start { items, next }),
        }));
    }

    /// Keep loading, so a fixture can inspect each row before finishing the walk.
    pub fn record(&mut self, record: Record) {
        let Some(Exchange::Load { load, .. }) = self.next.as_ref() else { panic!("the store was asked for a row") };
        let cursor = store::Cursor { interval: 0, after: Box::new(load.raw().to_be_bytes()) };
        self.page(Box::new([store::Item::Record(record)]), Some(cursor));
    }

    /// Answer one start exchange with an empty page or a peer acknowledgement.
    pub fn advance(&mut self) {
        if matches!(self.next, Some(Exchange::Load { .. })) {
            self.page(Box::new([]), None);
            return;
        }
        let input = match self.next.take().expect("an outstanding start exchange") {
            Exchange::Load { .. } => unreachable!("pages are answered above"),
            Exchange::Restore(connector) => engine::Event::Connector(
                connector,
                Up::Lifecycle(lifecycle::Up::Done { stage: lifecycle::RestartStage::Restored }),
            ),
            Exchange::Switch => engine::Event::Store(store::In::Switched),
            Exchange::Commit(resume) => engine::Event::Resume(resume),
        };
        self.step(input);
    }

    pub fn assert_phase(&self, phase: Phase) {
        assert_eq!(self.phases.last(), Some(&Some(phase)));
    }

    /// Complete the inbox and restore exchanges, observing the engine enter Link.
    pub fn link(&mut self) {
        self.assert_phase(Phase::LoadCore);
        self.advance();
        self.assert_phase(Phase::LoadInbox);
        self.advance();
        for connector in Box::<[u16]>::from(test_access::core(&self.engine).config.connectors()) {
            self.assert_phase(Phase::RestoreConnector { connector });
            assert!(matches!(self.next, Some(Exchange::Restore(found)) if found == Connector(connector)));
            self.advance();
        }
        assert!(self.phases.contains(&Some(Phase::Link)));
    }

    /// Inspect a refusal by the output on the application port; nothing follows it in this start.
    pub fn refused(&mut self, phase: Phase, failure: &Failure) {
        assert!(self.next.is_none());
        assert!(matches!(self.out.pop(), Some(engine::Request::Now(Peer::Application(application::Out::Refused {
            phase: found_phase, failure: found,
        }))) if found_phase == phase && &found == failure));
    }

    /// Restore the minimal deployment row for a fixture that is not a fresh seed.
    pub fn deployment(&mut self, header: jig_domain_core::Deployment) {
        let commits = header.commits;
        self.record(Record::Core(jig_domain_core::CoreRecord::Deployment(header)));
        assert!(matches!(self.out.pop(), Some(engine::Request::Now(Peer::Application(application::Out::Numbered {
            commits: found,
        }))) if found == commits));
    }

    /// Run until the durable wires mark, but don't acknowledge it yet.
    pub fn before_open(&mut self) {
        for _ in 0..32 {
            if self.phases.last() == Some(&Some(Phase::Wires)) {
                assert!(matches!(self.next, Some(Exchange::Commit(_))));
                return;
            }
            self.advance();
        }
        panic!("bounded start reaches Wires");
    }

    pub fn open(&mut self) {
        for _ in 0..32 {
            if self.phases.last() == Some(&None) {
                return;
            }
            self.advance();
        }
        panic!("bounded start opens");
    }
}
