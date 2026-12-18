//! Ask temper chats through ctl and scripted runs in the joined world
//! (temper/docs/design/domain/agent/ask-temper.md; temper/docs/design/testing/checks.md, 3 and 4).
use jig_client_kit::harness::{ClientId, World};
use jig_domain_core::{SettingsAnswer, settings as s};
use jig_domain_tasks as tasks;
use skein_lib::Duration;
use temper_client_domain::Address;
use temper_client_tools::jig::Printed;
use temper_client_world::{
    app::Temper,
    fixtures,
    front::{HostAnswer, Joint},
};
use temper_engine_domain as engine;

type ClientWorld = World<Temper, Joint>;
const REASON: &str = "Give chats more time to wait\ntemper enforces\nCharter 1 waits two seconds.\nyour agents follow\nThe chat's instructions stay as written.\nRunning work stays on its held revision.";
const WAYS_REASON: &[u8] = b"Show drafts, goals and changes.";
const PROJECT: u32 = 1;

fn call(world: &mut ClientWorld, agent: ClientId, words: &[&[u8]]) -> Printed {
    let number = fixtures::give(world, agent, words);
    fixtures::answered(world, agent, number)
}

fn text(world: &mut ClientWorld, agent: ClientId, words: &[&[u8]]) -> String {
    let printed = call(world, agent, words);
    assert_eq!(printed.status, 0, "{printed:?}");
    String::from_utf8(printed.stdout.into_vec()).expect("ctl UTF-8")
}

pub(super) fn propose(member: bool, items: Option<Box<[s::Item]>>) -> (ClientWorld, ClientId, u64, String) {
    let reason = if items.is_some() { WAYS_REASON } else { REASON.as_bytes() };
    propose_in(fixtures::asking_world(fixtures::SEED, member), items, reason)
}
fn propose_in(
    mut world: ClientWorld,
    items: Option<Box<[s::Item]>>,
    reason: &[u8],
) -> (ClientWorld, ClientId, u64, String) {
    let agent = fixtures::asking_agent(&mut world);
    let started = call(
        &mut world,
        agent,
        &[
            b"chat",
            b"start",
            b"--project",
            b"1",
            b"--template",
            b"5",
            b"Let chats wait two seconds; keep running work on its revision.",
            b"--key",
            b"ask",
        ],
    );
    assert_eq!(started.status, 0, "{started:?}");
    let task = fixtures::done_task(&started);
    let front = world.front();
    let assignment = front.assignments.last().expect("Ask temper run assigned");
    assert_eq!((assignment.task, assignment.charter), (task, 11));
    assert_ne!(assignment.run.policy.tools.0 & jig_domain_core::ToolFamilies::JIG.settings, 0);
    let SettingsAnswer::Inventory(inventory) = read_settings(front, task, 1, b"settings") else {
        panic!("settings inventory")
    };
    assert_eq!(inventory.newest, 1);
    let SettingsAnswer::Setting(charter) = read_settings(front, task, 2, b"settings charter 1") else {
        panic!("whole charter")
    };
    assert_eq!(charter.revision, 1);
    let Some(s::Value::Charter(mut charter)) = charter.value else { panic!("charter 1") };
    assert_eq!(charter.policy.waiting, Duration::from_secs(1));
    charter.policy.waiting = Duration::from_secs(2);
    let items = items.unwrap_or_else(|| {
        Box::new([s::Item { setting: s::Setting::Charter(1), edit: s::Edit::Set(s::Value::Charter(charter)) }])
    });
    let kinds = temper_engine_domain_world::kinds::decoded(&items);
    let proposed = front.host_tool(
        task,
        3,
        engine::Tool::ProposeSettings { more: false, against: inventory.newest, items, reason: reason.into(), kinds },
    );
    let HostAnswer::Tool(engine::CallAnswer::Proposed { proposal, holder }) = proposed else {
        panic!("settings proposal: {proposed:?}")
    };
    assert_eq!(holder, tasks::ProposalHolder::Policy { project: 0, kind: tasks::ProposalKind::Settings });
    (world, agent, task, format!("t{task}/{proposal}"))
}

fn read_settings(front: &mut Joint, task: u64, completion: u32, address: &[u8]) -> SettingsAnswer {
    let answer = front.host_tool(task, completion, engine::Tool::See { line: address.into(), from: 0, page: None });
    let HostAnswer::See(answer) = answer else { panic!("see settings: {answer:?}") };
    let engine::SeeAnswer::Settings(settings) = *answer else { panic!("see settings: {answer:?}") };
    settings.answer
}

