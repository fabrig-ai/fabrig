//! Whiteboard opened by restart (temper/docs/design/protocol/setup/playground-laying.md, 3.2 and 6).
mod kept;
pub(super) use kept::open as load_whiteboard;

use super::{Driver, ForgeStand, Store, arrival, engine, fixtures, forge, laid};
use jig_domain_core::{documents, reads, tasks};
use laid::{PERSON, PROJECT, task};
use skein_fake_forge_domain::{self as fake, api as raw};
use skein_forge::api;
use skein_lib::{Duration, List, ReplyTo, Token, Wall};
use std::collections::BTreeMap;
use temper_engine_domain_forge::playground_story::{ChatKind, PieceState, SeedCheck};
use temper_engine_domain_forge_change as change;
use temper_engine_domain_settings::playground::laying::{self, Numbers};
use temper_engine_domain_world::stock;
use temper_fake::{
    forge as document, transcript,
    whiteboard::{self, Screenplay},
};

// Keep all the screenplay's past timestamps within the same day as arrival.
const START: Wall = Wall::from_nanos(Duration::from_secs(3600).as_nanos());
// Page the full connector history like the engine world's larger restore fixtures.
pub(super) const RESTORE_PAGE_ROWS: u32 = 32;
// The screenplay supplies the landings' requirements; do not add a floor review.
const SCREENPLAY_LANDING: &[u8] = b"\
[[rules]]\n\
pattern = { segments = ['branch'], last = 'exact', value = 'fixture-uncovered' }\n\
enforce = false\nci = false\nup_to_date = false\n";

fn forge_setup(repo: &document::Repository, repository_id: u32) -> (raw::Setup, fake::Config) {
    let repository: Box<[u8]> = [repo.owner.as_ref(), b"/", &repo.name].concat().into();
    let mut tree = repo.tree.clone().expect("Whiteboard home tree").into_vec();
    tree.push(raw::File { path: temper_protocol_temper_dir::LANDING_TOML.into(), content: SCREENPLAY_LANDING.into() });
    let setup = raw::Setup {
        id: repository_id,
        name: repository.clone(),
        default: repo.landing.clone(),
        tree: tree.into_boxed_slice(),
        workflows: Box::new([]),
        labels: Box::new([]),
        checks: document::checks(repo.ci.as_ref()),
        protection: None,
        hooked: true,
    };
    // The full tree includes role and charter files and the paths the tours land.
    let mut config = document::limits();
    config.limits.files = 96;
    (setup, config)
}

fn forge_document(screenplay: &Screenplay) -> document::Document {
    screenplay.forge(([127, 0, 0, 1], 0).into(), b"/whiteboard/admin-token").expect("Whiteboard forge document")
}

fn seeded_whiteboard(screenplay: &Screenplay, repository_id: u32) -> (ForgeStand, Box<[u8]>) {
    let doc = forge_document(screenplay);
    let [repo] = doc.repositories() else { panic!("one Whiteboard repository") };
    let (setup, config) = forge_setup(repo, repository_id);
    let repository = setup.name.clone();
    let mut stand = ForgeStand::with_setup_and_config(Box::new([setup]), config).with_hooks();
    let issues = repo.issues.as_ref().expect("Whiteboard issues");
    let (domain, env) = stand.laying();
    fake::seed_issues(domain, &env.limits, &repository, issues.first, document::OWNER, issues.entries.clone());
    (stand, repository)
}

fn world(screenplay: &Screenplay, merge_job: bool, capture: bool) -> (laid::World, Box<[u8]>) {
    let (stand, repository) = seeded_whiteboard(screenplay, 2);
    let project = screenplay.story();
    let adoption = super::forge::Adoption {
        owner: project.owner.clone(),
        name: project.name.clone(),
        landing: project.landing.clone(),
        ..fixtures::adoption(1)
    };
    let seed = screenplay.arrival();
    let mut world = if merge_job {
        laid::world_with_adoption(stand, seed, adoption, Some(RESTORE_PAGE_ROWS), true)
    } else {
        let (config, limits) = configuration(screenplay);
        let store = Store::with_limits(&limits);
        let store = if capture { store.capture_laid() } else { store };
        laid::seeded_world(stand, seed, adoption, config, &limits, store)
    };
    whiteboard_configuration(&mut world.config, &world.limits, screenplay);
    (world, repository)
}

fn configuration(screenplay: &Screenplay) -> (engine::Config, engine::Limits) {
    use temper_engine_domain_world::{
        forge_routes::{World, box_limits},
        starting,
    };
    let (config, limits) = World::stock_restart_inputs(&starting::stock_defaults(), &stock::box_model(), &box_limits());
    laid::configuration(screenplay.arrival(), Some(RESTORE_PAGE_ROWS), config, limits)
}

fn whiteboard_configuration(config: &mut engine::Config, limits: &engine::Limits, screenplay: &Screenplay) {
    config.playground = Some(laid::playground_config(screenplay.story().clone()));
    // Use the journal's production-shaped window, not walking's tiny transcript cut fixture.
    config.core.settings.resume_bytes = limits.journal.transcript_bytes;
}

fn lay_whiteboard() -> (Driver, Numbers, Screenplay) {
    opened(None, false)
}

