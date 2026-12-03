use super::task_list;
use jig_client::{Answered, Ask, Asker, Down, Key, Link, UnlinkedRequest, Up, contract as c};
use jig_client_kit::harness::{ClientId, Front, FrontFault, Observed, Settings, Until, World};
use jig_domain_contract::{
    ops::{Act, Actor, Batch, Op},
    requests::ApplicationScope,
};
use jig_domain_core::settings as s;
use jig_domain_people as people;
use skein_lib::{ReplyTo, RequestEnvelope, RequestKey, Time, Token, Wall};
use skein_world::domain::Verdict;
use temper_client_domain::{Limits, Request};
use temper_client_world::{
    app::{Event, Root, Temper, View},
    fixtures,
    front::{self, Joint},
};
use temper_engine_domain as engine;
use temper_engine_domain_world::{budget, direct::Driver, store::Store, walking};

const PROJECT: u32 = 1;
const CHAIN: u8 = 17;
const FIRST_CREATION_KEY: u8 = 40; // Keep fixture reply tokens away from the component's initial exchanges.
const NAME: RequestKey = [90; 16];
const KEY: Key = Key { asker: Asker::JIG, number: 1 };
const SPEC: &[u8] = b"Check the dependency chain";
const GOAL_LABEL: u32 = 2;

#[test]
fn a_wide_circle_refuses_the_amendment_once_at_terminal_limits() {
    let mut front = signed_engine(&fixtures::terminal::limits(), &live_room(CHAIN, 1));
    let names = create_chain(&mut front.engine, CHAIN);
    // Each new task waits on its predecessor. The oldest has no dependency, and
    // adding one on the newest closes the circle in this order.
    let newest = *names.last().expect("newest task");
    let oldest = names[0];
    let expected: Vec<_> = std::iter::once(oldest).chain(names[1..].iter().rev().copied()).collect();
    let (mut world, person) = joined(front, fixtures::task_page(oldest));
    world.person(
        person,
        vec![skein_fake_person::Step::See {
            find: skein_fake_person::Find::exactly_named(skein_ui::Role::Button, b"Amend"),
            within: fixtures::WITHIN,
        }],
    );
    let opened = world.run(Until::Done);
    assert_eq!(opened.verdict, Verdict::Passed, "{opened:?}");
    // Open the editor for the task's delivered revision. Dependency changes
    // enter as a typed ask, since the page editor only edits words and priority.
    world.event(
        person,
        temper_client_domain::Event::Act {
            action: temper_client_domain::Action::Pages(temper_client_domain::pages::Act::Amend),
        }
        .into(),
    );
    let root = world.root(person).person();
    let document = root.pages().task().expect("task page").document(root.client()).expect("task document");
    let revision = document.spec_revision;
    refused_once(
        &mut world,
        person,
        amend(oldest, revision, newest),
        c::Refusal::Circle { tasks: task_list(&expected), cut: false },
    );
    let task = world.front().joint.engine.task(oldest).expect("the refused amendment leaves the task live");
    assert!(task.dependencies.is_empty());
    assert_eq!(task.revisions.spec, revision.value);
}

#[test]
fn a_wide_full_refusal_names_the_oldest_revisions_holders_at_terminal_limits() {
    const HOLDERS: u8 = CHAIN + 1;
    const REVISION_ONE: u32 = 1;
    const REVISION_TWO: u32 = 2;
    const SETUP_CHANGE: u8 = 80;
    // Besides the creations: the setup change, Home's Seen, and the refused change.
    let mut bounds = live_room(HOLDERS + 1, 3);
    bounds.settings.revisions = 1;
    let mut front = signed_engine(&fixtures::terminal::limits(), &bounds);
    let driver = &mut front.engine;
    assert_eq!(driver.root.settings_revision(), REVISION_ONE);
    let names = create_chain(driver, HOLDERS);
    change_settings(driver, SETUP_CHANGE, REVISION_ONE, charter_edit(b"Instructions for revision two"));
    assert_eq!(driver.root.settings_revision(), REVISION_TWO);
    let newest_holder = create(driver, FIRST_CREATION_KEY + HOLDERS, names.last().copied());
    assert_eq!(driver.task(newest_holder).expect("newest holder").settings.task, REVISION_TWO);
    for &task in &names {
        assert_eq!(driver.task(task).expect("oldest holder").settings.task, REVISION_ONE);
    }

    let (mut world, person) = joined(front, temper_client_domain::Address::Home { project: PROJECT });
    let opened = world.run(Until::Time(world.now().saturating_add(fixtures::WITHIN)));
    assert_eq!(opened.verdict, Verdict::Passed, "{opened:?}");
    let replacement = charter_edit(b"Instructions for a third revision");
    let decoded = client_setting(&replacement);
    let mut items = skein_lib::List::with_capacity(1);
    items.push(decoded).expect("one charter edit");
    refused_once(
        &mut world,
        person,
        c::Ask::ChangeSettings(c::ChangeSettings { against: REVISION_TWO, running: c::Running::Stays, items }),
        c::Refusal::Full(c::RefusalFull {
            revision: REVISION_ONE,
            tasks: task_list(&names[..usize::from(CHAIN)]),
            more: 1,
        }),
    );
    assert_eq!(world.front().joint.engine.root.settings_revision(), REVISION_TWO);
}

