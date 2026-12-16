//! A chat from first words through its change landing and closure (client/pages/README.md and client/view.md, 5).
use jig_client_kit::harness::Until;
use skein_fake_person::{Find, Step};
use skein_ui::Role;
use skein_world::domain::Verdict;
use temper_client_world::fixtures;
#[test]
fn a_message_in_a_chat_is_answered_in_its_conversation() {
    let mut world = fixtures::world(fixtures::SEED);
    // Hold the reply's suffix and commit until the person sends the message.
    world.front().reply_in_pieces(&[b"Working", b"\nAnswered by the run"]);
    let task = fixtures::chat(world.front(), b"Hello");
    let person = world.client(fixtures::PARTY, fixtures::chat_page(task));
    world.person(
        person,
        vec![
            Step::See { find: Find::named(Role::TextArea, b"Message"), within: fixtures::WITHIN },
            Step::Type { find: Find::named(Role::TextArea, b"Message"), words: Box::from(*b"And then?") },
            Step::Press { find: Find::named(Role::Button, b"Send") },
            Step::See { find: Find::text(b"And then?"), within: fixtures::WITHIN },
        ],
    );
    assert_eq!(world.run(Until::Done).verdict, Verdict::Passed);
    assert!(world.front().release_reply(), "release the suffix after the person's message");
    assert!(world.front().release_reply(), "finish the held run after the person's message");
    world.person(person, vec![Step::See { find: Find::text(b"Answered by the run"), within: fixtures::WITHIN }]);
    assert_eq!(world.run(Until::Done).verdict, Verdict::Passed);
}
#[test]
fn a_task_with_the_chat_label_opens_as_a_chat() {
    let mut world = fixtures::world(fixtures::SEED);
    let task = fixtures::chat(world.front(), b"Hello");
    let person = world.client(fixtures::PARTY, temper_client_domain::Address::Task { task });
    world.person(person, vec![Step::See { find: Find::named(Role::TextArea, b"Message"), within: fixtures::WITHIN }]);
    assert_eq!(world.run(Until::Done).verdict, Verdict::Passed);
}

const DIAGNOSTIC_NOW: skein_lib::Time = skein_lib::Time::ZERO;
const DIAGNOSTIC_WALL: skein_lib::Wall = skein_lib::Wall::EPOCH;
const POLL_ROUNDS: usize = 12;
const START_OFFSET: i32 = 0;
const DIAGNOSTIC_CLIENT: jig_client_kit::harness::ClientId = jig_client_kit::harness::ClientId(0);
#[test]
fn prepared_chat_answer_reaches_the_pages_task_watch() {
    use jig_client_kit::harness::{App, Duty, Front};
    use temper_client_world::{app::Temper, front::Joint};
    let limits = fixtures::domain_limits();
    let mut front = Joint::new(fixtures::SEED, limits);
    front.answer_runs = true;
    let task = fixtures::chat(&mut front, b"Hello");
    front.bind(DIAGNOSTIC_CLIENT, fixtures::PARTY);
    let mut root =
        temper_client_world::app::Root::Person(Box::new(temper_client_domain::unlinked(&limits, fixtures::SEED)));
    let env = skein_lib::Env { now: DIAGNOSTIC_NOW, wall: DIAGNOSTIC_WALL, limits };
    let mut out = skein_lib::Queue::uncapped();
    Temper::step(&mut root, &env, Temper::start(fixtures::chat_page(task), Vec::new(), START_OFFSET), &mut out);
    for _ in 0..POLL_ROUNDS {
        Temper::take(&mut root, &env, &mut out);
        while let Some(request) = out.pop() {
            if let Duty::Wire(request) = Temper::duty(request) {
                front.wire(DIAGNOSTIC_CLIENT, env.now, env.wall, request);
            }
        }
        for (_, event) in front.poll(env.now, env.wall) {
            front.received(DIAGNOSTIC_CLIENT, &event);
            Temper::step(&mut root, &env, event, &mut out);
        }
    }
    let chat = root.person().pages().chat().expect("chat page");
    let row = front.engine.task(task).expect("finishing the run leaves the chat live");
    assert!(
        row.phase == jig_domain_tasks::Phase::Active(jig_domain_tasks::Active::Idle) && front.runs_answered == 1,
        "the answer parks the real run"
    );
    assert_eq!(chat.task(root.person().client()).expect("task document").chip.phase, jig_client::contract::Phase::Idle);
}
type ChatWorld = jig_client_kit::harness::World<temper_client_world::app::Temper, temper_client_world::front::Joint>;
const CHANGE_TITLE: &[u8] = b"Export the table as CSV";
const OFFER_PROJECT: u32 = 1;
const COPY_KEY: u8 = 84;
const COPY_BUDGET: u64 = 20;
const STORY_STEPS: u32 = 200;
const STORY_WORKER: skein_lib::Token = skein_lib::Token::new(7);
const PAST_CLOSE_GRACE: skein_lib::Duration = skein_lib::Duration::from_secs(6);

