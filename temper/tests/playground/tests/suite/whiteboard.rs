//! The first arrival snapshot and the person's ordinary project reads (temper/docs/design/playground.md, 9).
use super::{BOUND, SEED};
use jig_domain_core::{
    people::ApplicationScope,
    tasks::{EndedBy, Party},
    test_access,
};
use skein_fake_forge_domain::api;
use skein_fake_person::{Face, Find, Found, Person, Step, Target, TreeFace};
use skein_lib::Wall;
use skein_ui::{Act, Role};
use skein_ui_web::{bridge, log};
use temper_client_domain::{
    Action, Address, ChatsFilter, Event,
    address::{Filter, InboxDetail, NeedKey, TaskNeed},
    pages::{self, needs},
};
use temper_client_walk_world::web::{Page, Walked};
use temper_engine_domain::Domain;
use temper_engine_domain_forge::PlaygroundState;
use temper_engine_domain_forge_change::State;
use temper_playground::{
    machine::Machine,
    programs::{self, Process},
    stories::WHITEBOARD,
    story,
};

#[path = "whiteboard_timing.rs"]
mod timing;
#[path = "whiteboard_tours.rs"]
pub(super) mod tours;

type World<H> = skein_sim_world::World<Process<H>, Machine>;
const OWNER: u64 = 1;
const REPOSITORY: &[u8] = b"playground/whiteboard";
const CURSOR: &[u8] = b"Fix cursor jitter at high zoom";
const TRANSLATIONS: &[u8] = b"Add Japanese translations";
const OFFLINE: &[u8] = b"Offline mode";
const CONFLICT: &[u8] = b"Merge edits made offline on reconnect";
const DEPENDENT: &[u8] = b"Show who's offline";
const QUESTION: &[u8] = b"Two people moved the same shape while offline: keep the last move, or keep both and flag it?";
const CARD_QUESTION: &[u8] = b"Which policy should we use for conflicting offline moves?";
const LAST: &[u8] = b"Keep the last move";
const BOTH: &[u8] = b"Keep both and flag it";
const BRIEF: &[u8] = b"7 landed today, Offline mode is three fifths done, and one question waits for you.";
const LANDED: &[&[u8]] = &[
    b"Bump dependencies",
    b"Export a board as SVG",
    b"Keep boards in the browser's storage",
    b"Queue edits while offline",
    b"Reconnect with backoff",
    b"Show who's viewing a board",
    b"Undo across reconnects",
];
const CHATS: &[&[u8]] = &[TRANSLATIONS, b"Bump dependencies", b"Plan offline mode"];

pub(super) fn worker() -> Page<()> {
    Page::worker(bridge::Start { story: WHITEBOARD.name.as_bytes().into(), seed: SEED, start: Wall::EPOCH })
        .expect("the shipped worker resolves Whiteboard")
}

fn live_engine<H: programs::Harness>(world: &World<H>) -> Option<&Domain> {
    let Process::Service(service) = world.processes().first()? else { return None };
    service.service.engine_domain()
}

fn engine<H: programs::Harness>(world: &World<H>) -> &Domain {
    live_engine(world).expect("running engine")
}

fn welcome<H: programs::Harness>(page: &mut Page<H>) -> skein_ui::NodeId {
    let node = page
        .wait(&Find::exactly_named(Role::Button, b"Try the playground"), Some(&Act::Press), BOUND)
        .expect("signed-in welcome");
    assert_eq!(page.address().as_ref(), b"/welcome");
    node
}

pub(super) fn arrive(page: &mut Page<()>) {
    let try_it = welcome(page);
    let address = page.address();
    page.act(try_it, Act::Press).expect("try the playground");
    assert!(page.host().playground_start_pending(), "the press sends StartPlayground");
    assert_eq!(page.address(), address, "the press keeps the welcome address");
    read_start(page);
    read_home(page);
    assert!(!page.host().playground_start_pending(), "Home follows the running read after the restart");
}

fn read_start(page: &mut Page<()>) {
    let starting = Find::exactly_named(Role::Button, "Starting the playground…".as_bytes())
        .within(Box::new([Target::ExactRole { role: Role::Region, name: b"Try the playground".as_slice().into() }]));
    let button = page.wait(&starting, None, BOUND).expect("the welcome card shows the playground starting");
    let address = page.address();
    assert!(matches!(address.as_ref(), b"/welcome" | b"/welcome?at=welcome"), "starting at {address:?}");
    let tree = page.tree();
    assert!(tree.disabled(button), "the starting button is disabled");
    assert!(tree.find(button).expect("the starting button").states.as_slice().contains(&skein_ui::State::Busy));
}

