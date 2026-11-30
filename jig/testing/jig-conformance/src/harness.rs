//! One engine, one ordered store and independently scripted neighbours.
//! Applications translate boundaries; this loop owns commit application and
//! checks observations after every iteration (`domain/testing.md`, 5–6).
use crate::core::{self, Observer};
use crate::peers::{Arrival, Party, Peers, Worker, finding, run_spend};
use crate::referee::{Observed, Promise, Referee, Violation};
use crate::store_check::{self, StoreChecks};
use crate::trace::Trace;
use engine::engine::{application, host, store};
use jig_domain_core_vocabulary as engine;
use skein_lib::{Duration, Token};
use std::{collections::VecDeque, fmt::Debug, rc::Rc};

/// A durable store driven by the application-independent loop.
pub trait Durable: Sized {
    type Write: Debug;
    fn submit(&mut self, number: u64, writes: Box<[Self::Write]>, delay: u32);
    /// # Errors
    /// Returns the first failed numbered commit.
    fn tick(&mut self, hold: bool) -> Result<Option<u64>, u64>;
    fn release_held(&mut self) -> Option<u64>;
    /// # Errors
    /// Returns a recovery readback finding.
    fn crash(&mut self, seed: u64) -> Result<(), String>;
    /// # Errors
    /// Returns a recovery readback finding while replaying durable commits.
    fn fork(&self) -> Result<Self, String>;
    fn applied(&self) -> u64;
    /// No submitted commit or page remains in flight.
    fn idle(&self) -> bool;
    /// A durable answer remains held from the root.
    fn holding(&self) -> bool;

    /// Whether a generation is pending as the store opens.
    fn pending(&self) -> bool {
        panic!("{} does not play the conformance store port", std::any::type_name::<Self>())
    }
    /// Carry a released engine load or switch to the store.
    fn ask(&mut self, _: store::Out) {
        panic!("{} does not play the conformance store port", std::any::type_name::<Self>())
    }
    /// The store's ready engine answers, in order.
    fn answers(&mut self) -> Vec<store::In> {
        panic!("{} does not play the conformance store port", std::any::type_name::<Self>())
    }
    /// The store's core rows, pending writes and connector evidence.
    fn view(&self, _rows: bool) -> core::Store<'_> {
        panic!("{} does not project conformance store evidence", std::any::type_name::<Self>())
    }
}

impl<K: Ord + Clone + Debug, R: Clone + Debug> Durable for jig_fake_store::Store<K, R> {
    type Write = jig_fake_store::Write<K, R>;
    fn submit(&mut self, number: u64, writes: Box<[Self::Write]>, delay: u32) {
        Self::submit(self, number, writes, delay);
    }
    fn tick(&mut self, hold: bool) -> Result<Option<u64>, u64> {
        Self::tick(self, hold)
    }
    fn release_held(&mut self) -> Option<u64> {
        Self::release_held(self)
    }
    fn crash(&mut self, _: u64) -> Result<(), String> {
        Self::crash(self);
        Ok(())
    }
    fn fork(&self) -> Result<Self, String> {
        Ok(self.clone())
    }
    fn applied(&self) -> u64 {
        self.applied
    }
    fn idle(&self) -> bool {
        self.pending.is_empty() && !self.loading()
    }
    fn holding(&self) -> bool {
        !self.held.is_empty()
    }
}

/// Simulated time supplied to every application and fake.
#[derive(Clone, Copy, Debug)]
pub struct Clock {
    pub now: u64,
}

/// An input from a peer or the ordered store.
#[derive(Debug)]
pub enum Input<E> {
    /// An application's translated peer input.
    Event(E),
    /// One durable transaction's completion.
    Committed(u64),
    /// A transaction failed; later outputs must stop.
    Failed(u64),
}

/// What the application's journal released, without interpreting its records.
#[derive(Debug)]
pub enum Output<W, D> {
    /// One whole decision submitted to the store.
    Commit { number: u64, writes: Box<[W]> },
    /// A released peer output or a core-scripted load.
    Deliver(D),
    /// The failed store stopped the engine.
    Stop,
}