fn printed(world: &ChatWorld, person: jig_client_kit::harness::ClientId) -> String {
    let limits = fixtures::domain_limits();
    let words = fixtures::phrasebooks(&limits);
    let bounds = fixtures::view_bounds(&limits, &words);
    let mut print = skein_ui_text::Print::new(&bounds.tree).expect("print bounds");
    skein_ui_text::render(world.tree(person), b"temper", None, &mut print);
    String::from_utf8(print.text.as_slice().to_vec()).expect("printed UTF-8")
}

// temper/docs/design/client/pages/chat/README.md, 1: the standing offer's button, not an inbox decision.
fn accept_button() -> Find {
    Find::exactly_named(Role::Button, b"Accept").within(Box::new([skein_fake_person::Target::ExactRole {
        role: Role::Region,
        name: b"Offers".as_slice().into(),
    }]))
}

fn accepted_delegate(chat: &temper_client_domain::pages::chat::Chat, offer: u32) -> u64 {
    use temper_client_domain::pages::chat::Accepted;
    let [accepted] = chat.accepts() else { panic!("one accept on the chat: {:?}", chat.accepts()) };
    assert_eq!(accepted.offer.number, offer);
    let Accepted::Started { task, after: None, ref goals } = accepted.answer else {
        panic!("the offer starts a delegate at once: {:?}", accepted.answer);
    };
    assert!(goals.is_empty(), "a single delegate, not a milestone");
    task
}

fn task_card(task: u64, find: Find) -> Find {
    find.within(Box::new([skein_fake_person::Target::ExactRole {
        role: Role::Region,
        name: format!("Task {task}").into_bytes().into(),
    }]))
}

fn chat_from_new_chat(world: &mut ChatWorld, task: u64) -> jig_client_kit::harness::ClientId {
    use temper_client_domain::Address;
    let person = world.client(fixtures::PARTY, fixtures::chats_page());
    world.at_text_shell(person);
    let see = |find| Step::See { find, within: fixtures::WITHIN };
    let composer = || Find::exactly_named(Role::TextArea, b"What do you want done?");
    world.person(person, vec![see(Find::exactly_named(Role::Link, b"New chat"))]);
    assert_eq!(world.run(Until::Done).verdict, Verdict::Passed);
    assert!(printed(world, person).contains("New chat"));
    world.person(person, fixtures::start_change().into_iter().chain([see(composer())]).collect());
    let outcome = world.run(Until::Done);
    assert_eq!(outcome.verdict, Verdict::Passed, "{outcome:?}");
    assert_eq!(world.root(person).person().pages().address(), &Address::NewChat);
    assert!(printed(world, person).contains("What do you want done?"));
    world.person(
        person,
        vec![
            Step::Type { find: composer(), words: b"Add CSV export".as_slice().into() },
            Step::Send { find: composer() },
            see(Find::exactly_named(Role::Heading { level: 1 }, "T1 · Add CSV export".as_bytes())),
            see(Find::exactly_named(Role::TextArea, b"Message")),
        ],
    );
    let outcome = world.run(Until::Done);
    assert_eq!(outcome.verdict, Verdict::Passed, "{outcome:?}");
    assert_eq!(world.root(person).person().pages().address(), &Address::Chat { task });
    assert!(printed(world, person).contains("Add CSV export"));
    world.back(person);
    world.person(person, vec![see(Find::named(Role::Heading { level: 1 }, b"Talk to an agent"))]);
    let outcome = world.run(Until::Done);
    assert_eq!(outcome.verdict, Verdict::Passed, "Back skips NewChat: {outcome:?}");
    assert_eq!(world.root(person).person().pages().address(), &fixtures::chats_page());
    world.forward(person);
    world.person(person, vec![see(Find::exactly_named(Role::TextArea, b"Message"))]);
    assert_eq!(world.run(Until::Done).verdict, Verdict::Passed);
    person
}

