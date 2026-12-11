//! Dashboard holds its own roots and shares the project's facts with Goals
//! (temper/docs/design/client/pages/README.md and temper/docs/design/client/view-navigation.md, 1;
//! temper/docs/design/testing/checks.md, 3).
use jig_client::{Handle, Latest, contract as c};
use jig_client_kit::harness::{ClientId, Settings, Until, World};
use jig_domain_authority as authority;
use jig_domain_people as people;
use skein_fake_person::{Find, Step, Target};
use skein_forge::api;
use skein_lib::{Duration, Queue, ReplyTo, Time, Token};
use skein_ui::{Role, State};
use skein_world::domain::Verdict;
use temper_client_domain::{
    Action, Address, ChatsFilter, Event, GoalsFilter,
    pages::{Act, work},
};
use temper_client_world::{app::Temper, fixtures, front::Joint};
use temper_engine_domain as engine;
use temper_engine_domain_world::{store::Store, walking};

type ClientWorld = World<Temper, Joint>;

fn client_limits() -> temper_client_domain::Limits {
    let mut limits = fixtures::domain_limits();
    limits.client.domain.reads = 16; // The lists, their refreshes and the change's task.
    // Session watches and both projects' lists overlap while the first project's watches close.
    limits.client.domain.handles = 24;
    limits.client.domain.watches = 24;
    limits
}
fn client(seed: u64) -> (temper_client_world::app::Root, temper_client_world::app::View) {
    make_client(seed, &client_limits(), temper_client_view::words::Shell::Terminal)
}
fn make_client(
    seed: u64,
    limits: &temper_client_domain::Limits,
    shell: temper_client_view::words::Shell,
) -> (temper_client_world::app::Root, temper_client_world::app::View) {
    (
        temper_client_world::app::Root::Person(Box::new(temper_client_domain::unlinked(limits, seed))),
        temper_client_world::app::View::Person(Box::new(make_view(limits, shell))),
    )
}

fn make_view(
    limits: &temper_client_domain::Limits,
    shell: temper_client_view::words::Shell,
) -> temper_client_view::View {
    let mut words = fixtures::phrasebooks(limits);
    words.shell = shell;
    let bounds = fixtures::view_bounds(limits, &words);
    temper_client_view::View::new(&bounds, limits, words, fixtures::FORGE)
}
const FIRST: u32 = 1;
const SECOND: u32 = 2;
const FIRST_GOAL: &[u8] = b"Plan the orchard";
const SECOND_GOAL: &[u8] = b"Plan the harbour";
const FIRST_CHAT: &[u8] = b"Sketch the orchard";
const SECOND_CHAT: &[u8] = b"Sketch the harbour";
const CHANGE: &[u8] = b"Plant the first tree";
// Two goals, two chats and the first chat's change.
const TASKS: u32 = 5;
// Two running chats; the listed goals reserve no spend and the change is a procedure.
const SLOTS: u32 = 2;
// Each chat reserves 200 of its project's 500.
const CHAT_SPEND: u64 = 200;
const CHANGE_SPEND: u64 = 100;
// Forge read, push, open, land, issue and comment grants, as the change-panel fixture.
const GRANTS: [u16; 6] = [1, 2, 3, 4, 7, 13];

fn configuration(limits: &mut engine::Limits) -> engine::Config {
    let mut config = walking::config(fixtures::SEED);
    config.core.connectors = Box::new([fixtures::FORGE]);
    config.core.parts = temper_engine_domain_forge::parts::kinds(fixtures::FORGE);
    config.core.defaults.rules.ceiling.notes = authority::Scopes(1);
    let executors: Box<[authority::Executor]> =
        Box::new([authority::Executor::Charter(1), authority::Executor::Charter(4), authority::Executor::Procedure(2)]);
    config.core.defaults.rules.ceiling.delegation.kinds.clone_from(&executors);
    config.core.defaults.rules.ceiling.delegation.depth = 2;
    let grants = GRANTS
        .map(|kind| authority::Grant {
            connector: fixtures::FORGE,
            kind,
            pattern: authority::Pattern {
                segments: [b"forge".as_slice(), fixtures::FORGE_HOST, b"acme"].map(Box::from).into(),
                last: authority::Last::Open(b"shop".as_slice().into()),
            },
        })
        .into();
    config.core.defaults.rules.ceiling.grants = grants;
    let project = &mut config.core.seed_projects[0].policy;
    project.permissions = Box::new([]);
    project.policy.ceiling = config.core.defaults.rules.ceiling.clone();
    project.policy.projections.clone_from(&project.policy.ceiling.grants);
    let owner = &mut project.policy.roles[0].authority;
    owner.notes = authority::Scopes(1);
    owner.delegation.kinds = executors;
    owner.delegation.depth = 2;
    owner.grants.clone_from(&project.policy.ceiling.grants);
    for template in &mut config.core.defaults.templates {
        if template.tracked.is_some() {
            template.deadline = people::TemplateDeadline::None;
        }
    }
    // The deployment owner makes the second project through the same entrance as the switcher.
    let owner = config.core.owners[0].clone();
    config.core.owners = Box::new([owner.clone(), people::InitialOwner { project: 0, identity: owner.identity }]);
    limits.people.initial_owners = 2;
    fixtures::configure_copy_work(&mut config, limits);
    let mut reviewer = config.core.defaults.charters[0].clone();
    reviewer.number = 4;
    reviewer.name = Some(b"reviewer".as_slice().into());
    config.core.defaults.charters = Box::new([config.core.defaults.charters[0].clone(), reviewer]);
    temper_client_world::front::first_run_projects(&mut config, limits);
    // A pushed change waits outside the queue until the owner reviews it on the forge.
    let landing = engine::LandingRule {
        sets: Box::new([]),
        connector: fixtures::FORGE,
        kind: 4,
        enforce: true,
        pattern: authority::Pattern {
            segments: [b"forge".as_slice(), fixtures::FORGE_HOST, b"acme", b"shop", b"branch"].map(Box::from).into(),
            last: authority::Last::Exact(b"main".as_slice().into()),
        },
        ci: false,
        up_to_date: false,
        gates: Box::new([]),
        approvals: Box::new([engine::Approval { role: 0, people: 1, freshness: engine::Freshness::Clean }]),
    };
    let mut projects: skein_lib::Map<u32, Box<[engine::LandingRule]>> = skein_lib::Map::with_capacity(1);
    projects.insert(FIRST, Box::new([landing.clone()])).expect("first project's landing");
    config.kinds_stock = engine::landing_stock(&[landing], &projects, 1, 4);
    let stock = config.kinds_stock.into_vec();
    config.kinds_stock = stock.into_boxed_slice();
    config
}