/// A finite run's evidence, retained independently of the engine.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outcome {
    pub commits: u64,
    pub checked: u64,
    pub iterations: u64,
    pub stopped: bool,
    pub crashes: Vec<u64>,
    /// Cuts whose forked children passed, in order. A child's list starts empty.
    pub forked: Vec<u64>,
}

/// A chosen crash just after durable application and before its acknowledgement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cut {
    /// Run without a selected crash.
    None,
    /// Crash after this numbered transaction becomes durable.
    AfterCommit(u64),
    /// Draw one cut from commit arrivals, replayable from its seed.
    Random { seed: u64 },
    /// Fork each commit from this number, taking the same cold restart in its child
    /// (`jig/docs/design/domain/testing.md`, 5).
    EachCommitFrom(u64),
}

/// A forked cut's story has ended well: end its child. In the parent, return.
pub fn cut_passed() {
    skein_fork::passed();
}

/// The application's root, translated at its released and incoming ports.
pub trait Application {
    type Domain;
    type Config: Clone;
    type Store: Durable;
    type Systems: Systems<Self>;
    type Event: Debug;
    type Output: Debug;

    fn build(config: &Self::Config) -> Self::Domain;
    fn step(domain: &mut Self::Domain, config: &Self::Config, clock: Clock, input: Input<Self::Event>);
    fn release(
        domain: &mut Self::Domain,
        config: &Self::Config,
        clock: Clock,
    ) -> Vec<Output<<Self::Store as Durable>::Write, Self::Output>>;
    fn due(domain: &Self::Domain, config: &Self::Config, clock: Clock) -> Option<Self::Event>;
    fn reclaim(domain: &mut Self::Domain);
    fn peer(output: Self::Output) -> Played<Self>;
    fn event(input: engine::engine::Event) -> Self::Event;
}

/// The destination of one output released by the root.
#[expect(clippy::large_enum_variant, reason = "the boundary moves the released port value whole")]
pub enum Played<A: Application + ?Sized> {
    Peer(engine::engine::Peer),
    Back(A::Event),
    Own(A::Output),
}

/// A scripted worker's application-encoded call.
pub struct Opaque {
    pub channel: host::Channel,
    pub run: Token,
    pub attempt: Token,
    pub name: Box<[u8]>,
    pub tool: Box<[u8]>,
    pub input: Box<[u8]>,
    pub writes: bool,
}

/// The root's input and the protocol's reading of the ending for the kit's evidence.
pub struct Reading<A: Application + ?Sized> {
    pub event: A::Event,
    pub end: Option<jig_domain_tasks::End>,
    pub invalid: bool,
}

impl<A: Application + ?Sized> Reading<A> {
    /// Forward a typed ending without adding or replacing any of its parts.
    #[must_use]
    pub fn forward(channel: host::Channel, ended: Box<host::Ended>) -> Self {
        let end = ended.end.clone();
        let invalid = ended.invalid;
        Self { event: A::event(engine::engine::Event::Host(channel, host::In::Ended(ended))), end, invalid }
    }
}

/// The application's systems' fakes and its protocol stand.
pub trait Systems<A: Application + ?Sized>: Sized {
    fn new(config: &A::Config, seed: u64) -> Self;
    fn deliver(&mut self, store: &mut A::Store, clock: Clock, output: A::Output) -> Result<Vec<A::Event>, Violation>;
    fn hosting(&mut self, store: &A::Store, clock: Clock, assemble: host::Assemble)
    -> Result<Vec<A::Event>, Violation>;
    fn call(&mut self, store: &A::Store, clock: Clock, call: Opaque, number: u32) -> Result<Vec<A::Event>, Violation>;
    /// Read a scripted worker terminal and add any application parts using the root's state.
    fn ended(
        &mut self,
        _domain: &A::Domain,
        _store: &A::Store,
        _clock: Clock,
        channel: host::Channel,
        ended: Box<host::Ended>,
    ) -> Result<Reading<A>, Violation> {
        Ok(Reading::forward(channel, ended))
    }
    fn poll(
        &mut self,
        store: &mut A::Store,
        clock: Clock,
        ready: bool,
        ports: &mut Vec<engine::engine::Event>,
    ) -> Result<Vec<A::Event>, Violation>;
    fn observed(&mut self, store: &A::Store, clock: Clock, peers: &Peers) -> Result<Vec<Observed>, Violation>;
    fn cold(&mut self, store: &A::Store, clock: Clock) -> Result<(), Violation>;
}