fn main_pieces(engine: &Domain) -> Vec<&[u8]> {
    let home = engine.project_home(project(engine)).expect("Whiteboard has a home");
    let main =
        engine.forge().landing_log(home.provider).and_then(|log| log.recent_main.as_ref()).expect("main landings");
    assert_eq!(main.branch.as_ref(), b"main");
    let mut titles: Vec<_> = main
        .changes
        .iter()
        .map(|row| engine.forge().change(row.task).map_or(row.title.as_ref(), |change| change.title.as_ref()))
        .collect();
    titles.sort_unstable();
    titles
}

fn project(engine: &Domain) -> u32 {
    engine.playground().and_then(|row| row.project).expect("Whiteboard's project")
}

fn task(engine: &Domain, title: &[u8]) -> u64 {
    find_task(engine, title).unwrap_or_else(|| panic!("live task {}", String::from_utf8_lossy(title)))
}

fn find_task(engine: &Domain, title: &[u8]) -> Option<u64> {
    let tasks = &test_access::core(engine.test_engine()).tasks;
    let project = project(engine);
    let mut named = tasks.view_tasks().into_vec().into_iter().filter(|row| row.project == project).filter(|row| {
        tasks.task(row.number).expect("live task").spec.words.split(|&byte| byte == b'\n').next() == Some(title)
    });
    let number = named.next()?.number;
    assert!(named.next().is_none(), "one live task with that title");
    Some(number)
}

pub(crate) struct Arrived {
    project: u32,
    conflict: u64,
    card: u64,
    dependent: u64,
}

pub(crate) fn assert_arrival<H: programs::Harness>(world: &World<H>) -> Arrived {
    let engine = engine(world);
    let forge = engine.forge();
    assert!(engine.playground().is_some_and(|row| row.state == PlaygroundState::Running), "arrival is running");
    let project = project(engine);
    let home = engine.project_home(project).expect("adopted home");
    assert_eq!(
        (home.owner.as_ref(), home.name.as_ref(), home.landing.as_ref()),
        (b"playground".as_slice(), b"whiteboard".as_slice(), b"main".as_slice())
    );
    assert_eq!(main_pieces(engine), LANDED);
    assert_eq!(forge.project_landing_totals(project).1, 7);
    assert_eq!(forge.project_triager(project), None);
    let tasks = &test_access::core(engine.test_engine()).tasks;
    assert!(
        tasks
            .view_tasks()
            .into_vec()
            .iter()
            .filter(|row| row.project == project)
            .all(|row| { tasks.task(row.number).expect("live task").flags.ended_by != EndedBy::Standing })
    );
    let limits = &story::parameters(world).deployment.limits.forge;
    for title in [CURSOR, TRANSLATIONS] {
        let (number, change) = forge
            .changes()
            .find(|(_, row)| row.repository == home.provider && row.title.as_ref() == title)
            .expect("named change in this arrival");
        assert_eq!((change.repository, change.base.as_ref()), (home.provider, b"main".as_slice()));
        let State::Checking { head } = change.change.state else { panic!("{title:?} is checking its head") };
        let panel =
            forge.panel(*number, ApplicationScope::Project(project), world.wall(), limits).expect("its change panel");
        assert!(panel.ci_required && panel.hold.is_none());
        // The live panel re-reads CI after opening. The peer already serves
        // each laid head, even before that read populates its panel cache.
        let fake = story::parameters(world).forge;
        let fake = fake.forge.borrow();
        let commit = skein_fake_forge_domain::commit_count(&head).expect("laid fake head");
        let api::Answer::Checks(checks) =
            fake.domain.inspect(&fake.config, REPOSITORY, &api::Read::Checks { commit }).expect("checks at laid head")
        else {
            panic!("checks reply")
        };
        assert!(checks.iter().any(|check| check.status.state == api::Check::Pending));
        if title == CURSOR {
            assert_eq!(forge.procedure_context(*number).expect("cursor's requester").requester, Party::Person(OWNER));
        }
    }
    let milestone = task(engine, OFFLINE);
    assert!(forge.milestone(milestone).expect("offline milestone").ended.is_none());
    let (conflict, dependent) = (task(engine, CONFLICT), task(engine, DEPENDENT));
    assert_eq!(tasks.task(conflict).expect("asking goal").requester, Party::Task(milestone));
    let card = task(engine, CARD_QUESTION);
    let offline_chat = task(engine, b"Plan offline mode");
    let card_row = tasks.task(card).expect("chat's card");
    assert_eq!(card_row.requester, Party::Task(offline_chat));
    let [credit] = tasks.task(conflict).expect("asking goal").questions.as_ref() else {
        panic!("one conflict question")
    };
    assert_eq!(credit.answerer, Party::Task(offline_chat));
    assert_eq!(card_row.card, Some(jig_domain_core::tasks::CardLink { asker: conflict, question: credit.number }));
    let waiting = tasks.task(dependent).expect("dependent goal");
    assert_eq!(waiting.requester, Party::Task(milestone));
    assert_eq!(waiting.waiting_on.as_ref(), [conflict]);
    assert_eq!(
        forge.person_brief(OWNER, project).and_then(|row| row.brief.as_ref()).expect("saved brief").points.as_ref(),
        &[Box::from(BRIEF)]
    );
    Arrived { project, conflict, card, dependent }
}