fn see(world: &mut ClientWorld, person: ClientId, find: skein_fake_person::Find) {
    world.person(person, vec![skein_fake_person::Step::See { find, within: fixtures::WITHIN }]);
    let outcome = world.run(jig_client_kit::harness::Until::Done);
    assert_eq!(outcome.verdict, skein_world::domain::Verdict::Passed, "{outcome:?}");
}
fn see_proposal(world: &mut ClientWorld, person: ClientId) {
    see(world, person, skein_fake_person::Find::named(skein_ui::Role::Region, b"Proposal"));
}
fn rail(world: &ClientWorld, person: ClientId, project: u32) -> u32 {
    let root = world.root(person).person();
    root.pages().needs().count(root.client(), root.forge().approvals(), project).count
}
fn project_inbox(project: u32) -> Address {
    Address::Inbox {
        filter: temper_client_domain::address::Filter {
            project: Some(project),
            ..temper_client_domain::address::Filter::ALL
        },
    }
}
pub(super) fn project_areas() -> s::Item {
    use temper_engine_domain_forge::settings;
    let areas = settings::Value::ProjectAreas(settings::ProjectAreas {
        areas: Box::new([settings::Area {
            name: b"tests".as_slice().into(),
            words: b"Tests and fixtures".as_slice().into(),
            owner: settings::AreaOwner::Role(0),
        }]),
    });
    temper_engine_domain_world::kinds::item(14, PROJECT, 1, &areas)
}

const ALTERNATIVES: u32 = 63;
const INCIDENT_ALTERNATIVES: u32 = 32;
const WIDE_PROPOSAL: &[u8] = b"Name the charter's alternative models";
// Stock models occupy catalogue numbers 1 through 32 (jig's settings-catalogue.md, 1).
const STOCK_MODELS: u32 = 32;
// The encoded charter with 63 short model names fits in an 8 KiB review value.
const REVIEW_BYTES: u32 = 8192;

fn alternative_name(number: u32) -> String {
    format!("alternative-{number}")
}

fn wide_catalogue() -> (ClientWorld, engine::Charter) {
    use temper_engine_domain_world::{
        direct::Driver, fixtures::account_rows, oracle::config::copy, protocol, store::Store,
    };

    let mut limits = fixtures::terminal::limits();
    // `with_engine` prices reviews against its default client's text; the person binds below at native limits.
    limits.client.domain.text = REVIEW_BYTES;
    limits.client.domain.long_text = limits.client.domain.long_text.max(REVIEW_BYTES);
    limits.client.domain.turn_text = limits.client.domain.turn_text.max(REVIEW_BYTES);
    let asking = Joint::with_asking(fixtures::SEED, limits, false);
    let mut bounds = asking.engine.env.limits;
    bounds.settings.alternatives = ALTERNATIVES;
    bounds.documents.text_bytes = REVIEW_BYTES;
    // Restore includes the pending charter with all its owned models, not just the stock assignment.
    bounds.loads.transcript_bytes = temper_client_world::front::engine_limits().loads.transcript_bytes;
    let mut config = asking.engine.restart_configuration();
    let charter = config.core.defaults.charters[0].clone();
    let main = &charter.policy.model;
    let model = |number| s::CatalogueModel {
        number,
        model: if number == 1 {
            main.clone()
        } else {
            engine::Model { name: alternative_name(number - 1).into_bytes().into_boxed_slice(), ..main.clone() }
        },
        source: if number <= STOCK_MODELS { s::ModelSource::Stock } else { s::ModelSource::Person },
        first_read: None,
        shown: None,
        description: None,
        picker: false,
        withdrawn: false,
        estimated: false,
    };
    config.core.defaults.models = (1..=STOCK_MODELS).map(model).collect();
    config.core.settings.models = config.core.defaults.models.iter().map(|row| row.model.clone()).collect();
    let ask = &config.core.defaults.charters[1].policy;
    let mut worker = temper_engine_domain_world::protocol::bounds();
    worker.turns = ask.turns;
    worker.time = ask.time;
    worker.message_bytes = bounds.tasks.message_bytes;
    let mut started = Driver::cold(Store::with_limits(&bounds), copy(&config), &bounds);
    started.settle();
    let mut store = started.take_store();
    // The other half of the 64-model catalogue is owned settings, never stock defaults.
    store.seed(
        (STOCK_MODELS + 1..=ALTERNATIVES + 1)
            .map(|number| {
                engine::Record::Core(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::Settings(
                    s::Record::Changed {
                        setting: s::Setting::Model(number),
                        changed: s::Changed { revision: 1, value: Some(s::Value::Model(Box::new(model(number)))) },
                    },
                )))
            })
            .chain(account_rows(&config.core.settings.llm_providers))
            .collect(),
        Box::new([]),
    );
    let mut front = Joint::with_engine(fixtures::SEED, &limits, store, [copy(&config), config], &bounds, 1);
    // Offer room for the stock Ask temper run before it is started.
    front.engine.send(protocol::lost(fixtures::QUESTION_WORKER));
    front.engine.send(protocol::hello_with(fixtures::QUESTION_WORKER, 0, 1, worker, Box::new([])));
    front.engine.settle();
    let world = World::new(
        jig_client_kit::harness::Settings {
            seed: fixtures::SEED,
            words: fixtures::decision_words(),
            ..Default::default()
        },
        front,
    );
    (world, charter)
}