/// Independent scenario data, apart from the application's configuration.
pub struct Fixture<A: Application + ?Sized> {
    pub store: A::Store,
    pub observer: Observer,
    pub workers: Box<[Worker]>,
    pub parties: Box<[Party]>,
    pub opening: Box<[engine::engine::Event]>,
    pub validity: Duration,
    pub maximum: u64,
}

#[derive(Debug)]
#[expect(clippy::large_enum_variant, reason = "a queued port input retains its owned value until the step")]
enum Waiting<E> {
    Root(Input<E>),
    Port(engine::engine::Event),
    Ended(host::Channel, Box<host::Ended>),
}

struct Setup {
    observer: Observer,
    workers: Box<[Worker]>,
    parties: Box<[Party]>,
    opening: Box<[crate::peers::Opening]>,
    validity: Duration,
}

type ColdCut<A> = Box<dyn FnMut(&Harness<A>) -> Result<bool, Violation>>;

struct Kept<A: Application> {
    store: A::Store,
    config: A::Config,
    clock: Clock,
}

/// The application and its independent neighbours, driven by one ordered loop.
#[expect(
    clippy::struct_excessive_bools,
    reason = "loop stop, run reporting and isolated rehearsal have separate lifetimes"
)]
pub struct Harness<A: Application> {
    pub domain: A::Domain,
    pub systems: A::Systems,
    pub peers: Peers,
    pub store: A::Store,
    pub referee: Referee,
    pub trace: Trace,
    maximum: u64,
    config: A::Config,
    setup: Rc<Setup>,
    seed: u64,
    events: VecDeque<Waiting<A::Event>>,
    meter: skein_world::domain::heap::Meter,
    clock: Clock,
    iterations: u64,
    stopped: bool,
    cut: Cut,
    crashes: Vec<u64>,
    forked: Vec<u64>,
    forked_at: Option<u64>,
    fork_only: Option<Vec<u64>>,
    cold_cut: Option<ColdCut<A>>,
    store_checks: StoreChecks,
    kept: Option<Kept<A>>,
    finished: bool,
    cut_start: Option<u64>,
    cut_inspection: Option<Violation>,
    rehearsing: bool,
    rehearsed: bool,
}

impl<A: Application> Harness<A> {
    #[must_use]
    pub fn new(config: A::Config, fixture: Fixture<A>, seed: u64) -> Self {
        Self::start(config, fixture, seed, Trace::default())
    }

    #[must_use]
    pub fn with_trace(config: A::Config, fixture: Fixture<A>, seed: u64, enabled: bool) -> Self {
        Self::start(config, fixture, seed, Trace::with_enabled(enabled))
    }

    fn start(config: A::Config, fixture: Fixture<A>, seed: u64, trace: Trace) -> Self {
        eprintln!("application seed {seed}");
        let Fixture { store, mut observer, workers, parties, opening, validity, maximum } = fixture;
        observer.record();
        let setup = Rc::new(Setup {
            observer,
            workers,
            parties,
            validity,
            opening: opening.into_vec().into_iter().map(crate::peers::Opening::describe).collect(),
        });
        let peers = Peers::new(setup.observer.clone(), &setup.workers, &setup.parties);
        let referee = setup.observer.referee.clone();
        Self::open(ColdSnapshot {
            systems: A::Systems::new(&config, seed),
            config,
            setup,
            seed,
            peers,
            store,
            referee,
            trace,
            maximum,
            clock: Clock { now: 0 },
            iterations: 0,
            crashes: Vec::new(),
        })
    }

    fn open(snapshot: ColdSnapshot<A>) -> Self {
        let meter = skein_world::domain::heap::Meter::new();
        let domain = A::build(&snapshot.config);
        let events = VecDeque::from([Waiting::Port(engine::engine::Event::Store(store::In::Opened {
            pending: snapshot.store.pending(),
        }))]);
        Self {
            domain,
            systems: snapshot.systems,
            peers: snapshot.peers,
            store: snapshot.store,
            referee: snapshot.referee,
            trace: snapshot.trace,
            maximum: snapshot.maximum,
            config: snapshot.config,
            setup: snapshot.setup,
            seed: snapshot.seed,
            events,
            meter,
            clock: snapshot.clock,
            iterations: snapshot.iterations,
            stopped: false,
            cut: Cut::None,
            crashes: snapshot.crashes,
            forked: Vec::new(),
            forked_at: None,
            fork_only: None,
            cold_cut: None,
            store_checks: StoreChecks::one(snapshot.seed),
            kept: None,
            finished: false,
            cut_start: None,
            cut_inspection: None,
            rehearsing: false,
            rehearsed: false,
        }
    }