pub(super) fn lay_whiteboard_with_merge() -> (Driver, Numbers, Screenplay) {
    opened(None, true)
}

/// Whiteboard laid for real after a start through the engine's acts, checking nothing of the start itself.
pub(super) fn lay_whiteboard_after_start() -> (Driver, Numbers, Screenplay) {
    started_and_laid(false)
}

/// The same laying with every check of the start, of its acts and of the rows it leaves.
fn started_and_laid(checked: bool) -> (Driver, Numbers, Screenplay) {
    let screenplay = whiteboard::load().expect("expand Whiteboard");
    let (peer, _) = seeded_whiteboard(&screenplay, 1);
    let demo = super::demo(screenplay.story().clone());
    let (mut driver, sign_in) = super::driver_with(true, true, &demo, peer);
    driver.env.wall = START;
    driver.immediate.clear();
    driver.transactions.clear();
    let site = super::start_acts(&mut driver, sign_in);
    if checked {
        let row = super::row(&driver).expect("starting row kept");
        assert_eq!(row.state, forge::PlaygroundState::Starting);
        assert_eq!((row.project, row.account), (Some(site.project), Some(site.account)));
        assert_eq!(site.project, PROJECT);
        assert_eq!(site.repository, api::Repository { forge: row.forge, repository: 1 });
        assert_eq!((site.owner.as_ref(), site.name.as_ref()), (b"playground".as_slice(), b"whiteboard".as_slice()));
        assert_eq!(driver.root.forge().record(row.forge).expect("fake kept").mode, forge::Mode::Fake);
        assert!(!matches!(driver.root.forge().connection(row.forge), forge::Connection::Connected { .. }));
        assert!(!driver.immediate.iter().any(|out| matches!(out, engine::Request::BoxGroup { .. })));
        assert_acts(&driver, site.project, site.account);
    }
    let header = driver.store.header();
    let numbers = laying::number(screenplay.arrival(), &header);
    let mut peer = driver.forge.take().expect("Whiteboard stand");
    let (domain, env) = peer.laying();
    env.wall = START;
    let result = temper_fake::laid::playground(domain, env, &header, *site, START).expect("lay Whiteboard");
    laid::commit_shared(&mut driver.store, header, result);
    let mut config = driver.restart_configuration();
    // As on a box, reconciliation can ask jig to make or amend roles.
    let grant = &mut config.core.grants[0];
    grant.may = grant
        .may
        .iter()
        .copied()
        .chain([jig_domain_core::people::ActKind::MakeStanding, jig_domain_core::people::ActKind::AmendStanding])
        .collect();
    let limits = driver.env.limits;
    laid::rehearse_laying(&driver.store, &config, &limits, START);
    let mut driver = laid::restart_disconnected(driver.take_store(), config, &limits, peer, START);
    if checked {
        assert_eq!(super::row(&driver).expect("laid row at open").state, forge::PlaygroundState::Laid);
    }
    super::connect(&mut driver);
    if checked {
        assert_eq!(super::row(&driver).expect("connected row").state, forge::PlaygroundState::Running);
    }
    driver.keep_laid_playground(PROJECT);
    driver.sign_in();
    driver.settle();
    (driver, numbers, screenplay)
}

fn assert_acts(driver: &Driver, project: u32, account: u32) {
    use jig_domain_accounts::{Stored, Use};
    use jig_domain_core::{Record, people};
    let pos = |predicate: fn(&engine::Record) -> bool| {
        driver
            .transactions
            .iter()
            .enumerate()
            .find_map(|(commit, writes)| {
                writes
                    .iter()
                    .position(|write| matches!(write, engine::Write::Save(record) if predicate(record)))
                    .map(|at| (commit, at))
            })
            .expect("ordinary act writes its records")
    };
    let starting = pos(|row| {
        matches!(row, engine::Record::Forge { row }
        if matches!(row.as_ref(), forge::Stored::Playground(forge::Playground { state: forge::PlaygroundState::Starting, project: None, account: None, .. })))
    });
    let key = pos(|row| matches!(row, engine::Record::Core(Record::Accounts(Stored::Source { .. }))));
    let made = pos(|row| matches!(row, engine::Record::Core(Record::People(people::Stored::Policy { .. }))));
    let uses = driver.transactions.iter().enumerate().find_map(|(commit, writes)| {
        writes.iter().position(|write| matches!(write,
            engine::Write::Save(engine::Record::Core(Record::Accounts(Stored::Account { number, uses: Some(uses), .. })))
                if *number == account && uses.as_ref() == [Use::Project(project)]
        )).map(|at| (commit, at))
    }).expect("ordinary uses act writes the project-specific uses");
    // The core can keep successive acts in one decision; it groups writes by owner.
    assert!(
        starting.0 < key.0 && key.0 <= made.0 && made.0 <= uses.0,
        "starting={starting:?}, key={key:?}, project={made:?}, uses={uses:?}"
    );
    assert!(
        super::account_rows(driver).iter().any(|row| matches!(row, Stored::Account { number, uses: Some(uses), .. }
        if *number == account && uses.as_ref() == [Use::Project(project)]))
    );
    super::assert_project(driver, project, "whiteboard");
}