fn go(page: &mut Page<()>, address: Address) {
    let mut person = Person::new(Box::new([Step::Go { address }]));
    assert_eq!(page.walk(&mut person, BOUND), Walked::Done);
}

fn see(page: &mut Page<()>, text: &[u8]) {
    page.wait(&Find::text(text), None, BOUND)
        .unwrap_or_else(|why| panic!("{}: {why:?}", String::from_utf8_lossy(text)));
}

fn press(page: &mut Page<()>, role: Role, name: &[u8]) {
    let target = page
        .wait(&Find::exactly_named(role, name), Some(&Act::Press), BOUND)
        .unwrap_or_else(|why| panic!("{}: {why:?}", String::from_utf8_lossy(name)));
    page.act(target, Act::Press).expect("press the visible control");
}

pub(super) fn read_home(page: &mut Page<()>) {
    page.wait(&Find::exactly_named(Role::Dialog, b"This is the playground"), None, BOUND)
        .expect("the welcome action opens the guide");
    see(page, b"Landed, last 24 h");
    assert_eq!(TreeFace::new(page.tree()).find(&Find::text(BRIEF)), Found::Absent);
    for name in [b"Brief".as_slice(), b"Dashboard"] {
        assert_eq!(TreeFace::new(page.tree()).find(&Find::exactly_named(Role::Button, name)), Found::Absent);
    }
    // The native page draws the host's route without following browser history.
    assert!(
        page.tree().nodes().iter().any(|row| row.role == Role::Link
            && row.name.as_deref() == Some(b"Home")
            && row.states.as_slice().contains(&skein_ui::State::Current)),
        "the welcome action selects project Home before a manual navigation"
    );
    assert_eq!(TreeFace::new(page.tree()).find(&Find::text(b"To begin")), Found::Absent);
    see(page, REPOSITORY);
}

pub(super) fn read_arrival(page: &mut Page<()>, arrival: &Arrived) {
    see(page, "In flight · 3".as_bytes());
    for title in [OFFLINE, CURSOR] {
        see(page, title);
    }
    see(page, b"3 / 5");
    // Dashboard groups those individual landings by piece and labels copy transfers by provenance.
    see(page, b"Landed, last 24 h");
    see(page, b"Export a board as SVG");
    let mut face = TreeFace::new(page.tree());
    for link in [b"Team".as_slice(), b"Team for whiteboard"] {
        assert_eq!(face.find(&Find::exactly_named(Role::Link, link)), Found::Absent);
    }

    go(page, Address::Chats { filter: ChatsFilter::All });
    let live = b"Live chats";
    for title in CHATS {
        let link = Find::exactly_named(Role::Link, title)
            .within(Box::new([Target::ExactRole { role: Role::List, name: live.as_slice().into() }]));
        page.wait(&link, Some(&Act::Press), BOUND)
            .unwrap_or_else(|why| panic!("{}: {why:?}", String::from_utf8_lossy(title)));
    }
    let nodes = page.tree().nodes();
    let (index, list) = nodes
        .iter()
        .enumerate()
        .find(|(_, node)| node.role == Role::List && node.name.as_deref() == Some(live))
        .expect("live chat list");
    assert!(!nodes.iter().any(|node| node.role == Role::List && node.name.as_deref() == Some(b"Closed chats")));
    assert_eq!(
        nodes[index..index + skein_lib::usize_of(list.size)].iter().filter(|node| node.role == Role::Item).count(),
        CHATS.len()
    );

    open_arrival_card(page, arrival.project, arrival.card);
    see(page, QUESTION);
    for choice in [LAST, BOTH] {
        page.wait(&Find::exactly_named(Role::Button, choice), Some(&Act::Press), BOUND).unwrap_or_else(|why| {
            panic!(
                "card choice: {why:?} at {:?}: {:?}",
                page.address(),
                page.tree()
                    .nodes()
                    .iter()
                    .filter_map(|row| row.name.as_deref().map(String::from_utf8_lossy))
                    .collect::<Vec<_>>()
            )
        });
    }
}