fn ask(front: &mut Joint, key: u8, ask: jig_domain_people::PartyIntent) -> people::Outcome {
    let sign_in = front.engine.session();
    ask_as(front, sign_in, key, ask)
}

fn ask_as(front: &mut Joint, sign_in: u64, key: u8, ask: jig_domain_people::PartyIntent) -> people::Outcome {
    let driver = &mut front.engine;
    let to = ReplyTo::new(Token::new(u64::from(key)));
    driver.send(engine::Event::Party(engine::PartyInput::Act {
        act: Box::new({
            let intent = ask;
            jig_domain_contract::ops::Act {
                by: jig_domain_contract::ops::Actor::Party {
                    reply: ReplyTo::new(Token::new(u64::from(key))),
                    sign_in,
                    key: [key; 16],
                },
                scope: intent.scope,
                ops: intent.ops,
                compound: intent.compound,
            }
        }),
        carrying: None,
        models: Box::new([]),
        kinds: Box::new([]),
    }));
    driver.settle();
    driver
        .delivered
        .iter()
        .find_map(|delivery| {
            if let engine::Delivery::WebReply { to: reply_to, reply: people::Reply::Outcome(outcome) } = delivery
                && *reply_to == to
            {
                Some(outcome.clone())
            } else {
                None
            }
        })
        .unwrap_or_else(|| panic!("engine outcome for {key}: {:?}", driver.delivered))
}

fn task(front: &mut Joint, project: u32, key: u8, words: &[u8], goal: bool) -> u64 {
    if goal {
        return fixtures::start_report_work(front, project, key, words, Some(0));
    }
    if project == FIRST {
        return fixtures::open_copy_chat(front, project, key, words, CHAT_SPEND);
    }

    raw_chat(front, project, key, words)
}

fn raw_chat(front: &mut Joint, project: u32, key: u8, words: &[u8]) -> u64 {
    // Both projects use the first project's configured policy; the driver's fixture
    // knows seeded projects, while the second was made through the engine.
    let Some(jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(mut batch) }) =
        front.engine.chat_ask(FIRST, words).ops.into_boxed().into_iter().next()
    else {
        panic!("create")
    };
    let spec = &mut batch[0];
    spec.budget = people::Budget::Named;
    spec.authority.spend = CHAT_SPEND;
    spec.flags.conversation = true;
    let people::Outcome::Created { first, .. } = ask(
        front,
        key,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(project),
            jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(batch) },
        ),
    ) else {
        panic!("created task")
    };
    first
}

fn draft(front: &mut Joint, project: u32, key: u8, words: &[u8]) -> u64 {
    let task = task(front, project, key, words, false);
    let run = front.engine.last_assignment();
    let input = format!(
        r##"{{"scope":{{"kind":"goal","project":{project},"goal":{task}}},"description":"Draft for project {project}","body":"# Project {project}\nOur next steps\n"}}"##
    );
    let (answer, failed) =
        temper_engine_domain_world::host_tool::host_tool(&mut front.engine, &run, 1, b"note", input.as_bytes());
    assert!(!failed, "document write: {}", String::from_utf8_lossy(&answer));
    fixtures::reading_turn(front, task, b"Our draft is ready");
    task
}

fn change(front: &mut Joint, chat: u64) -> u64 {
    front.engine.protocol.defer_render = false;
    fixtures::accept_change_exit(front, chat, None, CHANGE, 66, CHANGE_SPEND)
}

fn front(client: &temper_client_domain::Limits, tasks: u32, project_tasks: u32, slots: u32) -> Joint {
    configured_front(client, tasks, project_tasks, slots, b"scripted")
}

fn configured_front(
    client: &temper_client_domain::Limits,
    tasks: u32,
    project_tasks: u32,
    slots: u32,
    charter: &[u8],
) -> Joint {
    let mut limits = temper_client_world::front::engine_limits();
    limits.tasks.tasks = tasks;
    limits.tasks.project_tasks = project_tasks;
    limits.tasks.project_goals = limits.tasks.project_goals.max(project_tasks);
    limits.documents.rows = client.client.domain.rows;
    limits.people.inbox_tasks = tasks * 2;
    limits.people.requests = (tasks * 2).max(12); // Adoption, task creations and the client's automatic Seen.
    limits.people.amendment_bytes = 8192; // Six forge grants in the creation's authority.
    limits.authority.executors = 3;
    limits.tasks.executor_kinds = 3;
    limits.documents.executors = 3;
    limits.tasks.charters = 2;
    limits.tasks.depth = 2;
    limits.tasks.parameters = 6; // Change repository, base, title, source, chat and way.
    limits.tasks.contract_choices = 2; // The stock review verdict choices.
    limits.forge.client.pending = 8; // Goal projections, branch watches and the change's fresh reads overlap.
    limits.forge.holds = limits.forge.holds.max(tasks); // Each unanswered goal can hold a branch.
    limits.forge.client.resources = limits.forge.client.resources.max(limits.forge.holds);
    limits.authority.grants = u32::try_from(GRANTS.len()).expect("fixture grants");
    limits.tasks.authority_grants = limits.authority.grants;
    limits.documents.grants = limits.authority.grants;
    limits.documents.segments = 9; // A change's held forge resource and its grants fit their full paths.
    limits.authority.segments = 8; // Full branch paths, including their slash-separated suffixes.
    limits.authority.segment_bytes = 64;
    limits.tasks.authority_segments = 9;
    limits.tasks.authority_bytes = 512;
    limits.notes.scopes = 3 + limits.authority.grants; // Deployment, project, task and grant scopes.
    limits.fleet.slots = slots;
    limits.fleet.workstreams = limits.fleet.workstreams.max(slots);
    limits.fleet.attempts = limits.fleet.attempts.max(slots * 2);
    limits.call_records = 3; // Two retained note answers and the change's delegation.
    limits.forge.named_calls = limits.call_records;
    limits.tasks.spec_bytes = 1024; // The accepted offer, with its source and resolved change recipe.
    limits.tasks.inbox_bytes = 1024;
    limits.journal.result_bytes = 4096;
    limits.journal.run_bytes = 8192;
    limits.journal.transcript_bytes = 32768; // Whole task rows with the change's forge grants.
    // The restart reads the stored rows for these projects, including their Home entry records.
    limits.loads.rows = TASKS.max(slots);
    if slots > SLOTS {
        limits.loads.bytes = 65_536;
        limits.loads.reply_bytes = 65_536;
    }
    let mut config = configuration(&mut limits);
    config.core.defaults.charters[0].name = Some(charter.into());
    config.core.defaults.workers[0].places = slots;
    let restart = temper_engine_domain_world::oracle::config::copy(&config);
    let mut front = Joint::with_engine_budgets_on(
        fixtures::SEED,
        client,
        Store::with_limits(&limits),
        [config, restart],
        &limits,
        slots,
    );
    front.engine.sign_in();
    front.engine.settle();
    front
}