struct Prepared {
    store: Store,
    config: engine::Config,
    limits: engine::Limits,
    forge: ForgeStand,
    numbers: Numbers,
    screenplay: Screenplay,
}

impl Prepared {
    fn open(self) -> (Driver, Numbers, Screenplay) {
        self.open_timed(None, None)
    }

    fn open_timed(
        self,
        clock: Option<&skein_shell::Clock>,
        committed: Option<skein_lib::Time>,
    ) -> (Driver, Numbers, Screenplay) {
        let mut driver = laid::restart(self.store, self.config, &self.limits, self.forge, START);
        let _opened = laid::measure(clock, committed, "open");
        driver.sign_in();
        driver.settle();
        (driver, self.numbers, self.screenplay)
    }
}

fn opened(clock: Option<&skein_shell::Clock>, merge_job: bool) -> (Driver, Numbers, Screenplay) {
    let (prepared, committed) = prepare(clock, merge_job, false);
    prepared.open_timed(clock, committed)
}

fn prepare(clock: Option<&skein_shell::Clock>, merge_job: bool, capture: bool) -> (Prepared, Option<skein_lib::Time>) {
    let begin = clock.map(|clock| clock.now().now);
    let screenplay = whiteboard::load().expect("expand Whiteboard");
    let _expanded = laid::measure(clock, begin, "expansion");
    let (mut world, repository) = world(&screenplay, merge_job, capture);
    let seed = screenplay.arrival();
    let deployment = world.store.header();
    let model = stock::box_model();
    let model = transcript::Model {
        endpoint: laid::TRANSCRIPT_ENDPOINT.into(),
        name: model.name,
        dialect: model.dialect,
        account: Some(fixtures::FIRST_LLM_SOURCE),
        affinity: [1; 16],
    };
    let begin = clock.map(|clock| clock.now().now);
    let numbers = laying::number(seed, &deployment);
    let numbered = laid::measure(clock, begin, "numbering");
    let (domain, env) = world.forge.laying();
    env.wall = START;
    let forged = temper_fake::laid::forge(domain, env, &repository, seed, &numbers).expect("lay Whiteboard forge");
    laid::complete_site(&mut world.site, &mut world.forge, &world.config, &world.limits);
    let numbers = numbers.at_site(world.site);
    let forged_at = laid::measure(clock, numbered, "forge");
    let seed = screenplay.conversations(seed, &numbers, &forged, &model).expect("render Whiteboard conversations");
    let rendered = laid::measure(clock, forged_at, "conversations");
    let rows = laying::rows(&seed, &numbers, &forged, START);
    let built = laid::measure(clock, rendered, "rows");
    laid::commit(&mut world.store, &numbers, rows);
    let committed = laid::measure(clock, built, "commit");
    let laid::World { store, config, limits, forge, .. } = world;
    (Prepared { store, config, limits, forge, numbers, screenplay }, committed)
}

#[test]
fn whiteboard_opens_at_its_arrival() {
    read_arrival(lay_whiteboard());
}

#[test]
fn whiteboard_start_acts_then_lays_its_arrival() {
    read_arrival(started_and_laid(true));
}

fn check_no_role_files(driver: &mut Driver) {
    const HOME: &[u8] = b"playground/whiteboard";
    let (domain, env) = driver.forge.as_mut().expect("Whiteboard's forge").laying();
    let tip = domain.branch(HOME, b"main").expect("home tip");
    let raw::Answer::Tree(tree) =
        domain.inspect(&env.limits, HOME, &raw::Read::Tree { commit: tip }).expect("home tree reads")
    else {
        panic!("the home tree")
    };
    assert!(!tree.iter().any(|file| file.path.starts_with(b".temper/roles/")));
    assert!(!tree.iter().any(|file| file.path.as_ref() == b".temper/charters/triager.md"));
}

fn read_arrival((mut driver, numbers, _): (Driver, Numbers, Screenplay)) {
    assert!(matches!(driver.root.forge().connection(1), forge::Connection::Connected { .. }));
    assert!(driver.root.forge().catching_up(1).is_none());
    assert!(!driver.delivered.iter().any(|out| matches!(out, engine::Delivery::Assigned { .. })));
    for row in driver.store.rows.values() {
        if let engine::Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(row))) = row {
            assert_ne!(row.flags.ended_by, tasks::EndedBy::Standing, "Whiteboard seeds no standing role");
            assert!(row.open_attempt().is_none(), "task {} has no open attempt", row.number);
        }
    }
    check_work(&mut driver, &numbers);
    check_needs(&mut driver, &numbers);
    check_chats(&mut driver);
    check_no_role_files(&mut driver);
    assert_eq!(driver.root.forge().project_triager(PROJECT), None);
    check_cursor(&mut driver, &numbers);
    let sign_in = driver.session();
    let home = arrival::home_status(&mut driver, sign_in, PROJECT);
    assert_eq!(home.main, 7);
    assert!(!home.status_agent && !home.writing && !home.brief_deferred);
    assert_eq!(home.writing_since, None);
    let (_, deployment) = numbers.deployments();
    assert_eq!(driver.store.header().tasks, deployment.tasks, "arrival did not create a status task");
    let brief = driver
        .root
        .forge()
        .person_brief(PERSON, PROJECT)
        .and_then(|row| row.brief.as_ref())
        .expect("the seed still keeps its laid brief");
    assert_eq!(
        brief.points.as_ref(),
        [Box::from(b"7 landed today, Offline mode is three fifths done, and one question waits for you.".as_slice())]
    );
}