    /// Advance simulated time only; the root says which of its timers is due.
    pub fn advance(&mut self, nanos: u64) {
        self.clock.now = self.clock.now.checked_add(nanos).expect("scenario time fits");
    }

    pub fn send(&mut self, event: A::Event) {
        self.events.push_back(Waiting::Root(Input::Event(event)));
    }

    /// Queue an engine input, observed at the boundary before the root steps it.
    pub fn give(&mut self, event: engine::engine::Event) {
        self.events.push_back(Waiting::Port(event));
    }

    /// Feed a scripted worker's independently injected report through the kit's hosts' port.
    pub fn worker_report(&mut self, report: jig_fake_workers::Up) -> Result<(), Violation> {
        match self.peers.worker_event(&self.setup.workers, report, || self.store.view(true)) {
            Arrival::Port(event) => self.give(event),
            Arrival::Answered => {}
            Arrival::Ended(channel, ended) => self.events.push_back(Waiting::Ended(channel, ended)),
            Arrival::Opaque(call, number) => {
                let replies = self.systems.call(&self.store, self.clock, call, number)?;
                self.events.extend(replies.into_iter().map(|event| Waiting::Root(Input::Event(event))));
            }
        }
        Ok(())
    }

    pub fn crash(&mut self) -> Result<(), Violation> {
        self.crashes.push(self.store.applied());
        self.referee.observe(self.clock.now, Observed::Restart)?;
        self.store.crash(self.seed).map_err(once)?;
        self.events.clear();
        self.peers.cold(self.clock.now, &self.store.view(true), &self.setup.workers)?;
        self.systems.cold(&self.store, self.clock)?;
        if self.cut_start.is_none() {
            self.inspect()?;
        }
        self.domain = A::build(&self.config);
        self.give(engine::engine::Event::Store(store::In::Opened { pending: self.store.pending() }));
        self.stopped = false;
        Ok(())
    }

    pub fn release_commits(&mut self) {
        while let Some(number) = self.store.release_held() {
            self.events.push_back(Waiting::Root(Input::Committed(number)));
        }
    }

