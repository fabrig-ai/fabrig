//! Smith host records through both worker link codecs to the run's view and activity.
use super::{CONNECTION, Channel, engine, fixtures, hub, root, worker};
use jig_domain_core::{documents, reads};
use jig_domain_tasks::{CutDescriptions, EndKind, Line, RunBound};
use skein_lib::{Env, Queue, ReplyTo, Time, Token, Wall};
use temper_worker_domain::{self as domain, Event, Request, agent};
use temper_worker_service::{settings, worker_route, worker_settings};

const COMMAND: u32 = 19;
const EXIT_TESTS: &[u8] = b"Run the brief's exit tests";
const TURN_LIMIT: u32 = 64;
const SPEND_LIMIT: u64 = 79;
const PROCESS: Token = Token::new(77);
const WATCH: Token = Token::new(78);
const READER: ReplyTo = ReplyTo::new(Token::new(79));
const SIGN_IN: u64 = 1; // The owner from claimed_chat_on.

struct Stand {
    service: crate::Service,
    channel: Channel,
    domain: domain::Domain,
    env: Env<domain::Limits>,
    settings: settings::Agent,
    worker_out: Queue<Request>,
    party_out: Queue<root::Delivery>,
    agent: Option<Token>,
    task: u64,
    attempt: u64,
}

impl Stand {
    fn live() -> Self {
        let (service, assignment) = fixtures::fitted_chat_on(CONNECTION);
        let (task, attempt) = (assignment.0.task, assignment.0.attempt);
        let engine = service.engine.as_ref().unwrap();
        let assign = engine
            .workers
            .encoded_assignment(Time::ZERO, CONNECTION, assignment, engine.env.limits.assignment, &engine.values)
            .unwrap();
        let mut channel = Channel::new();
        channel.engine.down(Time::ZERO, assign, &mut channel.engine_out);
        channel.settle();
        let settings = fixtures::worker_agent();
        let limits = worker_settings::root_limits(
            &temper_worker_service_fixtures::worker_settings(),
            &settings,
            &temper_worker_service_fixtures::worker_limits(),
        );
        let assign = channel.down.pop().expect("the assignment crossed");
        let mut stand = Self {
            service,
            channel,
            domain: domain::Domain::new(&limits, Box::new([])),
            env: Env { now: Time::ZERO, wall: Wall::EPOCH, limits },
            settings,
            worker_out: Queue::uncapped(),
            party_out: Queue::uncapped(),
            agent: None,
            task,
            attempt,
        };
        stand.step(Event::Ready);
        stand.step(Event::Link(assign));
        stand.say(agent::Up::Admitted);
        stand
    }