fn check_work(driver: &mut Driver, numbers: &Numbers) {
    let milestone = task(numbers, b"offline");
    let page = task_page(driver, documents::TaskQuery { work_roots: true, ..project_tasks() });
    let top = page.live.iter().filter(|row| !row.flags.conversation && row.work == row.chip.number);
    titles(
        top.map(|row| row.chip.title.bytes.as_ref()),
        [b"Add Japanese translations", b"Fix cursor jitter at high zoom", b"Offline mode"],
    );
    let answer = forge_read(driver, engine::ForgeRead::Milestone { project: PROJECT, task: milestone });
    let engine::ForgeReadAnswer::Milestone(Some(totals)) = answer else { panic!("Offline mode totals: {answer:?}") };
    assert_eq!((totals.done, totals.live, totals.failed, totals.closed), (3, 2, 0, 0));
    assert_eq!(totals.ended, None);

    let forge::Document::Changes(changes) = watch(driver, forge::changes_subject(PROJECT)) else {
        panic!("Changes document")
    };
    assert_eq!(changes.landed_default_more, 0);
    titles(
        changes.landed_default.iter().map(|row| {
            assert!(row.at > Wall::EPOCH && row.at <= START, "landed today: {row:?}");
            let work = row.work.as_ref().expect("a landing's work piece");
            work.inside.as_ref().unwrap_or(&work.piece).title.as_ref()
        }),
        [
            b"Bump dependencies",
            b"Export a board as SVG",
            b"Keep boards in the browser's storage",
            b"Queue edits while offline",
            b"Reconnect with backoff",
            b"Show who's viewing a board",
            b"Undo across reconnects",
        ],
    );
}

fn check_needs(driver: &mut Driver, numbers: &Numbers) {
    use jig_domain_contract::ops::AskedAbove;
    use temper_client_protocol_wire::{self as wire, v1 as w};

    let asker = task(numbers, b"conflict");
    let chat = task(numbers, b"offline-chat");
    let card = numbers.card(b"conflict").expect("numbered card");
    let question = numbers.question(b"conflict").expect("numbered question");
    let reach = temper_protocol_reaches::Reach {
        kind: temper_protocol_reaches::Kind::Implementation,
        class: temper_protocol_reaches::Class::MustAsk,
        reason: temper_protocol_reaches::Reason::Always,
        under: 0,
        sets: 0,
        matched: 0,
        dial: temper_protocol_reaches::Dial::AsSet,
        words: None,
    };
    let person_task = driver.task(card).expect("live card");
    assert_eq!(person_task.requester, tasks::Party::Task(chat));
    assert_eq!(person_task.executor(), tasks::Executor::Person(tasks::PersonAddress::Person(PERSON)));
    assert_eq!(person_task.card, Some(tasks::CardLink { asker, question }));
    assert_eq!(person_task.funder, tasks::Funder::Task(chat));
    assert_eq!(person_task.numbers.budget, 0);
    assert_eq!(person_task.contract, tasks::Contract::Report { words: 4096 });
    assert_eq!(person_task.spec.words.as_ref(), b"Which policy should we use for conflicting offline moves?\n\nThe last move keeps one shape and is easy to understand.\n\nYour work asks: Two people moved the same shape while offline: keep the last move, or keep both and flag it?\n\nChoice: Keep the last move (recommended)\nChoice: Keep both and flag it");
    let holder = driver.task(chat).expect("the chat holds the question");
    assert!(holder.delegates.contains(&card));
    let [credit] = driver.task(asker).expect("asking goal").questions.as_ref() else { panic!("one question") };
    assert_eq!(
        (credit.number, credit.asked, credit.answerer),
        (question, tasks::Party::Task(chat), tasks::Party::Task(chat))
    );
    let core = jig_domain_core::test_access::core(driver.root.test_engine());
    let holding = core.tasks.question_holding(asker, question).expect("the card's question holding");
    assert_eq!(holding.escalated, Some(AskedAbove::Task(card)));
    let deferral = holding.deferral.as_ref().expect("deferred for the card");
    assert_eq!(deferral.until, tasks::DeferUntil::Task { task: card });
    assert_eq!(deferral.words.as_ref(), format!("asked your person as task {card}").as_bytes());
    assert_eq!(deferral.met, None);
    let [topic, subscription] = holder.subscriptions.as_ref() else { panic!("copy news and the card's end") };
    assert!(matches!(topic.kind, tasks::SubscriptionKind::Topic { .. }));
    assert_eq!(Some(subscription.number), deferral.condition);
    assert_eq!(subscription.kind, tasks::SubscriptionKind::Task { target: card, held: false, result: true });
    assert_eq!(
        driver.root.forge().chat_card(chat, card),
        Some(&forge::ChatCard { chat, card, asker, question, reach })
    );

    let answer = laid::read(
        driver,
        reads::Read::Inbox {
            group: reads::Group::Needs,
            filter: reads::Filter { project: Some(PROJECT), goal: None },
            from: None,
        },
    );
    let reads::Answer::Page(page) = answer else { panic!("Needs you: {answer:?}") };
    assert!(page.next.is_none() && !page.cut);
    let [need] = page.rows.as_slice() else { panic!("one need: {page:?}") };
    let reads::PageRow::Inbox(need) = need else { panic!("inbox row") };
    assert_eq!(need.object, documents::InboxObject::PersonTask);
    assert!(matches!(&need.task, documents::TaskLink::Live(chip) if chip.number == card));

    let watcher = Token::new(0x413);
    driver.send(engine::Event::Party(engine::PartyInput::Watch {
        watcher,
        sign_in: driver.session(),
        subject: documents::Watched::Inbox {
            project: Some(PROJECT),
            parts: List::from_boxed(Box::new([documents::PartAsk {
                owner: wire::FORGE,
                kind: wire::NEED_PART,
                version: wire::CLIENT_VERSION,
            }])),
        },
        window: documents::Window { rows: 16, after: None },
    }));
    driver.settle();
    let inbox = driver.delivered.iter().rev().find_map(|value| match value {
        engine::Delivery::Document { watcher: owner, document } if *owner == watcher => Some(document.as_ref()),
        _ => None,
    });
    let Some(documents::Document::Inbox(inbox)) = inbox else { panic!("the person's needs document: {inbox:?}") };
    let [need] = inbox.needs.as_slice() else { panic!("the card alone stands: {:?}", inbox.needs) };
    assert_eq!(need.object, documents::InboxObject::PersonTask);
    assert!(matches!(&need.task, documents::TaskLink::Live(chip) if chip.number == card));
    let [documents::RowPart::Made(bytes)] = need.parts.as_slice() else { panic!("the card's part: {:?}", need.parts) };
    let part = wire::decode_need_part(bytes, &w::CEILINGS).expect("the card's need part");
    assert_eq!(part.card, Some(w::NeedCard { asker, question, reach: temper_protocol_reaches::reach_record(&reach) }));

    let forge::Document::Decisions(decisions) = watch(driver, forge::decided_subject(PROJECT)) else {
        panic!("Decisions document with the chat's asked row")
    };
    let [decision] = decisions.asked.as_ref() else { panic!("one asked row: {decisions:?}") };
    assert_eq!(decision.task, chat);
    let answered = decision.answered.as_ref().expect("the link to the held question");
    assert_eq!((answered.asker, answered.question), (asker, question));
}