fn approve_change(world: &mut ChatWorld, change: u64) {
    use jig_domain_tasks as tasks;
    let gate = (0..STORY_STEPS)
        .find_map(|_| {
            let front = world.front();
            let gate = front
                .assignments
                .iter()
                .find(|run| {
                    front.engine.task(run.task).is_some_and(|row| {
                        row.requester == tasks::Party::Task(change)
                            && matches!(row.contract, tasks::Contract::Verdict { .. })
                    })
                })
                .cloned();
            if gate.is_none() {
                let outcome = world.run(Until::Steps(2));
                assert!(matches!(outcome.verdict, Verdict::Passed | Verdict::Open { .. }), "{outcome:?}");
            }
            gate
        })
        .expect("review gate assigned");
    world.front().engine.answer(
        STORY_WORKER,
        gate.task,
        gate.attempt,
        0,
        jig_domain_tasks::End::Finished {
            result: jig_domain_tasks::TaskResult::Verdict {
                raised: Box::new([]),
                code: 1,
                fields: Box::new([]),
                words: b"approved".as_slice().into(),
            },
            cancel_delegates: false,
        },
        temper_engine_domain::Parts::none(),
    );
    world.front().engine.settle();
}

#[test]
fn a_new_chat_starts_its_own_copy_and_replaces_the_address() {
    use temper_client_world::front::Joint;
    use temper_engine_domain_world::forge_stand::ForgeStand;
    let mut world = fixtures::world(fixtures::SEED);
    *world.front() = Joint::with_copy_chat_landing(fixtures::SEED, &fixtures::domain_limits());
    world.front().engine.forge = Some(ForgeStand::with(fixtures::REPOSITORIES));
    fixtures::adopt_change_repository(world.front());
    let task = 1;
    chat_from_new_chat(&mut world, task);
    assert!(
        world
            .front()
            .engine
            .store
            .rows
            .contains_key(&temper_engine_domain::Key::Forge(temper_engine_domain_forge::Key::Copy(task),)),
        "New chat creates its own copy"
    );
}