fn world() -> ClientWorld {
    let mut front = front(&client_limits(), TASKS, 3, SLOTS); // First goal, chat and change.
    let outcome = ask(
        &mut front,
        61,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Deployment,
            jig_domain_contract::ops::Op::MakeProject { name: "Harbour".into(), policy: 1, maker: None },
        ),
    );
    assert!(matches!(outcome, people::Outcome::ProjectMade { project: SECOND, .. }), "{outcome:?}");
    fixtures::adopt_two_work_ways(&mut front, true);
    task(&mut front, FIRST, 62, FIRST_GOAL, true);
    task(&mut front, SECOND, 63, SECOND_GOAL, true);
    let chat = draft(&mut front, FIRST, 64, FIRST_CHAT);
    change(&mut front, chat);
    draft(&mut front, SECOND, 65, SECOND_CHAT);
    World::new(Settings { seed: fixtures::SEED, words: fixtures::decision_words(), ..Settings::default() }, front)
}

fn see(find: Find) -> Step<Address> {
    Step::See { find, within: fixtures::WITHIN }
}
fn gone(find: Find) -> Step<Address> {
    Step::Gone { find, within: fixtures::WITHIN }
}
fn run(world: &mut ClientWorld, person: ClientId, steps: Vec<Step<Address>>) {
    world.person(person, steps);
    let outcome = world.run(Until::Done);
    assert_eq!(outcome.verdict, Verdict::Passed, "{outcome:?}");
}
pub(super) fn open_dashboard(world: &mut ClientWorld, person: ClientId, project: u32) {
    world.event(person, Event::Act { action: Action::Pages(Act::OpenDashboard { project }) }.into());
}

fn dismiss_to_begin(world: &mut ClientWorld, person: ClientId, project: u32) {
    run(world, person, vec![]);
    if temper_client_domain::pages::home::beginning(world.root(person).person(), project, skein_lib::Wall::EPOCH) {
        run(world, person, vec![Step::Press { find: Find::exactly_named(Role::Button, b"Skip") }]);
    }
}

fn filter(label: &[u8]) -> Find {
    Find::named(Role::Link, label)
        .within(Box::new([Target::ExactRole { role: Role::Navigation, name: b"Work's filters".as_slice().into() }]))
}

fn documents(world: &ClientWorld, person: ClientId) -> impl Iterator<Item = (Handle, &Latest)> {
    use temper_client_domain::owner::Owner;
    // Page handles in these scenarios all fit below this bound; rail's reserved handles are not the page's.
    const HANDLES: u64 = 256;
    let client = world.root(person).person().client();
    (1..HANDLES).filter_map(|number| {
        let handle = Handle { asker: Owner::Pages.asker(), number };
        Some((handle, client.document(handle)?.latest?))
    })
}

fn root_head(world: &ClientWorld, person: ClientId) -> (Handle, c::Tasks) {
    documents(world, person)
        .find_map(|(handle, latest)| {
            let Latest::Jig(c::Delivery::Tasks(head)) = latest else { return None };
            head.rows
                .iter()
                .any(|row| temper_client_domain::parts::work(row).is_some())
                .then(|| (handle, head.as_ref().clone()))
        })
        .expect("Work root window with engine-made parts")
}

fn browser(seed: u64) -> (temper_client_world::app::Root, temper_client_world::app::View) {
    make_client(seed, &client_limits(), temper_client_view::words::Shell::Browser)
}