fn terminal_person(seed: u64) -> (temper_client_world::app::Root, temper_client_world::app::View) {
    use temper_client_world::app::{Root, View};
    let limits = fixtures::terminal::limits();
    let words = fixtures::phrasebooks(&limits);
    let bounds = fixtures::view_bounds(&limits, &words);
    (
        Root::Person(Box::new(temper_client_domain::unlinked(&limits, seed))),
        View::Person(Box::new(temper_client_view::View::new(&bounds, &limits, words, fixtures::FORGE))),
    )
}

fn wide_review(world: &ClientWorld, person: ClientId) -> &jig_client::contract::Charter {
    use jig_client::contract as c;
    let page = world.root(person).person().pages().inbox().expect("project inbox");
    assert_eq!(page.cards.len(), 1, "one proposal in project Needs you");
    let Some(c::ReadValue::Proposal(proposal)) = &page.cards.get(0).expect("proposal card").page else {
        panic!("proposal document")
    };
    let c::ProposalAction::Settings(settings) = &proposal.action else { panic!("settings proposal") };
    let review = settings.review.as_ref().expect("settings review");
    let item = review.items.get(0).expect("charter review item");
    let c::ReviewValue::Value(set) = &item.would_be else { panic!("review: {item:?}") };
    let c::SettingValue::Charter(charter) = &set.value else { panic!("charter review") };
    charter
}

fn live_link(world: &ClientWorld, person: ClientId) {
    let link = world.root(person).person().client().link();
    assert_eq!(link.state, jig_client::Link::Live, "{link:?}");
    assert!(!link.unreadable, "{link:?}");
}

#[test]
fn a_wide_charter_proposal_keeps_project_work_and_needs_live() {
    use jig_client_kit::harness::Until;
    use skein_fake_person::Find;
    use skein_ui::Role;

    for count in [INCIDENT_ALTERNATIVES, ALTERNATIVES] {
        let (world, mut charter) = wide_catalogue();
        let expected: Vec<_> = (1..=count).map(alternative_name).collect();
        charter.rest = true;
        charter.policy.alternatives = expected
            .iter()
            .map(|name| engine::Model { name: name.as_bytes().into(), ..charter.policy.model.clone() })
            .collect();
        let item =
            s::Item { setting: s::Setting::Charter(1), edit: s::Edit::Set(s::Value::Charter(Box::new(charter))) };
        let (mut world, _, _, _) = propose_in(world, Some(Box::new([item])), WIDE_PROPOSAL);
        let limits = fixtures::terminal::limits();
        world.front().next_client_limits(limits);
        let person = world.client_with(fixtures::PARTY, Address::Home { project: PROJECT }, limits, terminal_person);
        // Project Home shows the pending need in its rail; the card is on Needs you.
        see(&mut world, person, Find::exactly_named(Role::Link, b"Needs you 1"));
        super::work::open_dashboard(&mut world, person, PROJECT);
        see(&mut world, person, Find::exactly_named(Role::Link, b"Work"));
        let root = world.root(person).person();
        assert_eq!(root.pages().address(), &Address::Home { project: PROJECT });
        let flight = temper_client_domain::pages::work::flight(root, PROJECT).expect("settled In flight reads");
        assert!(flight.pieces.is_empty(), "the proposal chat is not a work root");
        world.go(person, project_inbox(PROJECT));
        see_proposal(&mut world, person);
        assert_eq!(rail(&world, person, PROJECT), 1);
        let found: Vec<_> = wide_review(&world, person).alternatives.iter().map(|model| model.name.bytes()).collect();
        assert_eq!(found, expected.iter().map(String::as_bytes).collect::<Vec<_>>());
        live_link(&world, person);
        let after_retry =
            world.now().saturating_add(limits.client.domain.backoff.first).saturating_add(fixtures::WITHIN);
        let outcome = world.run(Until::Time(after_retry));
        assert_eq!(outcome.verdict, skein_world::domain::Verdict::Passed, "{outcome:?}");
        live_link(&world, person);
    }
}