fn check_chats(driver: &mut Driver) {
    const CHAT_LABEL: u32 = 1; // The copy and Ask temper templates share a label.
    let page = task_page(
        driver,
        documents::TaskQuery {
            requester: Some(tasks::Party::Person(PERSON)),
            label: Some(CHAT_LABEL),
            order: documents::QueryOrder::Activity,
            ..project_tasks()
        },
    );
    titles(
        page.live.iter().map(|row| row.chip.title.bytes.as_ref()),
        [b"Add Japanese translations", b"Bump dependencies", b"Plan offline mode"],
    );
}

fn check_cursor(driver: &mut Driver, numbers: &Numbers) {
    let answer = laid::read(driver, reads::Read::Task { task: task(numbers, b"cursor") });
    let reads::Answer::Document(document) = answer else { panic!("the owner's change: {answer:?}") };
    let documents::Document::Task(cursor) = document.as_ref() else { panic!("the cursor task: {document:?}") };
    assert_eq!(cursor.requester, tasks::Party::Person(PERSON));
    assert_eq!(cursor.chip.title.bytes.as_ref(), b"Fix cursor jitter at high zoom");
}

fn titles<'a, const N: usize>(actual: impl Iterator<Item = &'a [u8]>, expected: [&[u8]; N]) {
    let mut actual: Vec<_> = actual.map(String::from_utf8_lossy).collect();
    actual.sort_unstable();
    assert_eq!(actual, expected.map(String::from_utf8_lossy));
}

fn project_tasks() -> documents::TaskQuery {
    documents::TaskQuery {
        project: Some(PROJECT),
        requester: None,
        root: None,
        parent: None,
        label: None,
        phase: None,
        executor: None,
        tracked: None,
        work_roots: false,
        order: documents::QueryOrder::Number,
        parts: List::uncapped(),
    }
}

fn task_page(driver: &mut Driver, query: documents::TaskQuery) -> Box<reads::TaskPage> {
    let answer = laid::read(driver, reads::Read::Tasks { query, live: None, ended: None });
    let reads::Answer::Tasks(page) = answer else { panic!("task page: {answer:?}") };
    assert!(page.live_next.is_none());
    page
}

fn watch(driver: &mut Driver, subject: u64) -> forge::Document {
    let watcher = Token::new(subject);
    driver.send(engine::Event::Party(engine::PartyInput::Watch {
        watcher,
        sign_in: driver.session(),
        subject: documents::Watched::Application {
            scope: jig_domain_people::ApplicationScope::Project(PROJECT),
            connector: driver.restart_configuration().core.connectors[0],
            subject: Token::new(subject),
        },
        window: documents::Window { rows: 16, after: None },
    }));
    driver.settle();
    driver
        .delivered
        .iter()
        .rev()
        .find_map(|out| match out {
            engine::Delivery::ForgeDocument { watcher: owner, document } if *owner == watcher => {
                Some(document.as_ref().clone())
            }
            _ => None,
        })
        .expect("answered project watch")
}