    pub fn iterate(&mut self) -> Result<bool, Violation> {
        if self.stopped {
            return Ok(false);
        }
        self.iterations += 1;
        self.advance(1_000_000);
        if !self.rehearsing {
            self.referee.observe(self.clock.now, Observed::Tick)?;
        }
        let pending = self.events.pop_front().or_else(|| self.due().map(|event| Waiting::Root(Input::Event(event))));
        if let Some(pending) = pending {
            let input = match pending {
                Waiting::Root(input) => input,
                Waiting::Port(mut event) => {
                    if !self.rehearsing {
                        self.peers.inbound(&mut event, self.clock.now, || self.store.view(true))?;
                    }
                    Input::Event(A::event(event))
                }
                Waiting::Ended(channel, ended) => {
                    let (run, attempt, spent) = (ended.run, ended.attempt, run_spend(&ended.answer));
                    let Reading { event, end, invalid } =
                        self.systems.ended(&self.domain, &self.store, self.clock, channel, ended)?;
                    if !self.rehearsing {
                        self.peers.ended(self.clock.now, run, attempt, spent, end.as_ref().filter(|_| !invalid))?;
                    }
                    Input::Event(event)
                }
            };
            self.inspect()?;
            self.trace.log(format_args!("input {input:?}"));
            A::step(&mut self.domain, &self.config, self.clock, input);
        }
        let outputs = A::release(&mut self.domain, &self.config, self.clock);
        let empty = outputs.is_empty();
        let mut back = VecDeque::new();
        for output in outputs {
            self.trace.log(format_args!("output {output:?}"));
            match output {
                Output::Commit { number, writes } => {
                    self.store.submit(number, writes, 0);
                    if !self.rehearsing {
                        let mut view = self.store.view(false);
                        let commit = view.pending.pop_back();
                        self.peers.observer.submitted(commit, Vec::new(), || self.store.view(true)).map_err(finding)?;
                        // Own systems can see the submission before the store applies it.
                        self.inspect()?;
                    }
                }
                Output::Deliver(delivery) => {
                    self.play(A::peer(delivery), &mut back)?;
                    if self.rehearsed || (self.rehearsing && self.peers.refused.is_some()) {
                        return Ok(false);
                    }
                    self.inspect()?;
                }
                Output::Stop => {
                    self.stopped = true;
                    if let Some(commit) = self.cut_start
                        && let Some(finding) = self.start_finding(commit)
                    {
                        return Err(finding);
                    }
                    if let Some(finding) = self.cut_inspection.take() {
                        return Err(finding);
                    }
                }
            }
        }
        if !back.is_empty() {
            back.append(&mut self.events);
            self.events = back;
        }
        if !self.stopped {
            let previous = self.store.applied();
            let answer = match self.store.tick(false) {
                Ok(Some(number)) => Some(Input::Committed(number)),
                Ok(None) => None,
                Err(number) => Some(Input::Failed(number)),
            };
            if let Some(answer) = answer {
                self.events.push_front(Waiting::Root(answer));
            }
            let inspection = self.inspect();
            if !self.rehearsing && self.store.applied() != previous && self.committed()? {
                return Ok(true);
            }
            inspection?;
            self.poll()?;
            self.inspect()?;
        }
        if self.peers.ready {
            self.cut_start = None;
        }
        A::reclaim(&mut self.domain);
        if !self.rehearsing {
            self.referee.observe(self.clock.now, Observed::Heap { held: self.meter.held(), maximum: self.maximum })?;
        }
        Ok(!(self.stopped || empty && self.events.is_empty() && self.store.idle() && self.due().is_none()))
    }

    fn due(&self) -> Option<A::Event> {
        A::due(&self.domain, &self.config, self.clock)
    }

    fn poll(&mut self) -> Result<(), Violation> {
        self.events
            .extend(self.store.answers().into_iter().map(|event| Waiting::Port(engine::engine::Event::Store(event))));
        let ready = self.peers.ready && !self.rehearsing;
        let mut ports = Vec::new();
        let own = self.systems.poll(&mut self.store, self.clock, ready, &mut ports)?;
        self.events.extend(ports.into_iter().map(Waiting::Port));
        self.events.extend(own.into_iter().map(|event| Waiting::Root(Input::Event(event))));
        if ready {
            let now = skein_lib::Time::from_nanos(self.clock.now);
            for report in self.peers.poll_workers(now) {
                self.worker_report(report)?;
            }
            self.events.extend(
                self.peers
                    .poll_parties(&self.setup.parties, self.store.applied(), now, || self.store.view(true))
                    .into_iter()
                    .map(Waiting::Port),
            );
        }
        Ok(())
    }