#[test]
fn a_chat_lands_its_accepted_change_offer_and_closes_in_your_chats() {
    use temper_client_world::front::Joint;
    let mut world = fixtures::world(fixtures::SEED);
    *world.front() = Joint::with_delegated_change_landing(fixtures::SEED, &fixtures::domain_limits());
    fixtures::adopt_produced_change_exit(world.front());
    let task = fixtures::open_copy_chat(world.front(), OFFER_PROJECT, COPY_KEY, b"Add CSV export", COPY_BUDGET);
    let offer = fixtures::publish_copy_offer(world.front(), task, b"change", CHANGE_TITLE);
    let person = world.client_with(
        fixtures::PARTY,
        fixtures::chat_page(task),
        fixtures::domain_limits(),
        fixtures::browser_root,
    );
    let see = |find| Step::See { find, within: fixtures::WITHIN };
    let press = |role, name: &[u8]| Step::Press { find: Find::exactly_named(role, name) };
    world.person(
        person,
        vec![see(accept_button()), Step::Press { find: accept_button() }, see(Find::text(b"You accepted Change:"))],
    );
    let outcome = world.run(Until::Done);
    assert_eq!(outcome.verdict, Verdict::Passed, "{outcome:?}");
    let change = accepted_delegate(world.root(person).person().pages().chat().expect("copy chat"), offer);
    let card = |find| task_card(change, find);
    world.person(person, vec![see(card(Find::exactly_named(Role::Status, b"Running")))]);
    let outcome = world.run(Until::Done);
    assert_eq!(outcome.verdict, Verdict::Passed, "{outcome:?}");
    let running = printed(&world, person);
    assert!(running.contains("Running") && running.contains(std::str::from_utf8(CHANGE_TITLE).expect("title")));
    fixtures::finish_change_producer(world.front(), change);
    approve_change(&mut world, change);
    world.person(
        person,
        vec![
            see(card(Find::exactly_named(Role::Status, b"Landed"))),
            see(card(Find::text(b"CI passed. Landed"))),
            see(card(Find::exactly_named(Role::Link, format!("Task {change}").as_bytes()))),
        ],
    );
    let outcome = world.run(Until::Done);
    assert_eq!(outcome.verdict, Verdict::Passed, "{outcome:?}");
    let landed = printed(&world, person);
    assert!(landed.contains("CI passed. Landed"), "result's words: {landed}");
    assert!(landed.contains("] Open"), "the task link's browser text: {landed}");
    world.person(
        person,
        vec![
            press(Role::Button, b"Close"),
            see(Find::exactly_named(Role::Dialog, b"Close this chat?")),
            press(Role::Button, b"Close chat"),
            Step::Pause { span: PAST_CLOSE_GRACE },
            see(Find::text(b"Closed at 00:00")),
            see(Find::exactly_named(Role::Paragraph, "T1 · model".as_bytes())),
            Step::Gone { find: Find::exactly_named(Role::TextArea, b"Message"), within: fixtures::WITHIN },
        ],
    );
    let outcome = world.run(Until::Done);
    assert_eq!(outcome.verdict, Verdict::Passed, "{outcome:?}");
    assert!(printed(&world, person).contains("Closed"));
    world.person(
        person,
        vec![
            Step::Go { address: fixtures::chats_page() },
            see(Find::named(Role::Heading { level: 1 }, b"Talk to an agent")),
            press(Role::Button, b"Closed"),
            see(Find::exactly_named(Role::Link, b"T1")),
            see(Find::exactly_named(Role::Status, b"Closed").within(Box::new([
                skein_fake_person::Target::ExactRole { role: Role::List, name: b"Your chats".as_slice().into() },
            ]))),
        ],
    );
    let outcome = world.run(Until::Done);
    assert_eq!(outcome.verdict, Verdict::Passed, "{outcome:?}");
    let closed = printed(&world, person);
    assert!(closed.contains("Closed") && closed.contains("Add CSV export"), "closed row: {closed}");
    assert!(
        !world.front().engine.store.rows.values().any(|record| matches!(
            record,
            temper_engine_domain::Record::Core(jig_domain_core::Record::Tasks(jig_domain_tasks::Stored::Live(_)))
        )),
        "closing the chat after its change lands leaves no live work"
    );
}
const CLOSE_REQUEST: skein_lib::Token = skein_lib::Token::new(1107);
const CLOSE_KEY: [u8; 16] = [37; 16];
const CLOSE_GRACE: skein_lib::Duration = skein_lib::Duration::from_secs(5);
const AFTER_CANCEL_ANSWER: skein_lib::Time = skein_lib::Time::from_nanos(6_100_000_000);
const AFTER_GRACE: skein_lib::Time = skein_lib::Time::from_nanos(6_000_000_000);
#[test]
fn a_prepared_close_expires_through_the_fronts_clock() {
    use jig_client_kit::harness::Front;
    use temper_engine_domain::{self as engine, PartyInput};
    let mut front = temper_client_world::front::Joint::new(fixtures::SEED, fixtures::domain_limits());
    let task = fixtures::chat(&mut front, b"A chat to close");
    front.engine.send(engine::Event::Party(PartyInput::Act {
        act: Box::new(jig_domain_contract::ops::Act::one(
            jig_domain_contract::ops::Actor::Party {
                reply: skein_lib::ReplyTo::new(CLOSE_REQUEST),
                sign_in: front.engine.session(),
                key: CLOSE_KEY,
            },
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Cancel {
                task,
                reason: b"Chat closed".as_slice().into(),
                grace: Some(CLOSE_GRACE),
            },
        )),
        carrying: None,
        models: Box::new([]),
        kinds: Box::new([]),
    }));
    front.engine.settle();
    let _events = front.poll(AFTER_GRACE, skein_lib::Wall::from_nanos(AFTER_GRACE.as_nanos()));
    let _events = front.poll(AFTER_CANCEL_ANSWER, skein_lib::Wall::from_nanos(AFTER_CANCEL_ANSWER.as_nanos()));
    assert!(
        front.engine.task(task).is_none(),
        "grace timer ends live work: task={:?}; deadline={:?}; host={:?}; deliveries={:?}",
        front.engine.task(task),
        front.engine.root.next_deadline(&front.engine.env),
        front.engine.host_requests,
        front.engine.delivered
    );
}

