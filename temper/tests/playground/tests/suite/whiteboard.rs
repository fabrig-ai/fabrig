//! The first arrival snapshot and the person's ordinary project reads (temper/docs/design/playground.md, 9).
use super::{BOUND, SEED};
use jig_domain_core::{people::ApplicationScope, tasks::Party, test_access};
use skein_fake_forge_domain::api;
use skein_fake_person::{Face, Find, Found, Person, Step, TreeFace};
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
use temper_engine_domain_forge::{PlaygroundState, settings::AreaOwner};
use temper_engine_domain_forge_change::{State, Status};
use temper_playground::{
    machine::Machine,
    programs::{self, Process},
    stories::WHITEBOARD,
    story,
};

#[path = "whiteboard_tours.rs"]
pub(super) mod tours;

type World<H> = skein_sim_world::World<Process<H>, Machine>;
const PROJECT: u32 = 1; // First project in this fresh deployment.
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
const CHATS: &[&[u8]] =
    &[TRANSLATIONS, b"Bump dependencies", b"Plan offline mode", b"Why does a big board load slowly?"];

pub(super) fn worker() -> Page<()> {
    Page::worker(bridge::Start { story: WHITEBOARD.name.as_bytes().into(), seed: SEED, start: Wall::EPOCH }, false)
        .expect("the shipped worker resolves Whiteboard")
}

fn engine<H: programs::Harness>(world: &World<H>) -> &Domain {
    let Process::Service(service) = &world.processes()[0] else { panic!("service first") };
    service.service.engine_domain().expect("running engine")
}

fn welcome<H: programs::Harness>(page: &mut Page<H>) -> skein_ui::NodeId {
    let node = page
        .wait(&Find::exactly_named(Role::Button, b"Try the playground"), Some(&Act::Press), BOUND)
        .expect("signed-in welcome");
    assert_eq!(page.address().as_ref(), b"/welcome");
    node
}

#[expect(clippy::disallowed_types, reason = "report host monotonic time separately; the world never reads it")]
pub(super) fn arrive<H: programs::Harness>(page: &mut Page<H>, early: bool) {
    let try_it = welcome(page);
    let began = std::time::Instant::now();
    let start = page.now();
    page.act(try_it, Act::Press).expect("try the playground");
    assert!(page.host().playground_start_pending(), "the press sends StartPlayground");
    let mut answer = None;
    let mut arrival = None;
    let mut live = false;
    page.until(start.saturating_add(BOUND), |page| {
        let engine = engine(page.world());
        let pending = engine.forge().playground_request().is_some();
        live |= pending;
        let running = engine.playground().is_some_and(|row| row.state == PlaygroundState::Running);
        let stamp = || (page.now().saturating_since(start), began.elapsed());
        if !page.host().playground_start_pending() && answer.is_none() {
            assert!(running, "first answer is Running");
            assert_eq!(pending, early, "only the worker answers before arrival");
            answer = Some(stamp());
        }
        if live && !pending && running && arrival.is_none() {
            assert!(page.now() < start.saturating_add(BOUND), "expiry is not arrival");
            arrival = Some(stamp());
        }
        Ok((answer.is_some() && arrival.is_some()).then_some(()))
    })
    .expect("whole arrival");
    let ((answer, native_answer), (arrival, native_arrival)) =
        (answer.expect("first answer"), arrival.expect("first arrival"));
    eprintln!(
        "1× seed {SEED}: answer {} ns simulated / {native_answer:?} native; arrival {} ns simulated / {native_arrival:?} native",
        answer.as_nanos(),
        arrival.as_nanos()
    );
}