    fn play(&mut self, played: Played<A>, back: &mut VecDeque<Waiting<A::Event>>) -> Result<(), Violation> {
        let now = self.clock.now;
        let replies = match played {
            Played::Back(event) => {
                back.push_back(Waiting::Root(Input::Event(event)));
                return Ok(());
            }
            Played::Own(output) => self.systems.deliver(&mut self.store, self.clock, output)?,
            Played::Peer(engine::engine::Peer::Store(store::Out::Switch)) if self.rehearsing => {
                self.rehearsed = true;
                return Ok(());
            }
            Played::Peer(engine::engine::Peer::Store(out)) => {
                self.store.ask(out);
                return Ok(());
            }
            Played::Peer(engine::engine::Peer::Host(channel, out)) => {
                if let Some(reply) = self.peers.host(now, channel, out)? {
                    self.give(reply);
                }
                return Ok(());
            }
            Played::Peer(engine::engine::Peer::Hosting(assemble)) => {
                self.peers.hosting(now, &assemble)?;
                self.systems.hosting(&self.store, self.clock, assemble)?
            }
            Played::Peer(engine::engine::Peer::Party(out)) => {
                self.peers.party(now, out)?;
                return Ok(());
            }
            Played::Peer(engine::engine::Peer::Account(out)) => {
                if let Some(answer) = Peers::account(&out, self.setup.validity) {
                    self.give(answer);
                }
                return Ok(());
            }
            Played::Peer(engine::engine::Peer::Application(out)) => {
                self.peers.application(now, self.store.applied(), &out)?;
                match out {
                    application::Out::Start { phase: None } if self.rehearsing => self.rehearsed = true,
                    application::Out::Start { phase: None } => {
                        let store = self.store.view(true);
                        self.events.extend(
                            self.setup.opening.iter().filter_map(|input| input.input(&store)).map(Waiting::Port),
                        );
                    }
                    _ => {}
                }
                return Ok(());
            }
            Played::Peer(engine::engine::Peer::Resume(resume)) => {
                back.push_back(Waiting::Port(engine::engine::Event::Resume(resume)));
                return Ok(());
            }
            Played::Peer(engine::engine::Peer::Connector(..)) => {
                panic!("{} must return an engine connector release as Played::Back", std::any::type_name::<A>())
            }
        };
        self.events.extend(replies.into_iter().map(|event| Waiting::Root(Input::Event(event))));
        Ok(())
    }

    fn inspect(&mut self) -> Result<(), Violation> {
        if self.rehearsing {
            return Ok(());
        }
        let result = self.inspect_outside();
        if self.cut_start.is_some() && !self.peers.ready {
            if let Err(finding) = result {
                self.cut_inspection.get_or_insert(finding);
            }
            return Ok(());
        }
        if let Some(finding) = self.cut_inspection.take() {
            return Err(finding);
        }
        result
    }

    fn inspect_outside(&mut self) -> Result<(), Violation> {
        let now = self.clock.now;
        if self.store.applied() != self.peers.observer.applied() {
            self.peers.observer.durable(now, &self.store.view(true)).map_err(finding)?;
        }
        let extra = self.systems.observed(&self.store, self.clock, &self.peers)?;
        self.referee.policy.clone_from(&self.peers.observer.referee.policy);
        for observed in self.peers.observer.take().into_iter().chain(extra) {
            self.referee.observe(now, observed)?;
        }
        self.peers.spend(now)?;
        for observed in self.peers.observer.take() {
            self.referee.observe(now, observed)?;
        }
        Ok(())
    }

    fn rehearse_store(&self, commit: u64, kept: Kept<A>) -> Result<(), Violation> {
        let Kept { config, store, clock } = kept;
        let mut peers = Peers::new(self.setup.observer.clone(), &self.setup.workers, &self.setup.parties);
        peers.cold(clock.now, &store.view(true), &self.setup.workers)?;
        let mut systems = A::Systems::new(&config, self.seed);
        systems.cold(&store, clock)?;
        let mut trial = Self::open(ColdSnapshot {
            config,
            store,
            clock,
            systems,
            peers,
            setup: Rc::clone(&self.setup),
            seed: self.seed,
            maximum: self.maximum,
            referee: self.setup.observer.referee.clone(),
            trace: Trace::with_enabled(false),
            iterations: 0,
            crashes: Vec::new(),
        });
        trial.rehearsing = true;
        trial.finished = true;
        StoreChecks::rehearse(|| {
            for _ in 0..self.referee.policy.story_steps {
                if !trial.iterate()? {
                    break;
                }
            }
            if let Some(finding) = trial.start_finding(commit) {
                return Err(finding);
            }
            if trial.rehearsed {
                return Ok(());
            }
            Err(once(format!("store check: commit {commit}: start stalled at {:?}", trial.peers.phase)))
        })
    }

    fn start_finding(&self, commit: u64) -> Option<Violation> {
        let (phase, refusal) = self.peers.refused.as_ref()?;
        Some(once(store_check::finding(commit, &format!("{phase:?}"), &format!("{refusal:?}"))))
    }

    /// Choose which durable commits receive an independent cold store check.
    pub fn store_checks(&mut self, checks: StoreChecks) {
        self.store_checks = checks;
        self.kept = None;
        self.finished = false;
    }

    /// The run's checked count and its selection policy.
    #[must_use]
    pub fn store_check_report(&self) -> String {
        self.store_checks.report()
    }