const GOAL_TITLE: &[u8] = b"A lasting goal";
// offers.md, 3.2: taking words joins the title and description with a blank line.
const GOAL_WORDS: &[u8] = b"A lasting goal\n\n";
const GOAL_PRIORITY: u32 = 1;

fn offered_goal(front: &mut temper_client_world::front::Joint) -> (u64, u32) {
    fixtures::adopt_goal_exit(front);
    let chat = fixtures::open_copy_chat(front, OFFER_PROJECT, COPY_KEY, b"Offer a goal", COPY_BUDGET);
    let offer = fixtures::publish_copy_offer(front, chat, b"goal", GOAL_TITLE);
    (chat, offer)
}

fn copy_offer(
    front: &temper_client_world::front::Joint,
    chat: u64,
    offer: u32,
) -> &temper_engine_domain_forge::CopyOffer {
    use temper_engine_domain::{Key, Record};
    use temper_engine_domain_forge as forge;
    let Some(Record::Forge { row }) = front.engine.store.rows.get(&Key::Forge(forge::Key::Copy(chat))) else {
        panic!("the chat's copy is stored");
    };
    let forge::Stored::Copy(copy) = row.as_ref() else { panic!("the copy row") };
    copy.offer(offer).expect("the numbered offer is stored on the copy")
}

#[test]
fn a_standing_goal_offer_waits_for_the_chats_person() {
    use jig_domain_tasks as tasks;
    let mut front = super::task::report_front();
    let (chat, offer) = offered_goal(&mut front);
    let standing = copy_offer(&front, chat, offer);
    assert_eq!(standing.state, temper_engine_domain_forge::CopyOfferState::Standing);
    assert_eq!(standing.title.as_ref(), GOAL_TITLE);
    assert_eq!(front.engine.task(chat).expect("owning chat").requester, tasks::Party::Person(fixtures::PARTY));
    assert!(
        !front.engine.store.rows.values().any(|record| matches!(record,
            temper_engine_domain::Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(row)))
            if row.requester == tasks::Party::Task(chat)
        )),
        "a standing offer has not started work beneath the chat"
    );
}

fn assert_accepted_goal(front: &temper_client_world::front::Joint, chat: u64, offer: u32, goal: u64) {
    use jig_domain_tasks as tasks;
    use temper_engine_domain_forge::CopyOfferState;
    assert_eq!(copy_offer(front, chat, offer).state, CopyOfferState::Started { task: goal });
    let row = front.engine.task(goal).expect("the accepted goal is live");
    assert_eq!(row.spec.words.as_ref(), GOAL_WORDS);
    assert_eq!(row.tracked, Some(GOAL_PRIORITY));
    assert_eq!(row.requester, tasks::Party::Task(chat));
    assert!(
        matches!(row.funder, tasks::Funder::Pool { person: fixtures::PARTY, project: OFFER_PROJECT, .. }),
        "person's pool: {:?}",
        row.funder
    );
}

