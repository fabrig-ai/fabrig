//! A refused inbox delivery is local to its watch (temper/docs/design/client/view.md, 4).

use super::kit;
use jig_client::{Link, TooLarge, contract::Phase};
use jig_client_kit::harness::{App, ClientId, Seen, Settings, Until, World};
use jig_domain_core::settings as s;
use skein_fake_person::{Find, Step, Target};
use skein_lib::Duration;
use skein_ui::{Role, Tree};
use skein_world::domain::Verdict;
use temper_client_domain::{Action, Address, Event, address::Filter, pages::Act};
use temper_client_world::{
    app::{LIVE, Root, Temper, View},
    fixtures,
    front::{HostAnswer, Joint},
};
use temper_engine_domain as engine;
use temper_engine_domain_world::walking;

type Clients = World<Temper, Joint>;
const PROJECT: u32 = 1;
// The task and recovered inbox fit; the pending inbox is 4,461 bytes
// (4,463 in Dashboard's project-needs watch). Only jig's receiver is
// narrowed; the domain and view keep the web preset.
const BOUND: u64 = 2_048;
const REFUSED: TooLarge = TooLarge { field: "Owned.record", bound: BOUND };
const LARGE_PROPOSAL: &[u8] = b"Give chats more time to wait";
const SMALL_PROPOSAL: &[u8] = b"Leave the instructions short";
const REPLY: &[u8] = b"The proposal still waits for your decision.";
const TOO_LARGE: &[u8] = b"This couldn't be shown: it's too large to read.";

#[test]
fn a_large_project_inbox_heals_without_reopening_the_link() {
    let front = Joint::with_asking_work(fixtures::SEED, fixtures::domain_limits());
    let mut world =
        World::new(Settings { seed: fixtures::SEED, words: fixtures::decision_words(), ..Settings::default() }, front);
    let agent = fixtures::asking_agent(&mut world);
    let (large_task, large_proposal) = propose(&mut world, agent, b"large", LARGE_PROPOSAL, 3_072);
    let (small_task, _) = propose(&mut world, agent, b"small", SMALL_PROPOSAL, 8);
    let limits = kit::web(false);
    let mut receiving = limits;
    receiving.client.domain.document_bytes = BOUND;
    world.front().next_client_limits(receiving);
    let person = world.client_with(fixtures::PARTY, Address::Home { project: PROJECT }, limits, browser);
    walk(&mut world, person, vec![see(Find::exactly_named(Role::Status, LIVE))]);
    let stream = world.front().client_stream(person).expect("Live has an open stream");
    // The ways panel is also too large. Home shows its ordinary mode switch, not To begin.
    walk(&mut world, person, vec![see(Find::exactly_named(Role::Button, b"Dashboard"))]);
    world.event(person, Event::Act { action: Action::Pages(Act::OpenDashboard { project: PROJECT }) }.into());
    walk(
        &mut world,
        person,
        vec![
            see(Find::exactly_named(Role::Link, b"Needs you")),
            see(Find::text(b"nothing has landed yet")),
            Step::Gone { find: Find::exactly_named(Role::Navigation, b"Work's filters"), within: fixtures::WITHIN },
        ],
    );

    let root = world.root(person).person();
    let work = temper_client_domain::pages::work::flight(root, PROJECT).expect("settled In flight reads");
    assert!(work.pieces.is_empty());
    let [_, _, needs] = temper_client_domain::pages::work::flight_refusals(root, PROJECT);
    assert_eq!(needs, Some(REFUSED));

    let inbox = Address::Inbox { filter: Filter { project: Some(PROJECT), ..Filter::ALL } };
    world.go(person, inbox.clone());
    see_refusal(&mut world, person);

    // Dashboard, the chat, and Needs you use the same stream. The short proposal's
    // chat can finish its turn while the large proposal is still pending.
    world.go(person, Address::Chat { task: small_task });
    walk(&mut world, person, vec![see(Find::text(SMALL_PROPOSAL))]);
    assert_eq!(task_phase(&world, person), Phase::Running);
    world.front().asking_reply(small_task, REPLY);
    walk(&mut world, person, vec![see(Find::text(REPLY))]);
    run_for(&mut world, fixtures::WITHIN);
    assert_eq!(task_phase(&world, person), Phase::Idle);

    world.go(person, inbox.clone());
    see_refusal(&mut world, person);
    let window = world.root(person).person().pages().inbox().expect("project inbox").window;
    let subscription = world.front().needs_list_watch(person, window).expect("refused watch stays subscribed");
    let proposal = format!("t{large_task}/{large_proposal}");
    let rejected = call(
        &mut world,
        agent,
        &[b"proposal", b"decide", proposal.as_bytes(), b"reject", b"Keep the shorter wait", b"--key", b"reject"],
    );
    assert_eq!(rejected, format!("done: task {large_task}, decide\n"));
    walk(
        &mut world,
        person,
        vec![
            Step::Gone { find: Find::exactly_named(Role::Status, TOO_LARGE), within: fixtures::WITHIN },
            see(Find::exactly_named(Role::Link, SMALL_PROPOSAL)
                .within(Box::new([Target::ExactRole {
                    role: Role::Region, name: "Needs you · 1".as_bytes().into()
                }]))),
            see(Find::exactly_named(Role::Status, LIVE)),
        ],
    );
    let root = world.root(person).person();
    assert_eq!(root.pages().address(), &inbox, "recovery stays on the list");
    let inbox = root.pages().inbox().expect("project inbox");
    assert!(inbox.delivered(root.client()));
    assert_eq!(inbox.too_large(root.client()), None);

    run_for(&mut world, receiving.client.domain.backoff.first.saturating_add(fixtures::WITHIN));
    assert_eq!(world.root(person).person().client().link().state, Link::Live);
    assert_eq!(world.front().client_stream(person), Some(stream), "the original stream never reopened");
    assert_eq!(world.front().needs_list_watch(person, window), Some(subscription), "the same watch healed");
}