#[test]
fn accepted_change_names_its_task_and_only_the_accepting_party_sees_its_chat() {
    const READER: u64 = 2; // The other seeded project owner.
    const READER_SUBJECT: u64 = 8;
    const BRANCH: &[u8] = b"temper/handed-change";
    const CHECK: &[u8] = b"build";
    let mut front = Joint::with_work_approval(fixtures::SEED, &client_limits(), READER_SUBJECT);
    fixtures::adopt_copy_ways(&mut front, &[CHECK]);
    let repository = fixtures::landing_way_files()[0].0;
    front.engine.forge.as_mut().expect("copy's forge").push_branch_with_file(
        repository,
        BRANCH,
        b"trees.txt",
        b"One new tree.\n",
    );
    let (change, chat) = fixtures::handed_change(&mut front, BRANCH, CHANGE);
    let row = front.engine.task(change).expect("accepted change is live");
    let title = row.spec.words.split(|byte| *byte == b'\n').next().expect("task title").to_vec();
    let address = Address::Home { project: FIRST };
    let mut world =
        World::new(Settings { seed: fixtures::SEED, words: fixtures::decision_words(), ..Settings::default() }, front);
    // Folded Dashboard work needs no task-document read. The fixture consumes
    // this sentinel on any such request.
    world.front().task_read_ends.push_back(c::ReadNone::Busy);
    let owner = world.client_with(fixtures::PARTY, address.clone(), client_limits(), browser);
    dismiss_to_begin(&mut world, owner, FIRST);
    open_dashboard(&mut world, owner, FIRST);
    let suffix = " · from your chat “Hand over the checked change”";
    let hint = [title.as_slice(), suffix.as_bytes()].concat();
    assert_accepted_root(&mut world, owner, change, chat, &title, &hint, Some(b"Hand over the checked change"));

    let reader = ClientId(1);
    world.front().bind_dismissal_person(reader, READER, READER_SUBJECT);
    assert_eq!(world.client_with(READER, address, client_limits(), browser), reader);
    dismiss_to_begin(&mut world, reader, FIRST);
    open_dashboard(&mut world, reader, FIRST);
    assert_accepted_root(&mut world, reader, change, chat, &title, &title, None);
    assert_eq!(world.front().task_read_ends.pop_front(), Some(c::ReadNone::Busy));
    assert_eq!(world.front().note_reads, 0);

    let front = world.front();
    let row = front.engine.store.change(change).expect("accepted change's forge row");
    let number = row.pull.expect("accepted change opened a pull request");
    let stand = front.engine.forge.as_mut().expect("copy's forge");
    let api::Answer::Item { item: pull, .. } =
        stand.read(row.repository, api::Read::Item { number, after: 0, since: Time::ZERO })
    else {
        panic!("accepted change's pull request");
    };
    assert_eq!(pull.kind, api::Kind::Pull);
    assert_eq!((title.as_slice(), pull.title.as_ref()), (CHANGE, CHANGE), "both titles come from the offer");
}

fn assert_accepted_root(
    world: &mut ClientWorld,
    person: ClientId,
    change: u64,
    chat: u64,
    title: &[u8],
    hint: &[u8],
    source: Option<&[u8]>,
) {
    run(world, person, vec![see(Find::exactly_named(Role::Region, "In flight · 1".as_bytes()))]);
    let (_, head) = root_head(world, person);
    let row = head.rows.iter().find(|row| row.chip.task == change).expect("change's own root line");
    assert_eq!(row.work, change);
    let part = temper_client_domain::parts::work(row).expect("the change's Work part");
    assert_eq!(part.source_chat.as_deref(), source);
    let root = world.root(person).person();
    let flight = temper_client_domain::pages::work::flight(root, FIRST).expect("Work projection");
    let [piece] = flight.pieces.as_slice() else { panic!("one piece, got {flight:?}") };
    assert_eq!((piece.task, piece.title.as_ref()), (change, title));
    assert_ne!(piece.task, chat);
    let links: Vec<_> = world
        .tree(person)
        .nodes()
        .iter()
        .filter(|node| {
            node.role == Role::Link && node.styles.as_slice().contains(&temper_client_view::look::FLIGHT_LINK)
        })
        .collect();
    let [link] = links.as_slice() else { panic!("one Work root link, got {links:?}") };
    assert_eq!(link.name.as_deref(), Some(temper_client_view::shared::row_title(title).as_ref()));
    assert_eq!(link.hint.as_deref(), Some(hint));
}

fn changes_handle(world: &ClientWorld, person: ClientId) -> Handle {
    documents(world, person)
        .find_map(|(handle, value)| {
            let Latest::Family(record) = value else { return None };
            temper_client_domain::forge::changes::panel(record, client_limits().forge).map(|_| handle)
        })
        .expect("the project's changes watch")
}

fn first_project(world: &mut ClientWorld, person: ClientId) {
    run(
        world,
        person,
        vec![
            see(Find::exactly_named(Role::Region, "In flight · 2".as_bytes())),
            gone(filter(b"All")),
            gone(filter(b"Drafts")),
            gone(filter(b"Goals")),
            gone(filter(b"Changes")),
            gone(filter(b"Chats")),
            see(Find::named(Role::Link, FIRST_GOAL)),
            gone(Find::text(FIRST_CHAT)),
            gone(Find::text(b"draft-for-project-1")),
            gone(Find::text(SECOND_GOAL)),
            gone(Find::text(SECOND_CHAT)),
            gone(Find::text(b"draft-for-project-2")),
        ],
    );
    let (_, roots) = root_head(world, person);
    let change = roots
        .rows
        .iter()
        .find(|row| row.recipes.as_ref().is_some_and(|recipes| recipes.name.as_ref() == b"change"))
        .expect("the accepted change is a root, not its chat");
    let title = temper_client_view::shared::row_title(change.chip.title.bytes());
    run(world, person, vec![see(Find::named(Role::Link, &title))]);

    // Decode the link without opening the task or releasing Dashboard's watches.
    let mut view = make_view(&client_limits(), temper_client_view::words::Shell::Terminal);
    temper_client_view::build(&mut view, world.root(person).person(), fixtures::NOW, &mut Queue::uncapped());
    let link = view
        .tree()
        .nodes()
        .iter()
        .find(|node| {
            node.role == Role::Link
                && node.name.as_deref() == Some(title.as_ref())
                && node.styles.as_slice().contains(&temper_client_view::look::FLIGHT_LINK)
        })
        .expect("Work link named for the change's root row");
    let event = temper_client_view::event(&view, link.id, skein_ui::Act::Press);
    let Some(Event::Act { action: Action::Pages(Act::Go { address }) }) = event else {
        panic!("Work root link must navigate, got {event:?}");
    };
    assert_eq!(address, Address::Task { task: change.chip.task });
}