#[test]
fn a_goal_offer_accepted_in_the_chat_becomes_its_delegate_card() {
    let mut world = fixtures::world(fixtures::SEED);
    *world.front() = super::task::report_front();
    let (task, offer) = offered_goal(world.front());
    let limits = fixtures::domain_limits();
    let chat = world.client_with(fixtures::PARTY, fixtures::chat_page(task), limits, fixtures::browser_root);
    let inbox = world.client_with(fixtures::PARTY, fixtures::inbox(), limits, fixtures::browser_root);
    let see = |find| Step::See { find, within: fixtures::WITHIN };
    let no_inbox_accept =
        || Step::Gone { find: Find::exactly_named(Role::Button, b"Accept"), within: fixtures::WITHIN };
    world.person(chat, vec![see(Find::text("Goal · A lasting goal".as_bytes())), see(accept_button())]);
    world.person(inbox, vec![see(Find::text(b"Nothing needs you.")), no_inbox_accept()]);
    let outcome = world.run(Until::Done);
    assert_eq!(outcome.verdict, Verdict::Passed, "{outcome:?}");

    world.person(
        chat,
        vec![
            Step::Press { find: accept_button() },
            see(Find::text(b"You accepted Goal:")),
            Step::Gone { find: Find::named(Role::Dialog, b"Accept this proposal?"), within: fixtures::WITHIN },
        ],
    );
    world.person(inbox, vec![no_inbox_accept()]);
    let outcome = world.run(Until::Done);
    assert_eq!(outcome.verdict, Verdict::Passed, "{outcome:?}");
    let goal = accepted_delegate(world.root(chat).person().pages().chat().expect("chat"), offer);
    assert_accepted_goal(world.front(), task, offer, goal);
    world.person(chat, vec![see(task_card(goal, Find::exactly_named(Role::Link, format!("Task {goal}").as_bytes())))]);
    let outcome = world.run(Until::Done);
    assert_eq!(outcome.verdict, Verdict::Passed, "{outcome:?}");
}

const INBOX_CLIENT: jig_client_kit::harness::ClientId = jig_client_kit::harness::ClientId(1);
#[test]
fn the_goal_offer_fixture_admits_both_chat_and_inbox_clients() {
    let mut front = super::task::report_front();
    let (task, _) = offered_goal(&mut front);
    let probes = watch_goal_offer(&mut front, task);
    goal_offer_watches(&probes);
}

type Probe = (temper_client_world::app::Root, skein_lib::Queue<temper_client_domain::Request>);
const PROBE_ROUNDS: usize = 24;
fn probe(seed: u64, address: temper_client_domain::Address) -> Probe {
    use jig_client_kit::harness::App;
    use temper_client_world::app::Temper;
    let limits = fixtures::domain_limits();
    let mut root = temper_client_world::app::Root::Person(Box::new(temper_client_domain::unlinked(&limits, seed)));
    let mut out = skein_lib::Queue::uncapped();
    Temper::step(
        &mut root,
        &skein_lib::Env { now: DIAGNOSTIC_NOW, wall: DIAGNOSTIC_WALL, limits },
        Temper::start(address, Vec::new(), START_OFFSET),
        &mut out,
    );
    (root, out)
}
fn pump(front: &mut temper_client_world::front::Joint, probes: &mut [Probe]) {
    use jig_client_kit::harness::{App, ClientId, Duty, Front};
    use temper_client_world::app::Temper;
    let env = skein_lib::Env { now: DIAGNOSTIC_NOW, wall: DIAGNOSTIC_WALL, limits: fixtures::domain_limits() };
    for _ in 0..PROBE_ROUNDS {
        for (index, (root, out)) in probes.iter_mut().enumerate() {
            Temper::take(root, &env, out);
            while let Some(request) = out.pop() {
                if let Duty::Wire(request) = Temper::duty(request) {
                    front.wire(ClientId(index), env.now, env.wall, request);
                }
            }
        }
        for (who, event) in front.poll(env.now, env.wall) {
            front.received(who, &event);
            let (root, out) = &mut probes[who.0];
            Temper::step(root, &env, event, out);
        }
    }
}
fn watch_goal_offer(front: &mut temper_client_world::front::Joint, chat: u64) -> [Probe; 2] {
    use jig_client_kit::harness::Front;
    let mut probes = [probe(fixtures::SEED, fixtures::chat_page(chat)), probe(fixtures::SEED + 1, fixtures::inbox())];
    for client in [DIAGNOSTIC_CLIENT, INBOX_CLIENT] {
        front.bind(client, fixtures::PARTY);
    }
    pump(front, &mut probes);
    probes
}