fn open_arrival_card(page: &mut Page<()>, project: u32, card: u64) {
    let filter = Filter { project: Some(project), ..Filter::ALL };
    go(page, Address::Inbox { filter });
    let link = page.wait(&Find::exactly_named(Role::Link, CARD_QUESTION), Some(&Act::Press), BOUND).expect("card link");
    let detail = InboxDetail::Need(NeedKey::Task { task: card, at: Some(TaskNeed::PersonTask) });
    assert!(matches!(page.host().event_of(link, Act::Press), Some(Event::Act {
        action: Action::Pages(pages::Act::Go { address })
    }) if address == Address::InboxDetail { filter, detail }));
    page.act(link, Act::Press).expect("open the card's page");
}

pub(super) fn choose(page: &mut Page<()>, arrival: &Arrived) {
    open_arrival_card(page, arrival.project, arrival.card);
    let choice =
        page.wait(&Find::exactly_named(Role::Button, LAST), Some(&Act::Press), BOUND).expect("Keep the last move");
    assert!(matches!(page.host().event_of(choice, Act::Press), Some(Event::Act {
        action: Action::Pages(pages::Act::Needs(needs::Act::Choose { object, words }))
    }) if object == jig_client::contract::ObjectKey::PersonTask(arrival.card) && words.as_ref() == LAST));
    page.act(choice, Act::Press).expect("answer the card");
    page.until(page.now().saturating_add(BOUND), |page| {
        let engine = engine(page.world());
        let tasks = &test_access::core(engine.test_engine()).tasks;
        let landed = main_pieces(engine);
        let unblocked =
            tasks.task(arrival.dependent).is_some_and(|row| row.waiting_on.is_empty()) || landed.contains(&DEPENDENT);
        Ok((unblocked && landed.contains(&CONFLICT)).then_some(()))
    })
    .unwrap_or_else(|why| {
        panic!("the asking goal T{} must land and release T{}: {why:?}", arrival.conflict, arrival.dependent)
    });
}

#[test]
fn start_over_lays_again_on_the_same_disk() {
    let mut page = worker();
    arrive(&mut page);
    let first = assert_arrival(page.world());
    let parameters = story::parameters(page.world());
    let previous_branch = b"previous-playground";
    {
        let mut forge = parameters.forge.forge.borrow_mut();
        let head = forge.domain.branch(REPOSITORY, b"main").expect("first arrival's main");
        skein_fake_forge_domain::lay::branch(&mut forge.domain, REPOSITORY, previous_branch, head)
            .expect("a branch present only in the first playground");
    }
    let dashboard_piece = b"Export a board as SVG";
    see(&mut page, dashboard_piece);
    let restart = Find::exactly_named(Role::Button, b"Start over").within(Box::new([Target::ExactRole {
        role: Role::Dialog,
        name: b"This is the playground".as_slice().into(),
    }]));
    let restart = page.wait(&restart, Some(&Act::Press), BOUND).expect("Start over in the arrival guide");
    page.act(restart, Act::Press).expect("start over from the guide");
    let starting = Find::exactly_named(Role::Button, "Starting over…".as_bytes());
    let setup = Find::exactly_named(Role::Button, b"Exit playground");
    let mut held = false;
    page.until(page.now().saturating_add(BOUND), |page| {
        let mut face = TreeFace::new(page.tree());
        assert_eq!(face.find(&Find::text(b"No project yet")), Found::Absent);
        assert_eq!(face.find(&Find::exactly_named(Role::Button, b"Try the playground")), Found::Absent);
        if let Found::Node(button) = face.find(&starting) {
            assert!(
                matches!(face.find(&Find::text(dashboard_piece)), Found::Node(_)),
                "the busy panel holds the old Home's dashboard"
            );
            held = true;
            assert!(page.tree().disabled(button));
            assert!(
                page.tree()
                    .find(button)
                    .expect("Starting over button")
                    .states
                    .as_slice()
                    .contains(&skein_ui::State::Busy)
            );
            let Found::Node(setup) = face.find(&setup) else { panic!("the held panel shows Exit playground") };
            assert!(page.tree().disabled(setup));
        }
        Ok(matches!(face.find(&Find::exactly_named(Role::Dialog, b"This is the playground")), Found::Node(_))
            .then_some(()))
    })
    .expect("Start over opens the fresh guide directly on Home");
    assert!(held, "Start over shows its busy panel before fresh Home");
    read_home(&mut page);
    let second = assert_arrival(page.world());
    assert_ne!(first.project, second.project, "the renewed arrival is not the previous project");
    assert!(std::rc::Rc::ptr_eq(&parameters.disk, &story::parameters(page.world()).disk));
    assert!(parameters.forge.forge.borrow().domain.branch(REPOSITORY, previous_branch).is_none());
    assert!(engine(page.world()).project_home(first.project).is_none());
    tours::dismiss_arrival(&mut page);
    tours::read_fresh_panel(&mut page);
    read_arrival(&mut page, &second);
}