#[test]
fn work_releases_its_roots_on_other_filters_and_switches_projects() {
    let mut world = world();
    world.front().next_client_limits(client_limits());
    // The sign-off wait does not prevent the shared Chats route from opening.
    let chats = Address::Chats { filter: ChatsFilter::All };
    let person = world.client_with(fixtures::PARTY, chats.clone(), client_limits(), client);
    run(
        &mut world,
        person,
        vec![see(Find::text("project-1 · chats".as_bytes())), see(Find::named(Role::Link, b"+ New chat"))],
    );
    assert_eq!(world.root(person).person().pages().address(), &chats);
    open_dashboard(&mut world, person, FIRST);
    first_project(&mut world, person);
    assert_eq!(world.front().note_reads, 0, "Work takes folded facts from row parts");
    let roots = root_head(&world, person).0;
    let changes = changes_handle(&world, person);
    world.go(person, Address::Goals { project: FIRST, filter: GoalsFilter::All });
    run(&mut world, person, vec![see(Find::text(FIRST_GOAL)), gone(Find::text(FIRST_CHAT))]);
    assert!(world.root(person).person().client().document(roots).is_none());
    assert_eq!(changes_handle(&world, person), changes);
    open_dashboard(&mut world, person, FIRST);
    first_project(&mut world, person);
    assert_ne!(root_head(&world, person).0, roots);
    assert_eq!(changes_handle(&world, person), changes);
    let first_handles = [root_head(&world, person).0, changes_handle(&world, person)];
    run(
        &mut world,
        person,
        vec![
            Step::Press { find: Find::exactly_named(Role::Button, b"Harbour") },
            see(Find::exactly_named(Role::Disclosure, b"Harbour")),
        ],
    );
    let root = world.root(person).person();
    assert_eq!(root.pages().address(), &Address::Home { project: SECOND });
    for handle in first_handles {
        assert!(root.client().document(handle).is_none(), "first project's read released: {handle:?}");
    }
    // The switcher opens regular Home. Clear Harbour's setup before exercising its Dashboard.
    dismiss_to_begin(&mut world, person, SECOND);
    open_dashboard(&mut world, person, SECOND);
    run(
        &mut world,
        person,
        vec![
            see(Find::exactly_named(Role::Region, "In flight · 1".as_bytes())),
            see(Find::named(Role::Link, SECOND_GOAL)),
            gone(Find::text(SECOND_CHAT)),
            gone(Find::text(b"draft-for-project-2")),
            gone(filter(b"Drafts")),
            gone(Find::text(FIRST_GOAL)),
            gone(Find::text(FIRST_CHAT)),
            gone(Find::text(CHANGE)),
            gone(Find::text(b"draft-for-project-1")),
        ],
    );
    assert!(
        world.tree(person).nodes().iter().any(|node| {
            node.role == Role::Button
                && node.name.as_deref() == Some(b"Harbour")
                && node.states.as_slice().contains(&State::Pressed)
        }),
        "switcher names the second project as open"
    );
}

const LIVE_WINDOW: u32 = 8;
const TENTH: &[u8] = b"Plan the last stretch";

fn cut_limits() -> temper_client_domain::Limits {
    let mut limits = client_limits();
    limits.client.domain.rows = LIVE_WINDOW;
    limits
}
fn cut_client(seed: u64) -> (temper_client_world::app::Root, temper_client_world::app::View) {
    make_client(seed, &cut_limits(), temper_client_view::words::Shell::Browser)
}
fn goal_head(world: &ClientWorld, person: ClientId) -> (Handle, c::Tasks) {
    let root = world.root(person).person();
    let handle = root.pages().goals().expect("Goals reader").live;
    let Some(Latest::Jig(c::Delivery::Tasks(head))) = root.client().document(handle).and_then(|doc| doc.latest) else {
        panic!("the engine's live goal window")
    };
    (handle, head.as_ref().clone())
}
fn work_number(world: &ClientWorld, person: ClientId) -> Option<&[u8]> {
    super::dashboard::work_tile(world.tree(person))
        .iter()
        .find(|node| node.styles.as_slice().contains(&temper_client_view::look::HOME_TILE_NUMBER))
        .and_then(|node| node.name.as_deref())
}

fn assert_tenth_work_line(world: &ClientWorld, person: ClientId, state: &[u8]) {
    let nodes = world.tree(person).nodes();
    let (at, flight) = nodes
        .iter()
        .enumerate()
        .find(|(_, node)| node.role == Role::Region && node.name.as_deref() == Some("In flight · 10".as_bytes()))
        .expect("exact In flight section");
    let flight = &nodes[at..at + usize::try_from(flight.size).expect("section size")];
    assert!(
        flight.iter().enumerate().any(|(at, node)| {
            if !node.styles.as_slice().contains(&temper_client_view::look::FLIGHT_LINE) {
                return false;
            }
            let row = &flight[at..at + usize::try_from(node.size).expect("line size")];
            row.iter().any(|node| node.role == Role::Link && node.name.as_deref() == Some(TENTH))
                && row.iter().any(|node| {
                    node.styles.as_slice().contains(&temper_client_view::look::FLIGHT_STATE)
                        && node.text.iter().any(|run| run.text.as_ref() == state)
                })
        }),
        "In flight has the tenth goal's own {state:?} line"
    );
}

fn nine_live_goals() -> (Joint, u64) {
    let mut front = front(&cut_limits(), 12, 12, 10);
    fixtures::adopt_work_ways(&mut front, false);
    let first = fixtures::start_report_work(&mut front, FIRST, 70, b"Plan stretch 1", Some(20));
    for key in 71..78 {
        let title = format!("Plan stretch {}", key - 69);
        if key < 73 {
            // Along with the ninth, these live goals leave worker room for the
            // tenth and its delegate without taking any goals out of the list.
            fixtures::start_report_work_after(&mut front, FIRST, key, title.as_bytes(), Some(20), Box::new([first]));
        } else {
            fixtures::start_report_work(&mut front, FIRST, key, title.as_bytes(), Some(20));
        }
    }
    let ninth =
        fixtures::start_report_work_after(&mut front, FIRST, 78, b"Plan stretch 9", Some(20), Box::new([first]));
    (front, ninth)
}