fn charter_edit(instructions: &[u8]) -> s::Value {
    let mut charter = walking::charter();
    charter.policy.instructions = instructions.into();
    s::Value::Charter(Box::new(charter))
}

fn change_settings(driver: &mut Driver, key: u8, against: u32, value: s::Value) {
    let change = s::Change {
        against,
        running: s::Running::Stays,
        items: Box::new([s::Item { setting: s::Setting::Charter(1), edit: s::Edit::Set(value) }]),
    };
    driver.send(engine::Event::Party(engine::PartyInput::Act {
        act: Box::new(Act::one(
            Actor::Party { reply: ReplyTo::new(Token::new(u64::from(key))), sign_in: driver.session(), key: [key; 16] },
            ApplicationScope::Deployment,
            Op::ChangeSettings { against, digest: [key; 32], projects: s::application::projects(&change.items) },
        )),
        carrying: Some(jig_domain_core::Carrying::Settings(Box::new(change))),
        models: Box::new([]),
        kinds: Box::new([]),
    }));
    driver.settle();
    let answer = party_reply(driver, key);
    assert_eq!(answer, Some(&people::Reply::Outcome(people::Outcome::SettingsChanged { revision: against + 1 })));
}

fn client_setting(value: &s::Value) -> c::SettingItem {
    let limits = fixtures::terminal::limits().client;
    let link = jig_client_protocol_link::Limits::new(limits.domain, limits.exchanges).expect("terminal link limits");
    let wire = jig_protocol_engine_clients::translate::settings::value(value, &[], &jig_client_protocol_wire::CEILINGS)
        .expect("engine's wire charter");
    let value =
        jig_client_protocol_link::translate::settings::restore_setting_value(&wire, &link).expect("client's charter");
    c::SettingItem {
        setting: c::Setting::Charter(c::SettingNumber { number: 1 }),
        edit: c::SettingEdit::Set(c::SettingSet { value }),
    }
}

type ClientWorld = World<Temper, RecordingJoint>;

fn joined(front: Joint, address: temper_client_domain::Address) -> (ClientWorld, ClientId) {
    let mut world = World::new(
        Settings { seed: fixtures::SEED, words: fixtures::decision_words(), ..Settings::default() },
        RecordingJoint { joint: front, attempts: Vec::new(), answers: Vec::new() },
    );
    let limits = fixtures::terminal::limits();
    world.front().joint.next_client_limits(limits);
    let person = world.client_with(fixtures::PARTY, address, limits, terminal_person);
    (world, person)
}

fn refused_once(world: &mut ClientWorld, person: ClientId, ask: c::Ask, refusal: c::Refusal) {
    assert_eq!(world.root(person).person().client().link().state, Link::Live);
    // The ask goes through the normal durable client request table.
    world.event(
        person,
        temper_client_domain::Event::Client {
            event: jig_client::Event::Send { key: KEY, name: Some(NAME), request: Ask::Jig(Box::new(ask)) },
        }
        .into(),
    );
    let retry = fixtures::terminal::limits().client.domain.requests.first;
    let after_retry = world.now().saturating_add(retry).saturating_add(fixtures::WITHIN);
    let outcome = world.try_run(Until::Time(after_retry));
    let front = world.front();
    assert_eq!(
        front.answers,
        [(RequestEnvelope::Final, Some(Answered::Jig(c::Answer::Refused { at: None, refusal })), None)],
        "the first exchange must deliver the whole refusal, not lose it and retry (attempts: {:?})",
        front.attempts
    );
    assert_eq!(front.attempts.len(), 1, "no second send under the request's key");
    let outcome = outcome.expect("the joint referee stays satisfied");
    assert_eq!(outcome.verdict, Verdict::Passed, "{outcome:?}");
    assert!(outcome.now >= after_retry, "the client ran beyond its retry span");
    let client = world.root(person).person().client();
    assert!(client.pending(KEY).is_none());
    let link = client.link();
    assert_eq!(link.state, Link::Live, "{link:?}");
    assert!(!link.unreadable, "{link:?}");
}

fn live_room(tasks: u8, additional_requests: u32) -> engine::Limits {
    let count = u32::from(tasks);
    let mut bounds = front::engine_limits();
    bounds.tasks.tasks = count;
    bounds.tasks.project_tasks = count;
    bounds.tasks.funders = count;
    bounds.tasks.circle = u32::from(CHAIN);
    bounds.people.inbox_tasks = count * 2; // The core requires two inbox places per live task.
    bounds.people.requests = count + additional_requests;
    bounds
}

fn signed_engine(limits: &Limits, bounds: &engine::Limits) -> Joint {
    let config = std::array::from_fn(|_| walking::config(fixtures::SEED));
    let mut front = Joint::with_engine(fixtures::SEED, limits, Store::with_limits(bounds), config, bounds, 1);
    front.engine.sign_in();
    front.engine.settle();
    front
}