fn goal_offer_watches(probes: &[Probe; 2]) -> (jig_client::Handle, jig_client::Handle) {
    use temper_client_domain::pages::chat::Copy;
    let chat = probes[0].0.person();
    let inbox = probes[1].0.person();
    assert_eq!(chat.client().link().party, Some(fixtures::PARTY));
    assert_eq!(inbox.client().link().party, Some(fixtures::PARTY));
    let chat_page = chat.pages().chat().expect("chat page");
    let task = chat.client().document(chat_page.document).expect("chat task watch");
    assert_eq!(task.state, jig_client::State::Live);
    assert!(chat_page.task(chat.client()).is_some(), "chat's task document answered");
    assert!(matches!(chat_page.copy(), Copy::Held(_)), "chat's copy document answered");
    let inbox_page = inbox.pages().inbox().expect("inbox page");
    let entries = inbox.client().document(inbox_page.entries).expect("inbox watch");
    assert_eq!(entries.state, jig_client::State::Live);
    assert!(entries.latest.is_some(), "inbox document answered");
    assert!(
        inbox_page.cards.iter().all(|card| !matches!(card.object, jig_client::contract::ObjectKey::Proposal(_))),
        "the chat's offer is not an inbox proposal"
    );
    (chat_page.document, inbox_page.entries)
}

#[test]
fn accepting_a_goal_offer_with_chat_and_inbox_watches_settles_the_engine() {
    use jig_client_kit::harness::App;
    use temper_client_domain::{Action, Event, pages::Act};
    let mut front = super::task::report_front();
    let (task, offer) = offered_goal(&mut front);
    let mut probes = watch_goal_offer(&mut front, task);
    let watches = goal_offer_watches(&probes);
    let env = skein_lib::Env { now: DIAGNOSTIC_NOW, wall: DIAGNOSTIC_WALL, limits: fixtures::domain_limits() };
    let (root, out) = &mut probes[0];
    temper_client_world::app::Temper::step(
        root,
        &env,
        Event::Act { action: Action::Pages(Act::AcceptOffer { offer }) }.into(),
        out,
    );
    pump(&mut front, &mut probes);
    front.engine.settle();
    pump(&mut front, &mut probes);
    assert_eq!(goal_offer_watches(&probes), watches, "both original watches stayed live");
    assert!(front.engine.root.quiescent(), "engine settled with both watches open");

    let person = probes[0].0.person();
    let chat = person.pages().chat().expect("chat");
    let goal = accepted_delegate(chat, offer);
    assert_accepted_goal(&front, task, offer, goal);
    let delegate = chat.delegation(person.client(), goal).expect("the delegate's card has a task document");
    assert_eq!(delegate.chip.task, goal);
    assert!(delegate.result.is_none(), "the accepted delegate is still live");
}

#[test]
fn opening_a_chat_clears_its_reply_from_the_engines_inbox() {
    let mut world = fixtures::world(fixtures::SEED);
    let task = fixtures::replied_chat(world.front(), b"Hello");
    let person = world.client(fixtures::PARTY, fixtures::inbox());
    world.person(
        person,
        vec![
            Step::See { find: Find::named(Role::Heading { level: 3 }, b"replied"), within: fixtures::WITHIN },
            Step::Go { address: fixtures::chat_page(task) },
            Step::See { find: Find::named(Role::TextArea, b"Message"), within: fixtures::WITHIN },
            Step::Press { find: Find::exactly_named(Role::Link, b"Needs you") },
            Step::See { find: Find::named(Role::Heading { level: 1 }, b"Inbox"), within: fixtures::WITHIN },
            Step::Gone { find: Find::named(Role::Heading { level: 3 }, b"replied"), within: fixtures::WITHIN },
        ],
    );
    let outcome = world.run(Until::Done);
    assert_eq!(outcome.verdict, Verdict::Passed, "{outcome:?}");
}