#[test]
fn a_deployments_proposal_shows_in_each_project_its_owner_owns() {
    use jig_domain_people as people;
    let mut limits = fixtures::domain_limits();
    limits.client.domain.text = 4096;
    limits.client.domain.long_text = 4096;
    let front = Joint::with_asking_projects(fixtures::SEED, limits, false, 3);
    let world = World::new(jig_client_kit::harness::Settings { seed: fixtures::SEED, ..Default::default() }, front);
    let (mut world, agent, _, _) = propose_in(world, None, REASON.as_bytes());
    let driver = &mut world.front().engine;
    let reply = skein_lib::ReplyTo::new(skein_lib::Token::new(2003));
    driver.send(engine::Event::Party(engine::PartyInput::SignedIn {
        until: None,
        held: None,
        reply_to: skein_lib::ReplyTo::new(skein_lib::Token::new(2003)),
        identity: people::Identity {
            key: temper_engine_domain_forge::user_key(1, 8_u64),
            login: b"other".as_slice().into(),
            name: b"Other owner".as_slice().into(),
        },
    }));
    driver.settle();
    let other = driver
        .delivered
        .iter()
        .find_map(|delivery| match delivery {
            engine::Delivery::WebReply { to, reply: people::Reply::SignedIn { person, .. } } if *to == reply => {
                Some(*person)
            }
            _ => None,
        })
        .expect("other owner signed in");
    let session = driver
        .store
        .rows
        .values()
        .find_map(|row| match row {
            engine::Record::Core(jig_domain_core::Record::People(people::Stored::SignIn {
                number, person, ..
            })) if *person == fixtures::PARTY => Some(*number),
            _ => None,
        })
        .expect("owner's sign-in number");
    driver.send(engine::Event::Party(engine::PartyInput::Act {
        act: Box::new(jig_domain_contract::ops::Act::one(
            jig_domain_contract::ops::Actor::Party {
                reply: skein_lib::ReplyTo::new(skein_lib::Token::new(2004)),
                sign_in: session,
                key: [203; 16],
            },
            jig_domain_contract::requests::ApplicationScope::Project(3),
            jig_domain_contract::ops::Op::SetRoles {
                holdings: Box::new([
                    people::Holding { person: other, role: people::Role::Owner },
                    people::Holding { person: fixtures::PARTY, role: people::Role::Member },
                ]),
            },
        )),
        carrying: None,
        models: Box::new([]),
        kinds: Box::new([]),
    }));
    driver.settle();
    let person = world.client(fixtures::PARTY, project_inbox(PROJECT));
    for project in [PROJECT, 2] {
        world.go(person, project_inbox(project));
        see_proposal(&mut world, person);
        assert_eq!(rail(&world, person, project), 1);
    }
    // A shell steps the link's queued callbacks in order from one read, before drawing again.
    world.front().batch_link_callbacks(person);
    world.go(person, project_inbox(3));
    world.run(jig_client_kit::harness::Until::Steps(64));
    let root = world.root(person).person();
    let inbox = root.pages().inbox().unwrap();
    assert!(inbox.delivered(root.client()));
    assert!(inbox.known(), "project 3's filtered needs answered whole");
    assert!(inbox.cards.is_empty());
    assert_eq!(rail(&world, person, 3), 0);
    let inbox = text(&mut world, agent, &[b"inbox", b"--json"]);
    assert!(inbox.contains("\"projects\":[1,2]"), "{inbox}");
}