const FOLLOWUP_CHAT: &[u8] = b"Bump dependencies";
const FOLLOWUP_REPLY: &[u8] = b"The TypeScript update landed on main.";

fn send_followup<H: programs::Harness>(page: &mut Page<H>) -> Result<(), temper_client_walk_world::web::Failed> {
    use temper_client_walk_world::web::Failed;
    let close = page.wait(&Find::exactly_named(Role::Button, b"Close playground guide"), Some(&Act::Press), BOUND)?;
    page.act(close, Act::Press)?;
    let chat = live_engine(page.world())
        .and_then(|engine| find_task(engine, FOLLOWUP_CHAT))
        .ok_or(Failed::Asked("laid chat"))?;
    let mut person = Person::new(Box::new([Step::Go { address: Address::Chat { task: chat } }]));
    if page.walk(&mut person, BOUND) != Walked::Done {
        return Err(Failed::Asked("open laid chat"));
    }
    let input = Act::Input { value: b"What changed in the TypeScript update?".as_slice().into() };
    let message = page.wait(&Find::text_box(b"Message"), Some(&input), BOUND)?;
    page.act(message, input)?;
    let send = page.wait(&Find::exactly_named(Role::Button, b"Send"), Some(&Act::Press), BOUND)?;
    page.act(send, Act::Press)
}

#[test]
fn the_first_laid_chat_turn_clones_from_the_forge_and_answers() {
    use skein_sim_world::Host;
    let mut page = worker();
    arrive(&mut page);
    let before = page.world().processes().len();
    let chat = task(engine(page.world()), FOLLOWUP_CHAT);
    let seen = |page: &Page<()>| {
        test_access::core(engine(page.world()).test_engine()).tasks.task(chat).expect("laid chat").last_reply()
    };
    let laid = seen(&page);
    send_followup(&mut page).expect("send new words to a laid copy chat");
    page.until(page.now().saturating_add(BOUND), |page| Ok((seen(page) > laid).then_some(())))
        .expect("a new assistant reply was committed to the laid chat");
    see(&mut page, FOLLOWUP_REPLY);
    assert!(page.world().processes()[before..].iter().any(|process| {
        matches!(process, Process::GitRoute(git) if git.clone_remote().is_some_and(|remote| remote.ends_with(b"/playground/whiteboard.git")) && git.exit() == Some(skein_io::kernel::Exit::Code(0)))
    }), "the fresh worker cloned the laid repository over the forge's Git route");
}

pub(super) fn finish_arrival_recording(page: &mut Page<()>) -> Box<[u8]> {
    let bytes = page.finish_recording();
    let read = log::read(&bytes).expect("the page's session log");
    assert_eq!(read.seed, SEED);
    assert_eq!(read.start, Wall::EPOCH);
    assert_eq!(read.build, None);
    assert!(matches!(read.end, log::End::At { .. }), "the whole arrival fits the log");
    bytes
}

pub(super) fn seed(page: &mut Page<()>) -> (u64, api::Answer) {
    welcome(page);
    let engine = engine(page.world());
    assert!(engine.playground().is_none(), "no previous start");
    assert!(test_access::core(engine.test_engine()).tasks.view_tasks().is_empty(), "no previous work");
    let transport = story::parameters(page.world()).forge;
    let fake = transport.forge.borrow();
    let api::Answer::Commit(head) = fake
        .domain
        .inspect(&fake.config, REPOSITORY, &api::Read::Branch { branch: b"main".as_slice().into() })
        .expect("seed main")
    else {
        panic!("branch head");
    };
    assert_eq!(fake.domain.branches(REPOSITORY).len(), 1, "no work branches");
    assert!(fake.domain.object(head).expect("seed object").parent.is_none(), "main is the unedited seed");
    (head, fake.domain.inspect(&fake.config, REPOSITORY, &api::Read::Tree { commit: head }).expect("seed tree"))
}