#[test]
fn a_refused_close_stays_in_its_sheet_until_kept() {
    let mut world = fixtures::world(fixtures::SEED);
    let task = fixtures::replied_chat(world.front(), b"Close elsewhere while I consider closing");
    let person = world.client(fixtures::PARTY, fixtures::chat_page(task));
    world.person(
        person,
        vec![
            Step::See { find: Find::named(Role::Button, b"Close"), within: fixtures::WITHIN },
            Step::Press { find: Find::named(Role::Button, b"Close") },
            Step::See { find: Find::named(Role::Dialog, b"Close this chat?"), within: fixtures::WITHIN },
        ],
    );
    assert_eq!(world.run(Until::Done).verdict, Verdict::Passed);
    fixtures::cancel_replied_chat(world.front(), task);
    world.person(
        person,
        vec![
            Step::Press { find: Find::named(Role::Button, b"Close chat") },
            Step::See {
                find: Find::text(b"No visible object with that name").within(Box::new([
                    skein_fake_person::Target::Role { role: Role::Dialog, name: b"Close this chat?".as_slice().into() },
                ])),
                within: fixtures::WITHIN,
            },
            Step::Press { find: Find::named(Role::Button, b"Keep it") },
            Step::Gone { find: Find::named(Role::Dialog, b"Close this chat?"), within: fixtures::WITHIN },
            Step::See { find: Find::text(b"Closed at"), within: fixtures::WITHIN },
        ],
    );
    let outcome = world.run(Until::Done);
    assert_eq!(outcome.verdict, Verdict::Passed, "{outcome:?}");
}

#[test]
fn a_chat_pauses_resumes_and_a_message_resumes_it() {
    let mut world = fixtures::world(fixtures::SEED);
    let task = fixtures::chat(world.front(), b"Hello");
    let person = world.client(fixtures::PARTY, fixtures::chat_page(task));
    let see = |find| Step::See { find, within: fixtures::WITHIN };
    let gone = |find| Step::Gone { find, within: fixtures::WITHIN };
    let button = |name: &[u8]| Find::exactly_named(Role::Button, name);
    let paused = || Find::exactly_named(Role::Status, b"Paused");
    world.person(
        person,
        vec![
            see(button(b"Pause")),
            Step::Press { find: button(b"Pause") },
            see(paused()),
            see(button(b"Resume")),
            gone(button(b"Pause")),
            gone(Find::text(b"Applied")),
            see(Find::text(b"Sending resumes this chat.")),
            Step::Press { find: button(b"Resume") },
            gone(paused()),
            gone(Find::text(b"Applied")),
            see(button(b"Pause")),
            Step::Press { find: button(b"Pause") },
            see(paused()),
        ],
    );
    let result = world.run(Until::Done);
    assert_eq!(result.verdict, Verdict::Passed, "{result:?}");
    // The message starts a new attempt; Pause has cancelled both earlier runs.
    world.front().reply_in_pieces(&[b"Working", b"\nAnswered by the run"]);
    world.person(
        person,
        vec![
            Step::Type { find: Find::named(Role::TextArea, b"Message"), words: b"And then?".as_slice().into() },
            Step::Press { find: button(b"Send") },
            gone(paused()),
            see(Find::text(b"And then?")),
        ],
    );
    let result = world.run(Until::Done);
    assert_eq!(result.verdict, Verdict::Passed, "{result:?}");
    let chat = world.front().engine.task(task).expect("live chat");
    assert!(!matches!(chat.phase, jig_domain_tasks::Phase::Held { .. }));
    assert_eq!(chat.inbox.iter().filter(|message| message.words.as_ref() == b"And then?").count(), 1);
    assert!(world.front().release_reply(), "release the resumed reply's suffix");
    assert!(world.front().release_reply(), "commit the resumed reply");
    world.person(person, vec![see(Find::text(b"Answered by the run"))]);
    let result = world.run(Until::Done);
    assert_eq!(result.verdict, Verdict::Passed, "{result:?}");
}