#[test]
fn a_tenth_goal_beyond_the_head_updates_dashboard_and_work_without_reopening() {
    let (front, ninth) = nine_live_goals();
    let sign_in = front.engine.session();
    let mut world =
        World::new(Settings { seed: fixtures::SEED, words: fixtures::decision_words(), ..Settings::default() }, front);
    world.front().next_client_limits(cut_limits());
    let person = world.client_with(fixtures::PARTY, Address::Home { project: FIRST }, cut_limits(), cut_client);
    run(
        &mut world,
        person,
        vec![
            see(Find::exactly_named(Role::Button, b"Skip")),
            Step::Press { find: Find::exactly_named(Role::Button, b"Skip") },
        ],
    );
    open_dashboard(&mut world, person, FIRST);
    run(&mut world, person, vec![see(Find::exactly_named(Role::Region, "In flight · 9".as_bytes()))]);
    let root = world.root(person).person();
    let tiles = temper_client_domain::pages::home::dashboard::facts(root, FIRST, None);
    assert_eq!(work_number(&world, person), Some(b"9".as_slice()), "the Dashboard holds {:?}", tiles.work);
    let (handle, before) = root_head(&world, person);
    let changes = changes_handle(&world, person);
    assert!(before.more);
    assert_eq!(before.rows.len(), LIVE_WINDOW);
    assert!(before.live_tail.is_some());
    let priority = before.rows.get(0).expect("goal head").tracked;
    assert!(priority.is_some() && before.rows.iter().all(|row| row.tracked == priority));

    let tenth = fixtures::start_report_work(world.front(), FIRST, 79, TENTH, Some(20));
    let outcome = world.run(Until::Time(world.now().saturating_add(Duration::from_secs(3))));
    assert_eq!(outcome.verdict, Verdict::Passed, "{outcome:?}");
    let (after_handle, after) = root_head(&world, person);
    assert_eq!(after_handle, handle, "the open Dashboard keeps its watch");
    assert_eq!(after.rows.as_slice(), before.rows.as_slice());
    assert_eq!((after.more, after.ended_mark), (before.more, before.ended_mark));
    assert_eq!(
        work_number(&world, person),
        Some(b"10".as_slice()),
        "the unchanged head's live update reaches Dashboard"
    );
    assert_ne!(after.live_tail, before.live_tail);
    let root = world.root(person).person();
    let goals = root.pages().goals().expect("shared goals reader");
    let row = goals
        .live(root.client())
        .expect("whole live list")
        .iter()
        .find(|row| row.chip.task == tenth)
        .expect("new goal");
    assert_eq!(row.tracked, priority);
    assert_eq!(
        temper_client_domain::pages::goals::state(
            &row.chip,
            goals.needs_person(tenth),
            goals.report(tenth).is_some(),
            row.delegates_total
        ),
        temper_client_domain::pages::goals::State::Running,
        "the tenth goal is {:?}: {:?}",
        row.chip.details.phase,
        row.chip
            .details
            .details
            .hold
            .as_ref()
            .and_then(|hold| hold.words.as_ref())
            .map(|words| String::from_utf8_lossy(words.bytes()))
    );

    assert_tenth_work_line(&world, person, b"moving");
    assert_eq!(changes_handle(&world, person), changes);

    paused_delegate_reaches_the_line_and_tile(&mut world, person, sign_in, ninth, tenth, handle, changes);

    world.go(person, Address::Goals { project: FIRST, filter: GoalsFilter::Live });
    run(
        &mut world,
        person,
        vec![
            see(Find::exactly_named(Role::Link, "Goals · 10".as_bytes())),
            see(Find::exactly_named(Role::Button, b"Under way")),
            see(Find::exactly_named(Role::Heading { level: 2 }, b"10 goals, 10 under way.")),
            see(Find::named(Role::Link, TENTH)),
        ],
    );
    assert!(world.root(person).person().client().document(handle).is_none(), "Goals releases the Work root list");
    assert!(goal_head(&world, person).1.more);
}

fn paused_delegate_reaches_the_line_and_tile(
    world: &mut ClientWorld,
    person: ClientId,
    sign_in: u64,
    ninth: u64,
    tenth: u64,
    handle: Handle,
    changes: Handle,
) {
    // The ninth goal's phase class moves the tail and starts the walk. A child-only
    // hold on an omitted root does not invalidate it (jig/docs/design/client/domain/contract/watches.md, 1.2).
    let (_, before) = root_head(world, person);
    assert!(before.rows.iter().all(|row| row.chip.task != ninth && row.chip.task != tenth));
    let child = fixtures::delegate_report(world.front(), tenth);
    let stopped = ask_as(
        world.front(),
        sign_in,
        80,
        people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(FIRST),
            jig_domain_contract::ops::Op::Stop { task: child, reason: b"Pause the review".as_slice().into() },
        ),
    );
    let phase = world.front().engine.task(child).expect("the delegate is still live").phase.clone();
    assert!(matches!(phase, jig_domain_tasks::Phase::Held { .. }), "delegate {child}: {phase:?}; stop: {stopped:?}");
    release_ninth_dependency(world.front(), sign_in, ninth);
    let outcome = world.run(Until::Time(world.now().saturating_add(fixtures::WITHIN)));
    assert_eq!(outcome.verdict, Verdict::Passed, "{outcome:?}");
    let (observed, latest) = root_head(world, person);
    assert_eq!(before.rows.as_slice(), latest.rows.as_slice(), "the tail moves without moving the head");
    assert_ne!(before.live_tail, latest.live_tail, "the ninth goal is now working");
    assert_eq!(changes_handle(world, person), changes);
    let flight = temper_client_domain::pages::work::flight(world.root(person).person(), FIRST).expect("flight");
    let piece = flight.pieces.iter().find(|piece| piece.task == tenth).expect("tenth piece");
    assert_eq!(piece.state, temper_client_domain::pages::work::WorkState::Paused, "{piece:?}");
    assert_tenth_work_line(world, person, b"paused");
    assert_eq!(observed, handle);
    assert_eq!(work_number(world, person), Some(b"10".as_slice()));
    let tiles = temper_client_domain::pages::home::dashboard::facts(world.root(person).person(), FIRST, None);
    assert!(
        tiles
            .work
            .expect("Work tile fits")
            .expect("Work tile is ready")
            .rows
            .iter()
            .any(|row| row.state == temper_client_domain::pages::work::WorkState::Paused && row.count == 1)
    );
}