fn forge_read(driver: &mut Driver, query: engine::ForgeRead) -> engine::ForgeReadAnswer {
    let token = Token::new(702);
    driver.send(engine::Event::Party(engine::PartyInput::ForgeRead {
        reply: ReplyTo::new(token),
        sign_in: driver.session(),
        scope: jig_domain_people::ApplicationScope::Project(PROJECT),
        query,
    }));
    driver.settle();
    driver
        .delivered
        .iter()
        .rev()
        .find_map(|out| match out {
            engine::Delivery::ForgeRead { reply: owner, answer } if *owner == ReplyTo::new(token) => {
                Some(answer.clone())
            }
            _ => None,
        })
        .expect("answered forge read")
}

#[test]
fn whiteboard_store_and_forge_agree() {
    let (mut driver, numbers, screenplay) = lay_whiteboard();
    let home = driver.root.project_home(PROJECT).expect("Whiteboard home").clone();
    let repository = [home.owner.as_ref(), b"/", &home.name].concat();
    let (domain, env) = driver.forge.as_mut().expect("Whiteboard's forge").laying();
    let peer = Peer { domain, config: &env.limits, repository: &repository, provider: home.provider };
    check_issue_seed(&peer);
    check_stored_refs(&driver.store, &home, &peer);
    check_stored_changes(&driver.store, &numbers, &peer);
    check_seed_checks_and_copies(&driver.store, &numbers, &screenplay, &peer);
}

// Read the other end independently of laying's Forged answers and the engine's cache.
struct Peer<'a> {
    domain: &'a fake::Domain,
    config: &'a fake::Config,
    repository: &'a [u8],
    provider: api::Repository,
}

impl Peer<'_> {
    fn read(&self, read: &raw::Read) -> raw::Answer {
        self.domain.inspect(self.config, self.repository, read).unwrap_or_else(|why| panic!("{read:?}: {why:?}"))
    }

    fn branch(&self, branch: &[u8]) -> Option<api::Commit> {
        self.domain.branch(self.repository, branch).map(fake::commit_bytes)
    }

    fn pull(&self, number: u64) -> raw::Pull {
        let raw::Answer::Pull(pull) = self.read(&raw::Read::Pull { number }) else { panic!("pull #{number}") };
        assert_eq!(pull.number, number);
        pull
    }

    fn status(&self, head: api::Commit) -> api::Ci {
        let raw::Answer::Statuses(statuses) = self.read(&raw::Read::Statuses { commit: self.commit(head) }) else {
            panic!("statuses at {head:?}")
        };
        combined(&statuses)
    }

    fn commit(&self, head: api::Commit) -> u64 {
        let commit = fake::commit_count(&head).expect("a fake forge commit");
        assert!(self.domain.has(self.repository).contains(&commit), "repository has commit {commit}");
        commit
    }

    fn named_branch(&self, name: &forge::Name) -> Box<[u8]> {
        assert_eq!((name.forge, name.repository), (self.provider.forge, self.provider.repository));
        let forge::What::Branch(path) = &name.what else { panic!("branch name: {name:?}") };
        path.join(b"/".as_slice()).into_boxed_slice()
    }
}

fn combined(statuses: &[raw::Status]) -> api::Ci {
    use raw::Check;
    if statuses.iter().any(|status| status.state == Check::Failed) {
        api::Ci::Failed
    } else if statuses.iter().any(|status| status.state == Check::Pending) {
        api::Ci::Pending
    } else if statuses.iter().any(|status| status.state == Check::Passed) {
        api::Ci::Passed
    } else {
        api::Ci::None
    }
}

fn check_issue_seed(peer: &Peer<'_>) {
    for (number, title) in [
        (12, b"Cursor jitters when zoomed past 400%".as_slice()),
        (13, b"Export to PDF?"),
        (14, b"The board list doesn't sort by last edit"),
    ] {
        let answer = peer.read(&raw::Read::Item { number, after: 0, since: None });
        let raw::Answer::Item { item, comments, more } = answer else { panic!("issue #{number}: {answer:?}") };
        assert_eq!((item.number, item.kind, item.state), (number, raw::Kind::Issue, raw::State::Open));
        assert_eq!(item.title.as_ref(), title);
        assert!(comments.is_empty() && !more, "the laying posts no comments");
    }
}

fn connector_rows(store: &super::Store) -> impl Iterator<Item = &forge::Stored> {
    store.rows.values().filter_map(|row| match row {
        engine::Record::Forge { row } => Some(row.as_ref()),
        engine::Record::Core(_) => None,
    })
}