    /// Rehearse a cold start on an owned durable snapshot, apart from the live run.
    ///
    /// # Errors
    /// Returns the start's refusal or a start stalled before the switch.
    pub fn check_store(&self) -> Result<(), Violation> {
        self.rehearse_store(self.store.applied(), self.keep_store()?)
    }

    fn keep_store(&self) -> Result<Kept<A>, Violation> {
        Ok(Kept {
            config: self.config.clone(),
            clock: self.clock,
            store: self.store.fork().map_err(|why| Violation { promise: crate::referee::Promise::Once, why })?,
        })
    }

    /// Visit durable applications before acknowledgement or polling and report
    /// which were checked by a cold cut. The sweep keeps no separate sample.
    pub fn on_cold_cut(&mut self, visit: impl FnMut(&Self) -> Result<bool, Violation> + 'static) {
        self.kept = None;
        self.cold_cut = Some(Box::new(visit));
    }

    /// Arm one cold restart before its selected durable completion is released.
    pub fn cut(&mut self, cut: Cut) {
        self.cut = cut;
        self.fork_only = None;
        if matches!(cut, Cut::EachCommitFrom(_)) {
            self.kept = None;
        }
    }

    /// Fork only these commits, through the same cold restart as `EachCommitFrom`.
    pub fn fork_cuts(&mut self, commits: &[u64]) {
        self.cut(Cut::EachCommitFrom(1));
        self.fork_only = Some(commits.to_vec());
    }

    /// The selected cut this child took, independent of the story's own restarts.
    #[must_use]
    pub fn forked_at(&self) -> Option<u64> {
        self.forked_at
    }

    /// Current time for independently scripted peer faults.
    #[must_use]
    pub fn clock(&self) -> Clock {
        self.clock
    }

    fn committed(&mut self) -> Result<bool, Violation> {
        let commit = self.store.applied();
        let forked = matches!(self.cut, Cut::EachCommitFrom(first) if commit >= first)
            && self.fork_only.as_ref().is_none_or(|commits| commits.contains(&commit));
        let cold_checked = if let Some(mut visit) = self.cold_cut.take() {
            let checked = visit(self);
            self.cold_cut = Some(visit);
            checked?
        } else {
            false
        };
        if cold_checked {
            self.store_checks.restarted(commit);
        } else if !forked && !self.finished {
            if self.store_checks.due(commit) {
                self.check_store()?;
            } else if self.store_checks.keeps()
                && self.cold_cut.is_none()
                && !matches!(self.cut, Cut::EachCommitFrom(_))
            {
                self.kept = None;
                self.kept = Some(self.keep_store()?);
            }
        }
        let should_cut = match self.cut {
            Cut::None => false,
            Cut::AfterCommit(number) => number == commit,
            Cut::Random { seed } => skein_lib::Rng::new(seed ^ commit).below(4) == 0,
            Cut::EachCommitFrom(first) => commit >= first && self.fork_cut(commit)?,
        };
        if should_cut {
            self.cut = Cut::None;
            self.cut_start = Some(commit);
            self.crash()?;
        }
        Ok(should_cut)
    }

    fn fork_cut(&mut self, commit: u64) -> Result<bool, Violation> {
        if self.fork_only.as_ref().is_some_and(|commits| !commits.contains(&commit)) {
            return Ok(false);
        }
        match skein_fork::split() {
            skein_fork::Split::Child => {
                self.forked.clear();
                self.forked_at = Some(commit);
                self.store_checks(StoreChecks::none("the cut's cold restart checks its commit"));
                Ok(true)
            }
            skein_fork::Split::Parent(skein_fork::Exit::Code(0)) => {
                self.forked.push(commit);
                self.store_checks.fork_restarted(commit);
                Ok(false)
            }
            skein_fork::Split::Parent(exit) => Err(Violation {
                promise: crate::referee::Promise::Lost,
                why: format!("forked cut at commit {commit} failed: {exit:?}"),
            }),
        }
    }

    /// Run until all immediate work settles, within the scenario's finite bound.
    ///
    /// # Errors
    /// Returns a broken promise or a story that exceeded its bound.
    pub fn drain(&mut self) -> Result<Outcome, Violation> {
        self.drain_from(self.iterations)
    }