fn release_ninth_dependency(front: &mut Joint, sign_in: u64, ninth: u64) {
    use jig_domain_contract::ops::{Amending, Op};
    use jig_domain_tasks::Phase;
    let row = front.engine.task(ninth).expect("the ninth goal is live");
    assert_eq!(row.phase, Phase::Waiting);
    let revision = row.revisions.spec;
    let outcome = ask_as(
        front,
        sign_in,
        81,
        people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(FIRST),
            Op::Amend {
                task: ninth,
                revision,
                change: Amending::People {
                    amendment: Box::new(people::Amendment {
                        cadence: None,
                        dependencies: Some(Box::new([])),
                        reason: b"Plan the ninth stretch on its own".as_slice().into(),
                        name: None,
                        tracked: None,
                        addressed: None,
                        instructions: None,
                        spec: None,
                        wake: None,
                        authority: None,
                        llm: None,
                    }),
                    release: None,
                },
            },
        ),
    );
    assert!(matches!(outcome, people::Outcome::Amended { .. }), "{outcome:?}");
    assert!(matches!(front.engine.task(ninth).expect("the ninth goal remains live").phase, Phase::Active(_)));
}

#[test]
fn a_stock_change_opens_its_two_ended_recipes_while_the_change_is_live() {
    use temper_engine_domain_forge::change_way::way_gate_number;
    const STOCK_SHARING: &[u8] =
        b"Way gate `review` also judges the implicit stock review under the deployment's reviewer.";
    let mut front = Joint::with_stock_change_work(fixtures::SEED, &fixtures::domain_limits());
    let (change, writer) = fixtures::produced_stock_change(&mut front);
    front.engine.settle();
    let floor = fixtures::running_review(&front, change, fixtures::DEPLOYMENT_REVIEW_GATE);
    assert!(
        skein_lib::bytes::find(&floor.spec.words, b"also judges way gate `").is_none()
            && skein_lib::bytes::find(&floor.spec.words, b"also judges the implicit stock review").is_none(),
        "the deployment gate does not share the named review"
    );
    let floor = floor.number;

    let mut world =
        World::new(Settings { seed: fixtures::SEED, words: fixtures::decision_words(), ..Settings::default() }, front);
    let person = world.client_with(fixtures::PARTY, Address::Home { project: FIRST }, client_limits(), browser);
    dismiss_to_begin(&mut world, person, FIRST);
    open_dashboard(&mut world, person, FIRST);
    run(&mut world, person, vec![see(Find::exactly_named(Role::Region, "In flight · 1".as_bytes()))]);
    super::change_page::finish_review(&mut world, floor);
    run(&mut world, person, vec![]);

    let review = fixtures::running_review(world.front(), change, way_gate_number(0));
    assert!(review.recipe.is_none(), "this is not a Jig recipe edge");
    assert!(skein_lib::bytes::find(&review.spec.words, STOCK_SHARING).is_some(), "the named review covers stock");
    let review = review.number;
    super::change_page::finish_review(&mut world, review);
    run(&mut world, person, vec![]);

    let engine = &world.front().engine;
    assert!(engine.task(change).is_some(), "a person has not approved the landing");
    let panel = engine
        .root
        .forge()
        .panel(change, people::ApplicationScope::Project(FIRST), engine.env.wall, &engine.env.limits.forge)
        .expect("the live change's panel");
    assert!(
        panel.approvals.iter().any(|approval| approval.remaining.is_some_and(|remaining| remaining > 0)),
        "landing still needs a person"
    );
    for child in [writer, floor, review] {
        assert!(world.front().engine.task(child).is_none(), "child {child} ended");
    }
    let flight = work::flight(world.root(person).person(), FIRST).expect("Work settled");
    let [piece] = flight.pieces.as_slice() else { panic!("expected one live piece: {flight:?}") };
    assert_eq!((piece.task, piece.way.as_ref()), (change, b"change".as_slice()));
    assert!(piece.progress.is_none(), "a change's jobs do not count as parts");
    assert!(piece.has_direct_tasks, "the ended jobs can still be opened");

    let tag = world
        .tree(person)
        .nodes()
        .iter()
        .find(|node| {
            node.role == Role::Button
                && node.name.as_deref() == Some(b"change")
                && node.styles.as_slice().contains(&temper_client_view::look::FLIGHT_TAG)
        })
        .expect("the change's tag on Dashboard");
    assert!(tag.states.as_slice().contains(&State::Collapsed));
    world.act(person, tag.id, skein_ui::Act::Press);
    run(&mut world, person, vec![]);
    let root = world.root(person).person();
    let opened = root.pages().work_direct_tasks(change).expect("opened change").rows(root);
    let names = opened.as_slice().iter().map(|row| (row.task, row.recipe.as_deref())).collect::<Vec<_>>();
    assert_eq!(names, [(writer, Some(b"build".as_slice())), (floor, None), (review, Some(b"review".as_slice()))]);
    assert!(opened.iter().all(|row| row.state == work::DirectTaskState::Done), "all jobs finished: {opened:?}");
}

const HISTORY_GOAL: &[u8] = b"Count the orchard trees";
const HISTORY_MILESTONE: &[u8] = b"Plan the spring work";
const HISTORY_STOCK: &[u8] = b"Arrange the planting beds";
const HISTORY_CUSTOM: &[u8] = b"Replace the garden sign";
const HISTORY_CHAT: &[u8] = b"Should we grow carrots?";
const CUSTOM_WAY: &[u8] = b"tidy";

// The stand's adopted acme/shop home (fixtures::adopt_client_ways).
const HISTORY_REPOSITORY: u32 = 7;