fn check_stored_refs(store: &super::Store, home: &forge::Repository, peer: &Peer<'_>) {
    let mut stored = BTreeMap::new();
    for row in connector_rows(store) {
        match row {
            forge::Stored::BranchHead(head) => {
                let branch = peer.named_branch(&head.name);
                assert_eq!(
                    peer.branch(&branch),
                    Some(head.commit),
                    "stored branch {}",
                    String::from_utf8_lossy(&branch)
                );
                if branch.starts_with(&home.prefix) {
                    assert!(stored.insert(branch, head.commit).is_none());
                }
            }
            forge::Stored::Names { resources, .. } => {
                for name in resources {
                    match &name.what {
                        forge::What::Branch(_) => assert!(peer.branch(&peer.named_branch(name)).is_some(), "{name:?}"),
                        forge::What::Pull(number) => {
                            let _pull = peer.pull(*number);
                        }
                        forge::What::Repository | forge::What::Issue(_) => {}
                    }
                }
            }
            forge::Stored::Hold(hold) => {
                assert!(hold.drift.is_none(), "a laid hold found no drift: {:?}", hold.name);
            }
            forge::Stored::Writes(writes) => {
                let branch = peer.named_branch(&writes.name);
                assert_eq!(peer.branch(&branch), writes.head, "written branch {branch:?}");
            }
            forge::Stored::PullState(row) => {
                assert_eq!((row.name.forge, row.name.repository), (home.provider.forge, home.provider.repository));
                let forge::What::Pull(number) = row.name.what else { panic!("pull row: {row:?}") };
                let pull = peer.pull(number);
                assert_eq!(fake::commit_bytes(pull.commit), row.head);
                assert_eq!(pull.state == raw::State::Open, row.state == api::State::Open);
                assert_eq!(combined(&pull.statuses), row.ci);
            }
            forge::Stored::Ci(row) => {
                assert_eq!(row.repository, home.provider);
                assert_eq!(peer.status(row.head), row.status);
            }
            forge::Stored::Landed { commit, .. } => {
                let _commit = peer.commit(*commit);
            }
            forge::Stored::LandingLog(log) => check_landing_log(log, home, peer),
            _ => {}
        }
    }
    // Use all branches, not a page or the set of numbers the screenplay should have built.
    assert!(!stored.is_empty(), "the arrival has playground branches");
    for (branch, &head) in peer.domain.branches(peer.repository) {
        if branch.starts_with(&home.prefix) {
            assert_eq!(
                stored.remove(branch),
                Some(fake::commit_bytes(head)),
                "forge branch {} has a durable head row",
                String::from_utf8_lossy(branch)
            );
        }
    }
    assert!(stored.is_empty(), "all stored playground branches are on the forge");
}

fn check_landing_log(log: &forge::LandingLog, home: &forge::Repository, peer: &Peer<'_>) {
    assert_eq!(log.repository, home.provider);
    let latest =
        log.landings.iter().filter(|row| row.branch == home.landing).max_by_key(|row| row.at).expect("landed on main");
    assert_eq!(peer.branch(&home.landing), Some(latest.commit));
    for landing in &log.landings {
        for row in &landing.changes {
            let pull = peer.pull(row.pull.expect("a seed landing's pull"));
            assert_eq!(pull.base, landing.branch);
            assert_eq!(pull.merged, Some(peer.commit(landing.commit)));
        }
    }
}

fn check_stored_changes(store: &super::Store, numbers: &Numbers, peer: &Peer<'_>) {
    let japanese = task(numbers, b"japanese");
    let key = engine::Key::Core(super::core::Key::Tasks(tasks::Key::Live(japanese)));
    let Some(engine::Record::Core(super::core::Record::Tasks(tasks::Stored::Live(landing)))) = store.rows.get(&key)
    else {
        panic!("the translations landing is live at arrival");
    };
    assert_eq!(landing.requester, tasks::Party::Person(PERSON));
    assert_eq!(store.change(japanese).expect("handed change").person, Some(PERSON));
    let cursor = task(numbers, b"cursor");
    assert_eq!(store.change(cursor).expect("plain change").person, None);

    for stored in connector_rows(store) {
        let forge::Stored::ChangeHot(hot) = stored else { continue };
        let row = store.change(hot.task).expect("hot and cold change rows join");
        assert_eq!(row.repository, peer.provider);
        assert_eq!((&row.source, row.source_head), (&None, None), "no laid change is a prepared landing");
        if let Some(forge::ChangeSource { branch, at: Some(head), .. }) = &row.opened_source {
            assert_eq!(peer.branch(branch), Some(*head), "read the copy's offer branch");
        }
        if let Some(ci) = row.ci {
            assert_eq!(Some(ci.head), row.change.last_head);
            let state = match peer.status(ci.head) {
                api::Ci::Passed => change::Status::Passed,
                api::Ci::Pending => change::Status::Pending,
                api::Ci::Failed => change::Status::Failed,
                api::Ci::None => panic!("no forge checks at the stored CI head"),
            };
            assert_eq!(state, ci.status);
        }
        match row.change.state {
            change::State::Checking { head } => {
                assert!(row.drift.is_none());
                assert_eq!(peer.branch(&row.branch), Some(head));
                check_change_pull(&row, peer, head, raw::State::Open, None, api::Ci::Pending);
            }
            change::State::Landed { merge, .. } => {
                assert_eq!(row.ending, Some(forge::Ending::Landed));
                assert_eq!(peer.branch(&row.branch), None, "landed branch is gone");
                let head = row.change.last_head.expect("merged change has a head");
                check_change_pull(&row, peer, head, raw::State::Closed, Some(merge), api::Ci::Passed);
                let object = peer.domain.object(peer.commit(merge)).expect("merged object");
                assert_eq!(object.merge_parent, Some(peer.commit(head)));
                assert_eq!(
                    store.rows.get(&engine::Key::Forge(forge::Key::Landed(merge))),
                    Some(&engine::Record::Forge {
                        row: Box::new(forge::Stored::Landed { commit: merge, task: row.task })
                    })
                );
            }
            change::State::NoChange { .. } => {
                // A goal's synthetic settlement names existing commits but made no pull or branch.
                assert_eq!(row.pull, None);
                assert_eq!(peer.branch(&row.branch), None);
                let at = row.close_at.expect("the closer settled a whole goal");
                let _branch = peer.commit(at.branch);
                let _landing = peer.commit(at.landing);
            }
            state => panic!("unexpected change state at arrival: {state:?}"),
        }
    }
}