fn create_chain(driver: &mut Driver, count: u8) -> Vec<u64> {
    let mut names = Vec::new();
    for key in FIRST_CREATION_KEY..FIRST_CREATION_KEY + count {
        names.push(create(driver, key, names.last().copied()));
    }
    names
}

fn create(driver: &mut Driver, key: u8, dependency: Option<u64>) -> u64 {
    let mut ask = walking::as_report(driver.chat_ask(PROJECT, SPEC));
    let Some(Op::Create { batch: Batch::People(batch) }) = ask.ops.get_mut(0) else { panic!("a task creation") };
    let member = &mut batch[0];
    // Give these reports the goal label, not the chat label that redirects the task page.
    member.label = GOAL_LABEL;
    member.budget = people::Budget::Named;
    if let Some(dependency) = dependency {
        member.dependencies = Box::new([people::Dependency::Existing(dependency)]);
        member.authority.spend = 1;
    } else {
        member.authority.spend = walking::charter().spend; // Only the first task needs enough room to run.
    }
    budget::ask_person(driver, key, ask);
    let reply = party_reply(driver, key);
    let Some(people::Reply::Outcome(people::Outcome::Created { first, .. })) = reply else {
        panic!("chain task {key} not created: {reply:?}");
    };
    let task = driver.task(*first).expect("created task stays live");
    assert_eq!(task.waiting_on.as_ref(), dependency.as_slice(), "chain task {key} must wait on its predecessor");
    assert!(
        matches!(task.phase, jig_domain_tasks::Phase::Waiting | jig_domain_tasks::Phase::Active(_)),
        "chain task {key} must be able to wait, phase {:?}",
        task.phase
    );
    *first
}

fn party_reply(driver: &Driver, key: u8) -> Option<&people::Reply> {
    driver.delivered.iter().find_map(|delivery| match delivery {
        engine::Delivery::WebReply { to, reply } if *to == ReplyTo::new(Token::new(u64::from(key))) => Some(reply),
        _ => None,
    })
}

fn amend(task: u64, revision: c::Revision, dependency: u64) -> c::Ask {
    c::Ask::Amend {
        project: PROJECT,
        task,
        revision: Some(revision),
        change: Box::new(c::Amendment {
            name: None,
            addressed: None,
            spec: None,
            wake: None,
            dependencies: Some(task_list(&[dependency])),
            authority: None,
            instructions: None,
            tracked: None,
            llm: None,
        }),
        reason: c::Text::new(
            b"Wait for the other end of the chain".as_slice().into(),
            fixtures::terminal::limits().client.domain.text,
        )
        .expect("bounded reason"),
    }
}

fn terminal_person(seed: u64) -> (Root, View) {
    let limits = fixtures::terminal::limits();
    let words = fixtures::phrasebooks(&limits);
    let bounds = fixtures::view_bounds(&limits, &words);
    (
        Root::Person(Box::new(temper_client_domain::unlinked(&limits, seed))),
        View::Person(Box::new(temper_client_view::View::new(&bounds, &limits, words, fixtures::FORGE))),
    )
}

// Record the tested request's wire attempts and the typed answers that reach the client.
struct RecordingJoint {
    joint: Joint,
    attempts: Vec<Token>,
    answers: Vec<(RequestEnvelope, Option<Answered>, Option<jig_client::Retry>)>,
}
impl Front<Temper> for RecordingJoint {
    fn wire(&mut self, client: ClientId, now: Time, wall: Wall, request: Request) {
        if let Request::Unlinked { request: UnlinkedRequest::Down { down: Down::Send { attempt, key, .. } } } = &request
            && *key == NAME
        {
            self.attempts.push(*attempt);
        }
        self.joint.wire(client, now, wall, request);
    }
    fn received(&mut self, client: ClientId, event: &Event) {
        if let Some(temper_client_domain::Event::Client {
            event: jig_client::Event::Up { up: Up::Answer { attempt, envelope, answer, why } },
        }) = event.root()
            && self.attempts.contains(attempt)
        {
            self.answers.push((*envelope, answer.clone(), *why));
        }
        self.joint.received(client, event);
    }
    fn bind(&mut self, client: ClientId, party: u64) {
        self.joint.bind(client, party);
    }
    fn poll(&mut self, now: Time, wall: Wall) -> Vec<(ClientId, Event)> {
        self.joint.poll(now, wall)
    }
    fn next_due(&self) -> Option<Time> {
        self.joint.next_due()
    }
    fn observed(&mut self) -> Vec<Observed> {
        self.joint.observed()
    }
    fn delivers(&mut self, client: ClientId, event: &Event) -> bool {
        self.joint.delivers(client, event)
    }
    fn fault(&mut self, now: Time, fault: FrontFault) {
        self.joint.fault(now, fault);
    }
    fn reload(&mut self, client: ClientId, now: Time) {
        self.joint.reload(client, now);
    }
    fn sign_in(&mut self, client: ClientId, now: Time, wall: Wall) {
        self.joint.sign_in(client, now, wall);
    }
    fn sign_out(&mut self, client: ClientId, now: Time, wall: Wall) {
        self.joint.sign_out(client, now, wall);
    }
}