fn history_way_files() -> [(u32, &'static [u8], &'static [u8]); 4] {
    const GOAL: &[u8] = br"headline = 'Goal'
start = 'count'
[tasks.count]
executor = { agent = 'scripted' }
contract = 'report'
tracked = true
";
    const MILESTONE: &[u8] = br"headline = 'Milestone'
start = 'gather'
[tasks.gather]
executor = 'gathering'
gathers = 'goal'
[tasks.goal]
executor = { agent = 'scripted' }
contract = 'report'
tracked = true
";
    const TIDY: &[u8] = br"headline = 'Tidy'
start = 'revise'
[tasks.revise]
executor = 'change'
producer = 'write'
gates = []
[tasks.write]
executor = { agent = 'scripted' }
contract = 'change'
";
    [
        (HISTORY_REPOSITORY, b".temper/ways/goal.toml", GOAL),
        (HISTORY_REPOSITORY, b".temper/ways/milestone.toml", MILESTONE),
        (HISTORY_REPOSITORY, b".temper/ways/tidy.toml", TIDY),
        (
            HISTORY_REPOSITORY,
            b".temper/charters/scripted.md",
            b"+++\nsettings = 'implementer'\n+++\nWork on this task.\n",
        ),
    ]
}

fn offer_history_ways(front: &mut Joint) {
    use skein_forge::api;
    use temper_engine_domain_forge as forge;
    const CATALOG: &[u8] = br"offer = ['goal', 'milestone', 'tidy']
[chat]
executor = { agent = 'scripted' }
contract = 'report'
conversation = true
holds = ['copy']
";
    let stand = front.engine.forge.as_mut().expect("adopted home stand");
    let commit = stand.advance_file(HISTORY_REPOSITORY, b"main", b".temper/ways.toml", CATALOG);
    let repository = api::Repository { forge: fixtures::FORGE, repository: HISTORY_REPOSITORY };
    front.engine.send(engine::Event::Forge(Box::new(forge::Event::Hint {
        hint: api::Hint { repository, change: api::Change::Branch(b"main".as_slice().into()), key: None },
    })));
    front.engine.settle();
    let at = front.engine.env.now.saturating_add(front.engine.env.limits.forge.client.hinted);
    front.engine.fire_at(Duration::from_nanos(at.as_nanos()));
    front.engine.settle();
    let revision = front.engine.root.project_temper_revision(FIRST).expect("updated way files read from the home");
    assert_eq!(revision.commit, Some(commit));
    assert!(revision.method, "adopted ways: {revision:?}");
}

fn history_start(front: &mut Joint, key: u8, way: &[u8], title: &[u8], after: Option<u64>) -> u64 {
    let mut start = temper_engine_domain_world::starting::call(Some(way));
    start.words = title.into();
    if let Some(after) = after {
        start.after = Box::new([after]);
    }
    front.engine.start_work(key, start)
}

fn end_history_work(front: &mut Joint, key: u8, task: u64) {
    use jig_domain_contract::ops::Op;
    use jig_domain_tasks as tasks;
    let next = front.engine.env.now.saturating_add(Duration::from_secs(1));
    front.engine.advance_to(next);
    let outcome = ask(
        front,
        key,
        people::PartyIntent::one(
            people::ApplicationScope::Project(FIRST),
            Op::Cancel { task, reason: b"Answer the history index".as_slice().into(), grace: None },
        ),
    );
    assert!(matches!(outcome, people::Outcome::Cancelled { .. }), "{outcome:?}");
    if let Some(row) = front.engine.task(task)
        && row.run().is_some()
    {
        let attempt = row.attempt;
        let spent = row.run_spent();
        front.engine.answer(fixtures::QUESTION_WORKER, task, attempt, spent, tasks::End::Parked, engine::Parts::none());
        front.engine.settle();
    }
}

#[test]
fn work_reads_the_real_index_in_newest_ended_order() {
    const PROJECT_TASKS: u32 = 5; // Two roots or a change with its own delegates.
    let mut front = configured_front(&client_limits(), TASKS, PROJECT_TASKS, SLOTS, b"implementer");
    fixtures::adopt_stock_ways(&mut front, &history_way_files());
    let chat = raw_chat(&mut front, FIRST, 79, HISTORY_CHAT);
    let stock = history_start(&mut front, 75, b"change", HISTORY_STOCK, Some(chat));
    offer_history_ways(&mut front);
    let goal = history_start(&mut front, 71, b"goal", HISTORY_GOAL, Some(chat));
    let milestone = history_start(&mut front, 72, b"milestone", HISTORY_MILESTONE, None);
    // End the later-started milestone first, so task order is not end order.
    end_history_work(&mut front, 73, milestone);
    end_history_work(&mut front, 74, goal);
    end_history_work(&mut front, 76, stock);
    let custom = history_start(&mut front, 77, CUSTOM_WAY, HISTORY_CUSTOM, Some(chat));
    end_history_work(&mut front, 78, custom);
    end_history_work(&mut front, 80, chat);

    let mut world =
        World::new(Settings { seed: fixtures::SEED, words: fixtures::decision_words(), ..Settings::default() }, front);
    let person = world.client_with(fixtures::PARTY, Address::WorkOverview { project: FIRST }, client_limits(), browser);
    run(&mut world, person, vec![see(Find::exactly_named(Role::Region, b"Ended"))]);
    let history = work::history(world.root(person).person(), FIRST).expect("settled indexed history");
    let indexed = history
        .pieces
        .as_slice()
        .iter()
        .map(|row| (row.task, row.way.as_deref(), row.title.as_ref()))
        .collect::<Vec<_>>();
    assert_eq!(
        indexed,
        [
            (custom, Some(CUSTOM_WAY), HISTORY_CUSTOM),
            (stock, Some(b"change".as_slice()), HISTORY_STOCK),
            (goal, Some(b"goal".as_slice()), HISTORY_GOAL),
            (milestone, Some(b"milestone".as_slice()), HISTORY_MILESTONE),
        ]
    );
    assert!(history.pieces.as_slice().windows(2).all(|pair| pair[0].ended_at > pair[1].ended_at));
    assert!(history.pieces.as_slice().iter().all(|row| row.task != chat));
}