    /// Continue a captured drain with its original finite iteration allowance.
    ///
    /// # Errors
    /// Returns the same broken promise or exhausted bound as a fresh drain.
    pub fn drain_from(&mut self, started: u64) -> Result<Outcome, Violation> {
        let spent = self.iterations.checked_sub(started).expect("drain starts before its snapshot");
        let remaining = self.referee.policy.story_steps.saturating_sub(spent);
        self.drain_iterations(remaining).map_err(|violation| self.diagnostic(violation))
    }

    /// Attach the seed and enabled full trace only when a check fails.
    #[must_use]
    pub fn diagnostic(&self, mut violation: Violation) -> Violation {
        violation.why = format!("seed {}: {}\n{}", self.seed, violation.why, self.trace.join("\n"));
        violation
    }

    fn drain_iterations(&mut self, remaining: u64) -> Result<Outcome, Violation> {
        for _ in 0..remaining {
            if !self.iterate()? {
                return Ok(self.outcome());
            }
        }
        Err(Violation {
            promise: crate::referee::Promise::Bounded,
            why: "scenario did not settle within its iteration bound".into(),
        })
    }

    /// Rehearse the kept commit and report this run's coverage once.
    ///
    /// # Errors
    /// Returns the kept commit's refusal or stalled start.
    pub fn finish(&mut self) -> Result<(), Violation> {
        if self.finished {
            return Ok(());
        }
        self.finished = true;
        let result = match self.kept.take() {
            Some(kept) => {
                let commit = self.store_checks.end().expect("the policy kept this commit");
                self.rehearse_store(commit, kept)
            }
            None => Ok(()),
        };
        eprintln!("{}", self.store_check_report());
        result.map_err(|violation| self.diagnostic(violation))
    }

    /// Counts from the outside store and loop.
    #[must_use]
    pub fn outcome(&self) -> Outcome {
        Outcome {
            commits: self.store.applied(),
            checked: self.store_checks.checked(),
            iterations: self.iterations,
            stopped: self.stopped,
            crashes: self.crashes.clone(),
            forked: self.forked.clone(),
        }
    }
}

impl<A: Application> Drop for Harness<A> {
    fn drop(&mut self) {
        if !std::thread::panicking()
            && let Err(finding) = self.finish()
        {
            panic!("{finding:?}");
        }
    }
}

/// A durable cut and independent outside observations, never a root or its replies.
pub struct ColdSnapshot<A: Application> {
    config: A::Config,
    setup: Rc<Setup>,
    seed: u64,
    systems: A::Systems,
    peers: Peers,
    store: A::Store,
    referee: Referee,
    trace: Trace,
    maximum: u64,
    clock: Clock,
    iterations: u64,
    crashes: Vec<u64>,
}

impl<A: Application> Harness<A> {
    /// The outside state only. The systems' clone, where supported, must carry
    /// no outstanding reply capabilities.
    pub fn cold_snapshot(&self) -> Result<ColdSnapshot<A>, Violation>
    where
        A::Systems: Clone,
    {
        Ok(ColdSnapshot {
            config: self.config.clone(),
            setup: Rc::clone(&self.setup),
            seed: self.seed,
            systems: self.systems.clone(),
            peers: self.peers.clone(),
            store: self.store.fork().map_err(once)?,
            referee: self.referee.clone(),
            trace: self.trace.clone(),
            maximum: self.maximum,
            clock: self.clock,
            iterations: self.iterations,
            crashes: self.crashes.clone(),
        })
    }

    /// Continue the story from the snapshot's cold store.
    pub fn from_snapshot(mut snapshot: ColdSnapshot<A>) -> Result<Self, Violation> {
        eprintln!("application seed {}", snapshot.seed);
        snapshot.crashes.push(snapshot.store.applied());
        snapshot.referee.observe(snapshot.clock.now, Observed::Restart)?;
        snapshot.peers.cold(snapshot.clock.now, &snapshot.store.view(true), &snapshot.setup.workers)?;
        snapshot.systems.cold(&snapshot.store, snapshot.clock)?;
        let mut world = Self::open(snapshot);
        world.inspect()?;
        Ok(world)
    }
}

fn once(why: String) -> Violation {
    Violation { promise: Promise::Once, why }
}
