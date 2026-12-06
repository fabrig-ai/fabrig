//! The public linked client, native client wire, real core and applied store.
use jig_client::{self as client, contract as c};
use jig_client_protocol_wire as w;
use jig_client_protocol_wire::Record as _;
use jig_core_kit::fixtures;
use jig_core_kit::reads;
use jig_core_kit::world::Setup;
use jig_core_kit::world::World;
use jig_domain_core as core;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use jig_engine_clients_world::fixtures::{self as wire, Peer};
use jig_test_domain as root;
use skein_lib::{List, Queue, Secret, Time, Wall, Writer};

fn encoded(value: &w::StreamEvent) -> Box<[u8]> {
    let mut out = Writer::new(value.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture") as usize);
    value.write(&jig_client_protocol_wire::CEILINGS, &mut out).expect("stream record");
    out.finish()
}

struct Party {
    machine: client::Client,
    peer: Peer,
    bearer: Box<[u8]>,
    sign_in: u64,
    next: u64,
    out: Queue<client::Request>,
}
impl Party {
    fn step(&mut self, event: client::Event) -> Vec<client::Request> {
        self.machine.step(Time::ZERO, Wall::EPOCH, event, &mut self.out);
        self.machine.settle(Time::ZERO, Wall::EPOCH, &mut self.out);
        let mut requests = Vec::new();
        while let Some(request) = self.out.pop() {
            if matches!(request, client::Request::Save { .. } | client::Request::Erase { .. }) {
                self.machine.step(Time::ZERO, Wall::EPOCH, client::Event::Stored, &mut self.out);
                self.machine.settle(Time::ZERO, Wall::EPOCH, &mut self.out);
            } else {
                requests.push(request);
            }
        }
        requests
    }

    fn new(world: &mut World, sign_in: u64, person: u64) -> Self {
        let mut settings = wire::settings();
        let model = jig_test_profile::scripted_model();
        settings.models[0].effort = model.default_effort().map(skein_lib::bytes::copy_of);
        settings.models[0].name = model.name;
        settings.models[0].efforts = model.efforts;
        settings.models[0].window = model.window;
        settings.models[0].output = model.output;
        let mut peer = Peer::started(&settings);
        let printed = peer.printed_link();
        let exchange = peer.post_link(&printed);
        peer.answer_signed_in(sign_in, person);
        peer.answer_kept(sign_in);
        let token = peer.sign_in_answer(exchange).token.expect("credential");
        let mut bearer = Writer::new(61);
        bearer.put(b"Bearer ").expect("prefix");
        skein_lib::base64::encode(skein_lib::base64::Alphabet::Url, token.expose(), &mut bearer).expect("bearer");
        let mut limits = jig_client_kit::test::limits().client;
        limits.domain.owners = &[];
        limits.domain.rows = 32;
        limits.domain.projects = 64;
        limits.domain.text = 4096;
        limits.domain.long_text = 4096;
        limits.domain.turn_text = 4096;
        limits.domain.turn_bytes = 4096;
        limits.domain.document_bytes = 1_048_576;
        let mut party = Self {
            machine: client::Client::new(&limits, person).expect("client bounds"),
            peer,
            bearer: bearer.finish(),
            sign_in,
            next: 1,
            out: Queue::uncapped(),
        };
        party.step(client::Event::Start { kept: List::with_capacity(0) });
        party.step(client::Event::SignIn { with: client::With::Held(Secret::new(token.expose().into())) });
        let hello = w::Hello {
            stream: [7; 16],
            served: jig_client_kit::test::list([w::Served {
                owner: w::Owner::Jig,
                first: jig_client_protocol_wire::VERSION,
                last: jig_client_protocol_wire::VERSION,
            }]),
            heartbeat: skein_lib::Duration::from_secs(5),
        };
        world.sign_in = Some(sign_in);
        reads::ask(world, 90, core::reads::Read::Frame);
        let core::reads::Answer::Document(document) = reads::latest(world) else { panic!("real Me") };
        let core::documents::Document::Frame(frame) = document.as_ref() else { panic!("real frame") };
        let me = jig_protocol_engine_clients::translate::owner::frame(
            frame,
            Wall::from_nanos(86_400_000_000_000),
            &settings.models,
            &w::CEILINGS,
        )
        .expect("Me codec");
        let value = w::DeliveryValue::Me(me);
        let mut bytes =
            Writer::new(value.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture") as usize);
        value.write(&jig_client_protocol_wire::CEILINGS, &mut bytes).expect("Me delivery");
        let document =
            w::Owned { owner: w::Owner::Jig, version: jig_client_protocol_wire::VERSION, record: bytes.finish() };
        let layouts = jig_client_kit::test::list([w::Layout { owner: w::Owner::Jig, layout: w::LAYOUT }]);
        let opened = w::Opened { hello, layouts, me: document };
        party.step(client::Event::Streamed {
            message: client::Streamed::Record(encoded(&w::StreamEvent::Opened(opened))),
        });
        assert_eq!(party.machine.link().party, Some(person));
        party
    }

    fn exchange(&mut self, world: &mut World, requests: Vec<client::Request>) -> Vec<client::Request> {
        let (exchange, message) = requests
            .into_iter()
            .find_map(|request| {
                if let client::Request::Exchange { exchange, message, .. } = request {
                    Some((exchange, message))
                } else {
                    None
                }
            })
            .expect("client exchange");
        let (path, bytes): (&[u8], _) = if let client::Message::Request(bytes) = message {
            (b"/jig/v1/request", bytes)
        } else if let client::Message::Read(bytes) = message {
            (b"/jig/v1/read", bytes)
        } else {
            panic!("request or read")
        };
        let socket = self.peer.post(path, bytes, Some(&self.bearer));
        let event = self.peer.take_party().expect("production wire reaches core");
        if let core::engine::party::In::Act { mut act, carrying: None, models } = event {
            let jig_domain_contract::ops::Actor::Party { reply, sign_in, key } = act.by else { panic!("party actor") };
            let token = reply.into_token();
            act.by = jig_domain_contract::ops::Actor::Party { reply: skein_lib::ReplyTo::new(token), sign_in, key };
            world.send(root::Event::Engine(core::Event::Party(core::engine::party::In::Act {
                act,
                carrying: None,
                models,
            })));
            self.peer.answer_request(
                skein_lib::ReplyTo::new(token),
                world.people_answers.last().expect("durable reply").clone(),
            );
        } else if let core::engine::party::In::Read { reader: core::reads::Reader::Party { reply, sign_in }, read } =
            event
        {
            assert_eq!(sign_in, self.sign_in);
            world.sign_in = Some(sign_in);
            reads::ask(world, 91, read);
            let answer = reads::latest(world).clone();
            self.peer.answer_read(reply, answer);
        } else {
            panic!("one authenticated client act")
        }
        let message =
            self.peer.answered(socket).unwrap_or_else(|| panic!("encoded durable answer for {path:?}")).into();
        self.step(client::Event::Reply { exchange, message })
    }

    fn ask(&mut self, world: &mut World, ask: c::Ask) -> c::Answer {
        let key = client::Key { asker: client::Asker::JIG, number: self.next };
        self.next += 1;
        let requests = self.step(client::Event::Send { key, name: None, request: client::Ask::Jig(Box::new(ask)) });
        self.exchange(world, requests).into_iter().find_map(|request| {
            if let client::Request::Told { told: client::Told::Answered { outcome: client::Outcome::Answered(client::Answered::Jig(answer)), .. } } = request { Some(answer) } else { None }
        }).expect("decoded final answer")
    }

    fn timeline(&mut self, world: &mut World, task: u64) -> c::TimelinePage {
        let requests = self.step(client::Event::Read {
            handle: client::Handle { asker: client::Asker::JIG, number: 12 },
            read: client::Readable::Jig(c::Read::Timeline { task, after: None }),
        });
        self.exchange(world, requests)
            .into_iter()
            .find_map(|request| {
                if let client::Request::Told {
                    told:
                        client::Told::Page {
                            page: client::Readout::Jig(c::ReadResult::Value(c::ReadValue::Timeline(page))),
                            ..
                        },
                } = request
                {
                    Some(*page)
                } else {
                    None
                }
            })
            .expect("decoded timeline page")
    }

    fn task(&mut self, world: &mut World, task: u64) -> Box<c::Task> {
        let requests = self.step(client::Event::Read {
            handle: client::Handle { asker: client::Asker::JIG, number: 9 },
            read: client::Readable::Jig(c::Read::Task { task }),
        });
        self.exchange(world, requests)
            .into_iter()
            .find_map(|request| {
                if let client::Request::Told {
                    told:
                        client::Told::Page {
                            page: client::Readout::Jig(c::ReadResult::Value(c::ReadValue::Task(task))),
                            ..
                        },
                } = request
                {
                    Some(task)
                } else {
                    None
                }
            })
            .expect("decoded task document")
    }
}

#[test]
fn a_client_reads_a_stopped_goals_hold_and_only_its_owner_lifts_it() {
    let (mut config, mut limits) = jig_core_kit::peers::fixture(960, 0);
    config.core.seed_projects[0].policy.policy.roles[0].authority.budget.spend = 100;
    limits.engine.fleet.slots = 3;
    limits.engine.tasks.inbox_messages = 8;
    limits.engine.tasks.inbox_bytes = 512;
    limits.engine.people.inbox_recipients = 24;
    jig_core_kit::peers::journal(&mut limits);
    let mut world = World::new(Setup { seed: 960, configuration: Some(config), limits, ..Setup::default() });
    world.reads = Some(reads::Parties::new(world.store.applied));
    let owner_sign_in = world.sign_in.expect("owner");
    let coordinator = world.assignments[0];
    let tasks::Party::Person(owner) = fixtures::live_row(&world, coordinator.0).requester else { panic!("owner") };
    let maintainer_sign_in = fixtures::second_party(&mut world, b"maintainer", people::Role::Maintainer);
    let Some(people::Reply::SignedIn { person: maintainer, .. }) = world.people_answers.last() else {
        panic!("maintainer")
    };
    let maintainer = *maintainer;
    let mut goal = fixtures::member(&world, tasks::Executor::Agent { charter: 1 }, b"goal");
    goal.tracked = Some(1);
    goal.authority.budget.spend = 40;
    goal.authority.delegation.tasks = 2;
    let goal = fixtures::delegate(&mut world, coordinator, 1, goal);
    world.turn(1, 0, None, b"goal turn");
    let run = (goal, fixtures::live_row(&world, goal).attempt);
    let mut child = fixtures::member(&world, tasks::Executor::Agent { charter: 1 }, b"delegate");
    child.authority.delegation = tasks::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 };
    let child = fixtures::delegate(&mut world, run, 1, child);
    world.turn(1, 0, None, b"delegate turn");
    let mut owner_client = Party::new(&mut world, owner_sign_in, owner);
    let mut maintainer_client = Party::new(&mut world, maintainer_sign_in, maintainer);
    let stop =
        |reason: &[u8]| c::Ask::Stop { project: 1, task: goal, reason: c::Text::new(reason.into(), u32::MAX).unwrap() };
    let before = owner_client.task(&mut world, goal).hold;
    assert_eq!(
        owner_client.ask(&mut world, stop(b"")),
        c::Answer::Refused {
            refusal: c::Refusal::Limit { which: c::Limit::Admission { which: c::AdmissionLimit::Empty } },
            at: None
        },
    );
    assert_eq!(owner_client.task(&mut world, goal).hold, before);
    assert!(matches!(owner_client.ask(&mut world, stop(b"Parking the task")), c::Answer::Done(_)));
    let document = owner_client.task(&mut world, goal);
    let hold = document.hold.as_ref().expect("held");
    let placed = hold.placed().expect("placed hold details");
    let number = placed.number;
    assert_eq!(placed.owner, c::HoldOwner::Party { person: owner });
    assert_eq!(placed.mode, c::HoldMode::Stop);
    assert_eq!(placed.scope, c::HoldScope::Subtree { task: goal });
    assert_eq!(placed.revision, c::Revision { value: 1 });
    assert!(placed.may_lift);
    assert!(!placed.lifted);
    assert_eq!(placed.reason.as_ref(), b"Parking the task");
    assert!(placed.placed_at > Wall::EPOCH);
    assert_eq!(hold.reason, c::HoldCategory::Placed { hold: number });
    assert!(
        document.acts.iter().any(|offer| offer.act == c::ActKind::Release && offer.admission == c::Admission::Allowed)
    );
    let document = maintainer_client.task(&mut world, goal);
    let hold = document.hold.as_ref().expect("held");
    assert!(!hold.placed().expect("same placed hold").may_lift);
    let why = c::Refusal::Authority {
        lacking: c::Lacking::HoldOwner { hold: number, owner: c::HoldOwner::Party { person: owner } },
        proposable: None,
    };
    assert!(
        document
            .acts
            .iter()
            .any(|offer| offer.act == c::ActKind::Release && offer.admission == c::Admission::Refused(why.clone()))
    );
    assert_eq!(
        maintainer_client
            .ask(&mut world, c::Ask::Release { project: 1, task: goal, revision: hold.revision(), again: None }),
        c::Answer::Refused { refusal: why, at: None }
    );
    assert_eq!(
        owner_client
            .ask(&mut world, c::Ask::Lift { hold: number, revision: c::Revision { value: 1 }, with_tasks: true }),
        c::Answer::Done(c::Outcome::Document(c::DocumentOutcome::Lifted { hold: number, released: 2 }))
    );
    assert!(owner_client.task(&mut world, goal).hold.is_none());
    assert!(owner_client.task(&mut world, child).hold.is_none());

    let page = owner_client.timeline(&mut world, goal);
    assert!(page.next.is_none());
    assert!(page.events.iter().any(|e| e.task.task == goal
        && e.kind
            == c::TimelineKind::Held {
                actor: Some(c::Actor::Party(owner)),
                why: c::HoldCategory::Placed { hold: number },
            }));
    assert!(
        page.events
            .iter()
            .any(|e| e.task.task == goal && e.kind == c::TimelineKind::Released { actor: c::Actor::Party(owner) })
    );
    assert!(page.events.iter().any(|e| e.task.task == child && e.kind == c::TimelineKind::FirstStart));
    assert!(page.events.iter().all(|e| e.task.task != child || e.kind == c::TimelineKind::FirstStart));
}