    fn step(&mut self, event: Event) {
        domain::step(&mut self.domain, &self.env, event, &mut self.worker_out);
        while let Some(request) = self.worker_out.pop() {
            self.request(request);
        }
        self.channel.settle();
        let root = self.service.engine.as_mut().unwrap();
        while let Some(reply) = self.channel.up.pop() {
            let engine::Request::Up { channel, up, parts } = reply else { panic!("a run record: {reply:?}") };
            root.workers.route(engine::host::Output::Up { channel, up, parts }, &mut root.worker_inputs);
        }
        root.receive_workers();
        self.settle_engine();
    }

    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "the fixture scripts only a repository-free agent's notices and answer"
    )]
    fn request(&mut self, request: Request) {
        let reply = match request {
            Request::Decode { agent, run, start } => worker_route::decoded(agent, run, *start, &self.settings),
            Request::Process(process) => {
                let event = match *process {
                    agent::process::Request::Spawn { owner, .. } => {
                        self.agent = Some(owner);
                        agent::process::Event::Spawned { owner, process: PROCESS }
                    }
                    agent::process::Request::Send { owner, .. } => agent::process::Event::Sent { owner },
                    agent::process::Request::Reap { .. }
                    | agent::process::Request::Read { .. }
                    | agent::process::Request::Wait { .. }
                    | agent::process::Request::CloseChannel { .. } => return,
                    other @ agent::process::Request::Signal { .. } => panic!("unexpected process signal: {other:?}"),
                };
                Event::Process(Box::new(event))
            }
            Request::Fact { owner, fact } => worker_route::fact(owner, fact, &self.settings.limits),
            Request::Encode { owner, value } => {
                Event::Encoded { owner, encoded: worker_route::encode(value, &self.settings) }
            }
            Request::Hello { .. } => return, // Channel opened for this worker before its assignment.
            Request::Link(up @ (hub::LinkUp::Activity { .. } | hub::LinkUp::Background { .. })) => return self.up(up),
            Request::Answer { run, attempt, answer, .. } => {
                return self.up(hub::LinkUp::Answer { run, attempt, answer });
            }
            other => panic!("unexpected worker request: {other:?}"),
        };
        domain::step(&mut self.domain, &self.env, reply, &mut self.worker_out);
    }

    fn up(&mut self, up: hub::LinkUp) {
        self.channel.worker.down(
            Time::ZERO,
            worker::Event::Up { up, parts: Box::new([]) },
            &mut self.channel.worker_out,
        );
        self.channel.settle();
    }

    fn say(&mut self, message: agent::Up) {
        let owner = self.agent.expect("the worker has a spawned agent");
        self.step(Event::Process(Box::new(agent::process::Event::Received { owner, message })));
    }

    fn finish(
        &mut self,
        result: agent::RunResult,
        parked_budget: Option<smith_domain_run::ParkedBudget>,
        cut: Box<[Box<[u8]>]>,
    ) {
        self.say(agent::Up::Answer {
            answer: agent::Answer { read: None, turns: 0, spent: 0, result, cut_short: cut, parked_budget },
        });
        let owner = self.agent.expect("the answering agent");
        self.step(Event::Process(Box::new(agent::process::Event::Hangup { owner })));
        self.step(Event::Process(Box::new(agent::process::Event::Exited { owner, exit: Some(agent::Exit::Code(0)) })));
        self.step(Event::Process(Box::new(agent::process::Event::Reaped { owner, detail: Box::new([]) })));
    }

    fn settle_engine(&mut self) {
        fixtures::settle_root_with_party(&mut self.service, &mut Queue::uncapped(), &mut self.party_out);
    }

    fn party(&mut self, input: root::PartyInput) {
        self.service.engine.as_mut().unwrap().step(root::Event::Party(input));
        self.settle_engine();
    }

    fn watch(&mut self) {
        self.party(root::PartyInput::Watch {
            watcher: WATCH,
            sign_in: SIGN_IN,
            subject: documents::Watched::Run { task: self.task },
            window: documents::Window { rows: 1, after: None },
        });
        self.run_state();
    }

    fn run_state(&mut self) -> documents::Run {
        while let Some(delivery) = self.party_out.pop() {
            if let root::Delivery::Document { watcher: WATCH, document } = delivery {
                let documents::Document::Run(state) = *document else { panic!("run state") };
                self.party(root::PartyInput::Delivered { watcher: WATCH });
                return state;
            }
        }
        panic!("run changed without delivering its state")
    }

    fn run_ended(&mut self) -> (EndKind, Option<RunBound>, CutDescriptions) {
        self.party(root::PartyInput::Read {
            reply_to: READER,
            sign_in: SIGN_IN,
            read: Box::new(reads::Read::Activity { task: self.task, before: None }),
        });
        while let Some(delivery) = self.party_out.pop() {
            if let root::Delivery::Read { reply: READER, answer } = delivery {
                let reads::Answer::Page(page) = answer else { panic!("activity page") };
                for row in page.rows.into_boxed() {
                    if let reads::PageRow::Activity { line, .. } = row
                        && let Line::RunEnded { attempt, end, bound, cut, .. } = line.line
                        && attempt == self.attempt
                    {
                        return (end, bound, cut);
                    }
                }
            }
        }
        panic!("no RunEnded line for the attempt")
    }
}

#[test]
fn smith_background_records_update_the_watched_run_state() {
    let mut stand = Stand::live();
    stand.watch();
    let wall = stand.service.engine.as_ref().unwrap().env.wall;
    stand.say(agent::Up::Background { number: COMMAND, description: Some(EXIT_TESTS.into()) });
    let background = stand.run_state().background;
    assert_eq!(
        background.as_slice(),
        &[jig_domain_views::Background { description: Some(EXIT_TESTS.into()), began: wall }]
    );
    stand.say(agent::Up::BackgroundEnded { number: COMMAND });
    assert!(stand.run_state().background.is_empty());
}

#[test]
fn smith_parked_answer_keeps_the_turn_limit_and_cut_command() {
    let mut stand = Stand::live();
    let budget = smith_domain_run::ParkedBudget {
        exhausted: agent::Exhausted::Turns,
        used: Some(u64::from(TURN_LIMIT) + 1),
        bound: Some(u64::from(TURN_LIMIT)),
    };
    stand.finish(agent::RunResult::Parked, Some(budget), Box::new([EXIT_TESTS.into()]));
    let (end, bound, cut) = stand.run_ended();
    assert_eq!(end, EndKind::Parked);
    assert_eq!(bound, Some(RunBound::Turns(TURN_LIMIT)));
    assert_eq!(&*cut, &[Box::from(EXIT_TESTS)]);
}

#[test]
fn smith_failed_answer_keeps_the_spend_limit_without_commands() {
    let mut stand = Stand::live();
    let failure = agent::RunFailure::Budget {
        exhausted: agent::Exhausted::Spend,
        used: Some(SPEND_LIMIT + 1),
        bound: Some(SPEND_LIMIT),
    };
    stand.finish(agent::RunResult::Failed { failure }, None, Box::new([]));
    let (end, bound, cut) = stand.run_ended();
    let EndKind::Failed { .. } = end else { panic!("a failed run: {end:?}") };
    assert_eq!(bound, Some(RunBound::Spend(SPEND_LIMIT)));
    assert!(cut.is_empty());
}