fn propose(world: &mut Clients, agent: ClientId, key: &[u8], reason: &[u8], instructions: usize) -> (u64, u64) {
    let number = fixtures::give(
        world,
        agent,
        &[b"chat", b"start", b"--project", b"1", b"--template", b"5", reason, b"--key", key],
    );
    let started = fixtures::answered(world, agent, number);
    assert_eq!(started.status, 0, "{started:?}");
    let task = fixtures::done_task(&started);
    let mut charter = walking::charter();
    charter.policy.waiting = Duration::from_secs(2);
    charter.policy.instructions = vec![b'x'; instructions].into_boxed_slice();
    let items = Box::new([s::Item {
        setting: s::Setting::Charter(1),
        edit: s::Edit::Set(s::Value::Charter(Box::new(charter))),
    }]);
    let answer = world.front().host_tool(
        task,
        1,
        engine::Tool::ProposeSettings { more: false, against: 1, items, reason: reason.into(), kinds: Box::new([]) },
    );
    let HostAnswer::Tool(engine::CallAnswer::Proposed { proposal, .. }) = answer else {
        panic!("settings proposal: {answer:?}");
    };
    (task, proposal)
}

fn call(world: &mut Clients, agent: ClientId, words: &[&[u8]]) -> String {
    let number = fixtures::give(world, agent, words);
    let printed = fixtures::answered(world, agent, number);
    assert_eq!(printed.status, 0, "{printed:?}");
    String::from_utf8(printed.stdout.into_vec()).expect("ctl UTF-8")
}

fn browser(seed: u64) -> (Root, View) {
    let limits = kit::web(false);
    let (bounds, words) = temper_client_shell_web::limits::view(&limits).expect("shipped browser view limits");
    (
        Root::Person(Box::new(temper_client_domain::unlinked(&limits, seed))),
        View::CheckedPerson {
            view: Box::new(temper_client_view::View::new(&bounds, &limits, words, fixtures::FORGE)),
            check: never_offline,
        },
    )
}

fn never_offline(tree: &Tree) {
    assert!(!Temper::seen(tree).contains(&Seen::Link { live: false }), "the frame must not draw Offline");
}

fn task_phase(world: &Clients, person: ClientId) -> Phase {
    let root = world.root(person).person();
    root.pages().chat().expect("chat page").task(root.client()).expect("watched task").chip.phase
}

fn see_refusal(world: &mut Clients, person: ClientId) {
    let needs = || Target::Role { role: Role::Main, name: Box::new([]) };
    let details = format!("Needs you: Owned.record passes its bound of {BOUND}.");
    walk(
        world,
        person,
        vec![
            see(Find::exactly_named(Role::Status, TOO_LARGE).within(Box::new([needs()]))),
            see(Find::text(details.as_bytes()).within(Box::new([
                needs(),
                Target::ExactRole { role: Role::Disclosure, name: Box::from(&b"Details"[..]) },
            ]))),
            see(Find::exactly_named(Role::Status, LIVE)),
        ],
    );
    let root = world.root(person).person();
    let inbox = root.pages().inbox().expect("project inbox");
    assert_eq!(inbox.too_large(root.client()), Some(REFUSED));
}

fn see(find: Find) -> Step<Address> {
    Step::See { find, within: fixtures::WITHIN }
}

fn walk(world: &mut Clients, person: ClientId, steps: Vec<Step<Address>>) {
    world.person(person, steps);
    let outcome = world.run(Until::Done);
    assert_eq!(outcome.verdict, Verdict::Passed, "{outcome:?}");
}

fn run_for(world: &mut Clients, span: Duration) {
    let outcome = world.run(Until::Time(world.now().saturating_add(span)));
    assert_eq!(outcome.verdict, Verdict::Passed, "{outcome:?}");
}