fn check_change_pull(
    row: &forge::ChangeRow,
    peer: &Peer<'_>,
    head: api::Commit,
    state: raw::State,
    merge: Option<api::Commit>,
    ci: api::Ci,
) {
    let pull = peer.pull(row.pull.expect("the change's pull"));
    assert_eq!((&pull.head, &pull.base), (&row.branch, &row.base));
    assert_eq!(pull.state, state);
    assert_eq!(pull.commit, peer.commit(head));
    assert_eq!(row.change.last_head, Some(head));
    assert_eq!(row.result.head, Some(head));
    assert_eq!(pull.merged, merge.map(|commit| peer.commit(commit)));
    assert_eq!(combined(&pull.statuses), ci);
    if ci == api::Ci::Passed {
        let contexts = peer.domain.check_contexts(peer.repository).expect("CI contexts");
        assert_eq!(pull.statuses.len(), contexts.len());
        for context in contexts {
            assert!(
                pull.statuses.iter().any(|status| &status.context == context && status.state == raw::Check::Passed)
            );
        }
    }
}

fn check_seed_checks_and_copies(store: &super::Store, numbers: &Numbers, screenplay: &Screenplay, peer: &Peer<'_>) {
    let contexts = peer.domain.check_contexts(peer.repository).expect("Whiteboard CI");
    assert_eq!(contexts, [Box::from(b"lint".as_slice()), Box::from(b"unit".as_slice()), Box::from(b"e2e".as_slice())]);
    let seed = screenplay.arrival();
    for entry in &seed.pieces {
        if let PieceState::Checking { checks, .. } = &entry.state {
            let change = store.change(task(numbers, &entry.name)).expect("checking seed change");
            let pull = peer.pull(change.pull.expect("checking pull"));
            check_sequence(peer, &pull, contexts, checks);
        }
    }
    for chat in &seed.chats {
        if chat.kind == ChatKind::Copy {
            let number = task(numbers, &chat.name);
            let copy = connector_rows(store)
                .find_map(|row| match row {
                    forge::Stored::Copy(copy) if copy.task == number => Some(copy),
                    _ => None,
                })
                .expect("copy chat's durable state");
            let _base = peer.commit(copy.base);
            for (marker, head) in [(b'p', copy.copy_head), (b'o', copy.offer_head)] {
                let branch = numbers.workspace_branch(seed, &chat.name, marker);
                assert_eq!(peer.branch(&branch), Some(head), "copy chat {number}, branch {branch:?}");
            }
        }
    }
}

fn check_sequence(peer: &Peer<'_>, pull: &raw::Pull, contexts: &[Box<[u8]>], checks: &[SeedCheck]) {
    let run = peer.domain.check_run(peer.repository, pull.commit, &contexts[0]).expect("the checking head's run");
    let raw::Answer::Jobs(jobs) = peer.read(&raw::Read::Jobs { run: run.run }) else { panic!("the run's jobs") };
    assert_eq!(jobs.len(), contexts.len());
    assert_eq!(pull.statuses.len(), contexts.len());
    for (index, ((job, context), check)) in jobs.iter().zip(contexts).zip(checks).enumerate() {
        assert_eq!(&job.name, context);
        assert_eq!(job.needs.as_ref(), &contexts[index.saturating_sub(1)..index]);
        let status = pull.statuses.iter().find(|status| &status.context == context).expect("published context");
        let (expected, state, wait) = match check {
            SeedCheck::Passed { .. } => (raw::Check::Passed, raw::RunState::Completed, None),
            SeedCheck::Running { .. } => (raw::Check::Pending, raw::RunState::Running, None),
            SeedCheck::Blocked => (raw::Check::Pending, raw::RunState::Running, Some(raw::JobWait::Needs)),
        };
        assert_eq!((status.state, job.state, job.wait), (expected, state, wait), "pull #{}: {context:?}", pull.number);
    }
}

#[test]
#[ignore = "host timing diagnostic; not a timing assertion"]
fn whiteboard_laying_timing() {
    let _opened = opened(Some(&skein_shell::Clock::new()), false);
}