fn main_pieces(engine: &Domain) -> Vec<&[u8]> {
    let home = engine.project_home(PROJECT).expect("Whiteboard has a home");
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

fn task(engine: &Domain, title: &[u8]) -> u64 {
    let tasks = &test_access::core(engine.test_engine()).tasks;
    let mut named = tasks.view_tasks().into_vec().into_iter().filter(|row| row.project == PROJECT).filter(|row| {
        tasks.task(row.number).expect("live task").spec.words.split(|&byte| byte == b'\n').next() == Some(title)
    });
    let number = named.next().unwrap_or_else(|| panic!("live task {}", String::from_utf8_lossy(title))).number;
    assert!(named.next().is_none(), "one live task with that title");
    number
}

pub(super) struct Arrived {
    role: u64,
    conflict: u64,
    card: u64,
    dependent: u64,
}

pub(super) fn assert_arrival<H: programs::Harness>(world: &World<H>) -> Arrived {
    let engine = engine(world);
    let forge = engine.forge();
    let home = engine.project_home(PROJECT).expect("adopted home");
    assert_eq!(
        (home.owner.as_ref(), home.name.as_ref(), home.landing.as_ref()),
        (b"playground".as_slice(), b"whiteboard".as_slice(), b"main".as_slice())
    );
    assert_eq!(main_pieces(engine), LANDED);
    assert_eq!(forge.project_landing_totals(PROJECT).1, 7);
    let Some(AreaOwner::Task(role)) = forge.project_triager(PROJECT) else {
        panic!("the effective Triager is a standing task")
    };
    assert_eq!(*role, task(engine, b"Triage Whiteboard's open issues"));
    let limits = &story::parameters(world).deployment.limits.forge;
    for title in [CURSOR, TRANSLATIONS] {
        let (number, change) = forge.changes().find(|(_, row)| row.title.as_ref() == title).expect("named change");
        assert_eq!((change.repository, change.base.as_ref()), (home.provider, b"main".as_slice()));
        assert!(matches!(change.change.state, State::Checking { .. }), "{title:?} is checking its head");
        let panel =
            forge.panel(*number, ApplicationScope::Project(PROJECT), world.wall(), limits).expect("its change panel");
        assert!(panel.ci_required && panel.hold.is_none());
        assert_eq!(panel.ci, Status::Pending);
        if title == CURSOR {
            assert_eq!(forge.procedure_context(*number).expect("cursor's requester").requester, Party::Task(*role));
        }
    }
    let milestone = task(engine, OFFLINE);
    assert!(forge.milestone(milestone).expect("offline milestone").ended.is_none());
    let (conflict, dependent) = (task(engine, CONFLICT), task(engine, DEPENDENT));
    let tasks = &test_access::core(engine.test_engine()).tasks;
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
        forge.person_brief(OWNER, PROJECT).and_then(|row| row.brief.as_ref()).expect("saved brief").points.as_ref(),
        &[Box::from(BRIEF)]
    );
    Arrived { role: *role, conflict, card, dependent }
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
    see(page, BRIEF);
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
    press(page, Role::Button, b"Dashboard");
    see(page, "In flight · 3".as_bytes());
    for title in [OFFLINE, CURSOR] {
        see(page, title);
    }
    see(page, b"3 / 5");
    // Dashboard groups those individual landings by piece and labels copy transfers by provenance.
    see(page, b"Landed, last 24 h");
    see(page, b"Export a board as SVG");

    go(page, Address::Chats { filter: ChatsFilter::All });
    for title in CHATS {
        see(page, title);
    }
    let nodes = page.tree().nodes();
    let (index, list) = nodes
        .iter()
        .enumerate()
        .find(|(_, node)| node.role == Role::List && node.name.as_deref() == Some(b"Your chats"))
        .expect("chat list");
    assert_eq!(
        nodes[index..index + skein_lib::usize_of(list.size)].iter().filter(|node| node.role == Role::Item).count(),
        CHATS.len()
    );

    go(page, Address::Team { project: PROJECT, role: Some(arrival.role) });
    see(page, b"started the cursor jitter fix");

    open_arrival_card(page, arrival.card);
    see(page, QUESTION);
    for choice in [LAST, BOTH] {
        page.wait(&Find::exactly_named(Role::Button, choice), Some(&Act::Press), BOUND).expect("card choice");
    }
}

fn open_arrival_card(page: &mut Page<()>, card: u64) {
    let filter = Filter { project: Some(PROJECT), ..Filter::ALL };
    go(page, Address::Inbox { filter });
    let link = page.wait(&Find::exactly_named(Role::Link, CARD_QUESTION), Some(&Act::Press), BOUND).expect("card link");
    let detail = InboxDetail::Need(NeedKey::Task { task: card, at: Some(TaskNeed::PersonTask) });
    assert!(matches!(page.host().event_of(link, Act::Press), Some(Event::Act {
        action: Action::Pages(pages::Act::Go { address })
    }) if address == Address::InboxDetail { filter, detail }));
    page.act(link, Act::Press).expect("open the card's page");
}

pub(super) fn choose(page: &mut Page<()>, arrival: &Arrived) {
    open_arrival_card(page, arrival.card);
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
