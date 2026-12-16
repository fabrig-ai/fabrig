//! A seed committed before the restart (temper/docs/design/protocol/setup/playground-laying.md, 6)
//! and continued after it (temper/docs/design/draft/playground-seed.md, 5.3).
use super::{Driver, ForgeStand, Store, application, fixtures, people, row};
use jig_domain_core::{self as core, reads, tasks as t};
use skein_fake_llm_domain::api as llm;
use skein_forge::api;
use skein_lib::{Duration, ReplyTo, Time, Token, Wall};
use temper_engine_domain::{self as engine, Delivery, ways};
use temper_engine_domain_forge::{self as forge, playground_story::*};
use temper_engine_domain_settings::playground::{
    laying::{self, Forged, ForgedChange, Numbers, PersonPool, Site, Standing},
    person,
};
use temper_engine_domain_world::{starting, stock};

const PLAN: &[u8] = b"plan";
const OFFLINE: &[u8] = b"offline";
const MERGE: &[u8] = b"merge";
const PRESENCE: &[u8] = b"presence";
pub(super) const CURSOR: &[u8] = b"cursor";
const CURSOR_PATH: &[u8] = b"board";
const CURSOR_BYTES: &[u8] = b"stable cursor\n";
const ASK: &[u8] = b"ask";
pub(super) const MAIN: &[u8] = b"main";
pub(super) const PROJECT: u32 = 1; // The world's ordinary seeded project.
pub(super) const PERSON: u64 = 1; // The first sign-in, by the configured owner.
// Four outer allotments share the world's ordinary project period of 1,000.
const ROOT_SPEND: u64 = 200;
const GOAL_SPEND: u64 = 20; // Each of the milestone's two goal allotments.
// Main, two copy refs, an asking goal ref and a change ref; room for new work.
const ARRIVAL_BRANCHES: u32 = 8;
const CHECK_LEFT: Duration = Duration::from_secs(120);
pub(super) const START: Wall = Wall::from_nanos(Duration::from_secs(300).as_nanos());
const QUESTION: &[u8] = b"Two people moved the same shape while offline: keep the last move, or keep both and flag it?";
const CARD_QUESTION: &[u8] = b"Which policy should we use for conflicting offline moves?";
const CHOICES: [&[u8]; 2] = [b"Keep the last move", b"Keep both and flag it"];
const ASK_FIRST: &[u8] = b"Questions that only you can answer wait on Needs you.";
const ASK_NEXT: &[u8] = b"Home also shows how many are waiting.";
pub(super) const TRANSCRIPT_ENDPOINT: &[u8] = b"openai";

pub(super) fn small_seed() -> Seed {
    let milestone = b"Offline mode".as_slice();
    let plan = b"Plan offline mode".as_slice();
    let ask = b"Where can I see questions for me?".as_slice();
    let chats = Box::new([
        SeedChat {
            name: PLAN.into(),
            kind: ChatKind::Copy,
            words: plan.into(),
            offer: Some(SeedOffer {
                way: b"milestone".as_slice().into(),
                title: milestone.into(),
                words: Box::new([]),
                accepted: true,
            }),
            conversation: conversation(&script(b"copy chat", &[b"The Offline mode plan is ready."]), plan),
            times: past(120, 45),
        },
        SeedChat {
            name: ASK.into(),
            kind: ChatKind::AskTemper,
            words: ask.into(),
            offer: None,
            conversation: conversation(&ask_script(), ask),
            times: past(50, 40),
        },
    ]);
    let mut asking = piece(
        MERGE,
        b"goal",
        b"Merge edits made offline on reconnect",
        Requester::Piece(OFFLINE.into()),
        PieceState::Asking {
            question: QUESTION.into(),
            choices: CHOICES.map(Box::from).into(),
            card_question: CARD_QUESTION.into(),
            why: b"The last move keeps one shape.".as_slice().into(),
        },
    );
    asking.spend = Some(GOAL_SPEND);
    let mut waiting =
        piece(PRESENCE, b"goal", b"Show who's offline", Requester::Piece(OFFLINE.into()), PieceState::Waiting);
    waiting.after = Box::new([MERGE.into()]);
    waiting.spend = Some(GOAL_SPEND);
    Seed {
        chats,
        pieces: Box::new([
            piece(OFFLINE, b"milestone", milestone, Requester::Chat(PLAN.into()), PieceState::Running),
            asking,
            waiting,
            cursor(Requester::Person),
        ]),
        triager: None,
        brief: None,
    }
}

pub(super) fn cursor(requester: Requester) -> SeedPiece {
    piece(
        CURSOR,
        b"change",
        b"Fix cursor jitter at high zoom",
        requester,
        PieceState::Checking {
            files: Box::new([SeedFile { path: CURSOR_PATH.into(), content: CURSOR_BYTES.into() }]),
            checks: Box::new([SeedCheck::Running { left: CHECK_LEFT }]),
        },
    )
}

pub(super) fn past(created: u64, activity: u64) -> SeedTimes {
    SeedTimes { created: Duration::from_secs(created), activity: Duration::from_secs(activity) }
}

pub(super) fn piece(name: &[u8], way: &[u8], title: &[u8], requester: Requester, state: PieceState) -> SeedPiece {
    SeedPiece {
        name: name.into(),
        way: way.into(),
        title: title.into(),
        words: Box::new([]),
        requester,
        after: Box::new([]),
        spend: None,
        conversation: Box::new([]),
        times: past(60, 2),
        state,
    }
}

pub(super) fn ask_script() -> llm::Script {
    // Match the opening of the stock Ask temper charter's system text.
    script(b"You are temper;", &[ASK_FIRST, ASK_NEXT])
}

pub(super) fn script(cue: &[u8], answers: &[&[u8]]) -> llm::Script {
    llm::Script {
        cue: cue.into(),
        pace: None,
        turns: answers
            .iter()
            .map(|text| llm::Turn {
                lines: Box::new([llm::Line::Text { text: Box::from(*text) }]),
                finish: llm::Finish::Stop,
                tokens: 16,
            })
            .collect(),
    }
}

pub(super) fn conversation(script: &llm::Script, opening: &[u8]) -> Conversation {
    let model = stock::box_model();
    let wire = temper_fake::transcript::Model {
        endpoint: TRANSCRIPT_ENDPOINT.into(),
        name: model.name,
        dialect: model.dialect,
        account: Some(fixtures::FIRST_LLM_SOURCE),
        affinity: [1; 16],
    };
    temper_fake::transcript::text_prefix(script, 1, opening, &wire).expect("first scripted text turn")
}

pub(super) struct World {
    pub(super) store: Store,
    pub(super) config: engine::Config,
    pub(super) limits: engine::Limits,
    pub(super) forge: ForgeStand,
    pub(super) site: Site,
}

fn ordinary_peer() -> ForgeStand {
    ForgeStand::with_branch_room(&[(b"org", b"repo", 2)], ARRIVAL_BRANCHES)
}

fn ordinary_world(seed: &Seed) -> World {
    world_with_forge(ordinary_peer(), seed)
}

pub(super) fn world_with_forge(forge: ForgeStand, seed: &Seed) -> World {
    world_with_adoption(forge, seed, fixtures::adoption(1), None, false)
}

pub(super) fn world_with_adoption(
    forge: ForgeStand,
    seed: &Seed,
    adoption: forge::Adoption,
    restore_page_rows: Option<u32>,
    merge_job: bool,
) -> World {
    let source = if merge_job {
        // Whiteboard's other checking pulls may need to catch up once this
        // story lands. Offer the stock merge job rather than holding them.
        use temper_engine_domain_world::forge_routes::{StoryLimits, World, box_limits};
        let limits = box_limits();
        World::configured_stock_limits_with(
            &starting::stock_defaults(),
            &stock::box_model(),
            &limits,
            StoryLimits { merge_kind: true, merge_authority: true, ..StoryLimits::default() },
        )
    } else {
        starting::unadopted()
    };
    world_with_source(forge, seed, adoption, restore_page_rows, source)
}

fn world_with_source(
    forge: ForgeStand,
    seed: &Seed,
    adoption: forge::Adoption,
    restore_page_rows: Option<u32>,
    source: temper_engine_domain_world::forge_routes::World,
) -> World {
    let (config, limits) = configuration(seed, restore_page_rows, source.restart_configuration(), source.env.limits);
    drop(source);
    seeded_world(forge, seed, adoption, config, &limits, Store::with_limits(&limits))
}

pub(super) fn configuration(
    seed: &Seed,
    restore_page_rows: Option<u32>,
    mut config: engine::Config,
    mut limits: engine::Limits,
) -> (engine::Config, engine::Limits) {
    if let Some(rows) = restore_page_rows {
        limits.loads.rows = rows;
    }
    config.core.budgets = core::settings::Budgets::Off;
    config.forges[0].mode = forge::Mode::Fake;
    config.playground = Some(playground_config(Story::widget()));
    config.kinds_stock = temper_engine_service_stock::stock::with_welcome(config.kinds_stock, true);
    let mut owner = config.core.owners[0].clone();
    owner.project = people::DEPLOYMENT;
    config.core.owners = config.core.owners.into_vec().into_iter().chain([owner]).collect();
    config.core.grants = Box::new([people::ActGrant {
        connector: config.core.connectors[0],
        may: Box::new([people::ActKind::RemoveProject, people::ActKind::RemoveAccount]),
    }]);
    limits.people.initial_owners = limits.people.initial_owners.max(2);
    limits.people.act_grants = limits.people.act_grants.max(1);
    if seed.triager.is_some() {
        let kind = forge::settings::Kind::ProjectTriager.number();
        let connector = config.core.connectors[0];
        let triager = temper_engine_service_stock::stock::kinds(&limits, connector)
            .into_iter()
            .find(|row| row.number == kind)
            .expect("stock project triager kind");
        if !config.core.kinds.iter().any(|row| row.number == kind) {
            config.core.kinds = config.core.kinds.into_vec().into_iter().chain([triager]).collect();
        }
        // The world's scripted peer serves the fixture's Sol-shaped model without a prompt cache.
        for model in &mut config.core.settings.models {
            model.cache_life_ms = 0;
        }
        for row in &mut config.core.defaults.models {
            row.model.cache_life_ms = 0;
        }
    }
    (config, limits)
}

pub(super) fn seeded_world(
    mut forge: ForgeStand,
    seed: &Seed,
    adoption: forge::Adoption,
    config: engine::Config,
    limits: &engine::Limits,
    store: Store,
) -> World {
    let mut driver = seed_project_over(store, &config, limits);
    let name = api::Read::Locate { owner: adoption.owner.clone(), name: adoption.name.clone() };
    let api::Answer::Located { repository } =
        forge.read(api::Repository { forge: adoption.forge, repository: 0 }, name)
    else {
        panic!("the fake holds the adoption's repository");
    };
    let repository = api::Repository { forge: adoption.forge, repository };
    let site = site(&driver, &config, limits, seed.triager.is_some(), adoption, repository);
    let store = driver.take_store();
    World { store, config, limits: *limits, forge, site }
}

fn seed_project(config: &engine::Config, limits: &engine::Limits) -> Driver {
    seed_project_over(Store::with_limits(limits), config, limits)
}

fn seed_project_over(store: Store, config: &engine::Config, limits: &engine::Limits) -> Driver {
    let mut driver = Driver::configured(
        store,
        [
            temper_engine_domain_world::oracle::config::copy(config),
            temper_engine_domain_world::oracle::config::copy(config),
        ],
        limits,
    );
    driver.settle();
    driver.sign_in();
    driver.settle();
    driver
}

pub(super) fn complete_site(site: &mut Site, peer: &mut ForgeStand, config: &engine::Config, limits: &engine::Limits) {
    let repository = site.repository;
    let author = config.forge.writers.iter().find(|row| row.forge == site.forge).expect("writer").author;
    let api::Answer::Permission(permission) = peer.read(repository, api::Read::Permission { user: author }) else {
        panic!("the fake reports the writer's permission");
    };
    let api::Answer::Settings(settings) = peer.read(repository, api::Read::Settings) else {
        panic!("the fake reports the merge settings");
    };
    let protection = match peer.try_read(repository, api::Read::Protection { branch: site.landing.clone() }) {
        Ok(api::Answer::Protection(Some(rule))) => forge::Protection::Rule(rule),
        Ok(api::Answer::Protection(None)) => forge::Protection::Absent,
        Err(api::Error::Forbidden) => forge::Protection::Unknown,
        other => panic!("the fake reports the branch protection: {other:?}"),
    };
    let api::Answer::Commit(head) = peer.read(repository, api::Read::Branch { branch: site.landing.clone() }) else {
        panic!("the adopted landing branch has a head");
    };
    let workflows = read_workflows(peer, repository, head, limits.forge.client.answer_bytes);
    site.adoption_facts =
        Some(forge::AdoptionFacts { permission: permission.permission, protection, settings, workflows });
}

fn read_workflows(
    peer: &mut ForgeStand,
    repository: api::Repository,
    head: api::Commit,
    max_bytes: u32,
) -> Box<[Box<[u8]>]> {
    for path in [b".forgejo/workflows".as_slice(), b".github/workflows"] {
        match peer.try_read(repository, api::Read::File { head, path: path.into(), max_bytes }) {
            Ok(api::Answer::Directory { entries, .. }) => return forge::workflow_names(&entries),
            Err(api::Error::Missing) | Ok(api::Answer::File { .. }) => {}
            other => panic!("the fake reports the workflow directory: {other:?}"),
        }
    }
    Box::default()
}

fn site(
    driver: &Driver,
    config: &engine::Config,
    limits: &engine::Limits,
    triager: bool,
    adoption: forge::Adoption,
    repository: api::Repository,
) -> Site {
    use temper_protocol_temper_dir as method;
    let shapes = config.core.defaults.templates.as_ref();
    let named: Vec<_> =
        config.core.defaults.charters.iter().filter_map(|row| Some((row.name.clone()?, row.number))).collect();
    let connector = config.core.connectors[0];
    let mut input = ways::Resolving {
        ways: None,
        stock: true,
        name: b"chat".as_slice().into(),
        source: b"stock playground".as_slice().into(),
        revision: 0,
        values: &ways::WorkValues::EMPTY,
        charters: &[],
        composed: &[],
        deployment: &named,
        shapes,
        text_bytes: limits.tasks.spec_bytes,
        requester: t::PersonAddress::Person(PERSON),
        forge: connector,
    };
    let copy = ways::resolve_chat(&input, &method::stock_chat()).expect("stock copy way");
    let mut ways = vec![copy];
    for name in [b"milestone".as_slice(), b"goal", b"change", b"land"] {
        input.name = name.into();
        let way = ways::work::offers::named(b"project", &ways::work::offers::Catalog::Stock, name).expect("stock way");
        ways.push(ways::resolve(&input, &way).expect("resolve the stock way"));
    }
    let mut authority =
        jig_domain_core_vocabulary::translate::task_authority(&config.core.seed_projects[0].policy.policy.ceiling);
    authority.budget.spend = ROOT_SPEND;
    let standing = triager.then(|| Standing {
        template: shapes
            .iter()
            .find(|row| row.number == person::ROLE_TEMPLATE)
            .expect("stock standing template")
            .clone(),
        wake: config
            .core
            .defaults
            .charters
            .iter()
            .find(|row| row.number == person::STANDING_CHARTER)
            .expect("stock standing charter")
            .wake,
        funding: person_pool(driver),
    });
    Site {
        forge: adoption.forge,
        account: fixtures::FIRST_LLM_ACCOUNT,
        host: adoption.host,
        owner: adoption.owner,
        name: adoption.name,
        adoption_facts: None,
        repository,
        project: PROJECT,
        landing: adoption.landing,
        person: PERSON,
        connector,
        settings: driver.root.settings_revision(),
        charters: 0,
        authority,
        funding: funding(driver, t::Funder::Period { project: PROJECT, period: 1 }).expect("ordinary project funding"),
        last_decision: 0,
        ask: shapes.iter().find(|row| row.number == 5).expect("stock Ask temper template").clone(),
        triager: standing,
        transcript_endpoint: stock::box_model().endpoint,
        transcript_source: Some(fixtures::FIRST_LLM_SOURCE),
        limits: limits.tasks,
        ways: ways.into_boxed_slice(),
        checking: Some(Box::new(checking_way())),
        review_charter: driver.root.forge().charters().review,
    }
}

fn person_pool(driver: &Driver) -> PersonPool {
    let (source, numbers) = core::test_access::core(driver.root.test_engine()).person_pool(PROJECT, PERSON);
    match funding(driver, source) {
        Some(record) => PersonPool::Kept(record),
        None => PersonPool::Unopened { budget: numbers.budget },
    }
}

fn funding(driver: &Driver, source: t::Funder) -> Option<t::FundingRecord> {
    let key = engine::Key::Core(core::Key::Tasks(t::Key::Ledger(source)));
    let engine::Record::Core(core::Record::Tasks(t::Stored::Ledger(funding))) = driver.store.rows.get(&key)? else {
        panic!("a ledger key names funding: {source:?}");
    };
    Some(*funding)
}

fn checking_way() -> forge::change_way::ChangeWay {
    use forge::change_way as w;
    use temper_engine_domain_forge_change::Freshness;
    w::ChangeWay {
        producer: Some(w::WayCharter::Deployment(2)),
        producer_recipe: Some(b"build".as_slice().into()),
        producer_doing: None,
        landing: w::WayRequirements { ci: true, up_to_date: true, approvals: Box::new([]) },
        gates: Box::new([w::WayGate {
            name: b"review".as_slice().into(),
            defaults: false,
            charter: w::WayCharter::Deployment(4),
            path_only: false,
            llm: None,
            blocking: true,
            freshness: Freshness::Clean,
            lens: None,
            max_verdicts: None,
            doing: None,
        }]),
        rules: Box::new([]),
        way: Some(b"change".as_slice().into()),
        priority: None,
        share: None,
    }
}

fn forge_part(peer: &mut ForgeStand, site: &Site, seed: &Seed, numbers: &Numbers, limits: &engine::Limits) -> Forged {
    let repository = site.repository;
    if seed.triager.is_some() {
        super::laid_triager::put_files(peer, repository.repository, &site.landing);
    }
    let api::Answer::Commit(home) = peer.read(repository, api::Read::Branch { branch: site.landing.clone() }) else {
        panic!("the adopted base has a head");
    };
    for chat in &seed.chats {
        if chat.kind == ChatKind::Copy {
            for marker in *b"po" {
                let branch = numbers.workspace_branch(seed, &chat.name, marker);
                create_branch(peer, repository, branch, home, limits);
            }
        }
    }
    let mut changes = Vec::new();
    for piece in &seed.pieces {
        let (files, checks) = match &piece.state {
            PieceState::Asking { .. } => {
                let branch = numbers.branch(&piece.name).expect("numbered goal branch");
                create_branch(peer, repository, branch.into(), home, limits);
                continue;
            }
            PieceState::Checking { files, checks } => (files, checks),
            PieceState::Running | PieceState::Waiting => continue,
            PieceState::Landed { .. } | PieceState::Ended { .. } => unreachable!("only the small seed is laid here"),
        };
        let [SeedCheck::Running { left }] = checks.as_ref() else {
            panic!("the small seed has a single running check")
        };
        let pending_age = piece.times.activity.as_nanos() + left.as_nanos();
        assert!(
            limits.forge.change_policy.stall.as_nanos() > pending_age,
            "the pending check ends before the stall bound"
        );
        let branch = numbers.branch(&piece.name).expect("numbered change branch");
        create_branch(peer, repository, branch.into(), home, limits);
        let mut head = home;
        for file in files {
            head = peer.advance_file(repository.repository, branch, &file.path, &file.content);
        }
        let api::Answer::Created(pull) = write(
            peer,
            repository,
            api::Write::OpenPull {
                title: piece.title.clone(),
                body: piece.words.clone(),
                head: branch.into(),
                base: site.landing.clone(),
            },
            limits,
        ) else {
            panic!("the laid branch opens a pull")
        };
        assert_eq!(
            write(
                peer,
                repository,
                api::Write::Status {
                    commit: head,
                    context: b"build".as_slice().into(),
                    check: api::Check::Pending,
                    description: Box::new([]),
                    link: Box::new([]),
                },
                limits
            ),
            api::Answer::Done
        );
        changes.push(ForgedChange { name: piece.name.clone(), head, pull, base: home, merge: None });
    }
    let repo = [site.owner.as_ref(), b"/", &site.name].concat();
    let (domain, _) = peer.laying();
    let head = domain.branch(&repo, &site.landing).expect("the laid home");
    Forged {
        home,
        landing: home,
        method_files: temper_fake::laid::method_files(domain, head),
        changes: changes.into_boxed_slice(),
    }
}

fn create_branch(
    peer: &mut ForgeStand,
    repository: api::Repository,
    branch: Box<[u8]>,
    commit: api::Commit,
    limits: &engine::Limits,
) {
    assert_eq!(
        write(peer, repository, api::Write::CreateBranch { branch, commit }, limits),
        api::Answer::Branch(api::BranchCreation::Created)
    );
}

pub(super) fn write(
    peer: &mut ForgeStand,
    repository: api::Repository,
    op: api::Write,
    limits: &engine::Limits,
) -> api::Answer {
    peer.call(Token::new(89), repository, api::Op::Write(op), &limits.forge.client);
    let [event]: [engine::Event; 1] = peer.replies().try_into().expect("one fake write terminal");
    let engine::Event::Forge(answer) = event else { panic!("a forge write answers through its connector") };
    let forge::Event::Client(skein_forge_client::Event::Answered { result: Ok(answer), .. }) = *answer else {
        panic!("the fake forge must make the laid write: {answer:?}");
    };
    answer
}

pub(super) struct Laid {
    store: Store,
    config: engine::Config,
    limits: engine::Limits,
    forge: ForgeStand,
    numbers: Numbers,
}

fn lay(world: World, seed: &Seed) -> Laid {
    let numbers = laying::number(seed, &world.store.header());
    lay_numbered(world, seed, numbers)
}

pub(super) type ForgePart = fn(&mut ForgeStand, &Site, &Seed, &Numbers, &engine::Limits) -> Forged;

fn lay_numbered(world: World, seed: &Seed, numbers: Numbers) -> Laid {
    lay_with(world, seed, numbers, forge_part, None)
}

pub(super) fn lay_fixture(world: World, seed: &Seed, forge_part: ForgePart) -> (Driver, Numbers) {
    let numbers = laying::number(seed, &world.store.header());
    open(lay_with(world, seed, numbers, forge_part, None))
}

fn lay_with(
    world: World,
    seed: &Seed,
    numbers: Numbers,
    forge_part: ForgePart,
    clock: Option<&skein_shell::Clock>,
) -> Laid {
    let World { mut store, config, limits, mut forge, mut site } = world;
    let begin = clock.map(|clock| clock.now().now);
    let forged = forge_part(&mut forge, &site, seed, &numbers, &limits);
    complete_site(&mut site, &mut forge, &config, &limits);
    let forged_at = measure(clock, begin, "forge");
    let numbers = numbers.at_site(site);
    let rows = laying::rows(seed, &numbers, &forged, START);
    let rows_at = measure(clock, forged_at, "rows");
    commit(&mut store, &numbers, rows);
    let _committed = measure(clock, rows_at, "commit");
    if clock.is_none() {
        rehearse_laying(&store, &config, &limits, START);
    }
    Laid { store, config, limits, forge, numbers }
}

// Laying writes straight to the store, outside the Driver's commit checks.
pub(super) fn rehearse_laying(store: &Store, config: &engine::Config, limits: &engine::Limits, wall: Wall) {
    temper_engine_domain_world::check::store(store, config, limits, wall, store.applied)
        .unwrap_or_else(|finding| panic!("laid seed: {finding}"));
}

pub(super) fn commit(store: &mut Store, numbers: &Numbers, rows: Box<[engine::Record]>) {
    let (deployment, _) = numbers.deployments();
    let next = deployment.commits + 1;
    commit_rows(store, next, rows);
}

pub(super) fn commit_shared(
    store: &mut Store,
    header: engine::Deployment,
    laid: temper_engine_service_vocabulary::Laid,
) {
    let mut rows = laid.rows.into_vec();
    rows.push(engine::Record::Core(core::Record::Core(core::CoreRecord::Deployment(laid.deployment))));
    commit_rows(store, header.commits + 1, rows.into_boxed_slice());
}

fn commit_rows(store: &mut Store, next: u64, rows: Box<[engine::Record]>) {
    store.submit(next, rows.into_vec().into_iter().map(engine::Write::Save).collect(), 0);
    assert_eq!(store.tick(false), Ok(Some(next)), "one ordinary commit lays the entire seed");
    assert_eq!(store.applied, next);
}

fn open(laid: Laid) -> (Driver, Numbers) {
    let Laid { store, config, limits, forge, numbers } = laid;
    (restart(store, config, &limits, forge, START), numbers)
}

pub(super) const OPEN_DEADLINE: Duration = Duration::from_secs(10);

pub(super) fn playground_config(story: Story) -> forge::PlaygroundConfig {
    forge::PlaygroundConfig { provider: 1, deadline: OPEN_DEADLINE, story }
}

pub(super) fn restart(
    store: Store,
    config: engine::Config,
    limits: &engine::Limits,
    forge: ForgeStand,
    wall: Wall,
) -> Driver {
    let mut driver = restart_disconnected(store, config, limits, forge, wall);
    connect_laid(&mut driver);
    driver
}

fn connect_laid(driver: &mut Driver) {
    driver.connect_forges();
    driver.settle();
    driver.keep_laid_playground(PROJECT);
}

pub(super) fn restart_disconnected(
    store: Store,
    config: engine::Config,
    limits: &engine::Limits,
    forge: ForgeStand,
    wall: Wall,
) -> Driver {
    let mut driver = Driver::cold(store, config, limits);
    driver.env.wall = wall;
    driver.period_sent = true;
    driver.forge = Some(forge);
    // Page the cold store while the forge is still disconnected.
    for _ in 0..200 {
        if driver.root.ready() || driver.stopped {
            break;
        }
        driver.advance(true);
    }
    assert!(
        driver.root.ready(),
        "laid restart: {:?}, phase={:?}, last load={:?}, in_flight={}, inputs={:?}",
        driver.root.start_stop(),
        driver.root.start_phase(),
        driver.loads.last(),
        driver.root.commits_in_flight(),
        driver.events.front()
    );
    driver.settle();
    driver
}

pub(super) fn lay_and_open(seed: &Seed) -> (Driver, Numbers) {
    open(lay(ordinary_world(seed), seed))
}

pub(super) fn empty_seed() -> Seed {
    Seed { chats: Box::new([]), pieces: Box::new([]), triager: None, brief: None }
}

#[test]
fn a_laid_adoption_matches_an_acted_adoption() {
    fn with_workflow() -> ForgeStand {
        let mut peer = ordinary_peer();
        peer.advance_file(2, MAIN, b".forgejo/workflows/check.yml", b"name: check\n");
        peer
    }
    let seed = empty_seed();
    let world = world_with_forge(with_workflow(), &seed);
    let key = engine::Key::Forge(forge::Key::Repository(world.site.repository));
    let mut acted = seed_project(&world.config, &world.limits);
    acted.forge = Some(with_workflow());
    acted.connect_forges();
    acted.settle();
    super::super::applications::adopt(&mut acted, fixtures::adoption(world.site.forge), 95);
    let laid = lay(world, &seed);
    assert_eq!(laid.store.rows.get(&key).expect("laid adoption"), acted.store.rows.get(&key).expect("acted adoption"));
}

fn disconnected() -> (Driver, u64) {
    let seed = empty_seed();
    open_disconnected(lay(ordinary_world(&seed), &seed))
}

fn open_disconnected(Laid { store, config, limits, forge, .. }: Laid) -> (Driver, u64) {
    let mut driver = restart_disconnected(store, config, &limits, forge, START);
    driver.sign_in();
    driver.settle();
    let sign_in = driver.session();
    (driver, sign_in)
}

#[test]
fn a_laid_playground_reads_starting_until_its_forge_connects() {
    use temper_client_domain_forge::forge::PlaygroundState;
    fn read(driver: &Driver) -> PlaygroundState {
        use temper_client_protocol_wire::v1::CEILINGS;
        let row = driver.root.playground().expect("playground read");
        let bytes = temper_engine_service_vocabulary::family::playground_answer(row, &super::widget(), &[], &CEILINGS)
            .expect("forge read encoded");
        temper_client_domain_forge::forge::family::playground(&bytes, &CEILINGS).expect("forge read decoded").state
    }
    let (mut driver, _) = disconnected();
    assert_eq!(
        row(&driver),
        Some(forge::Playground {
            state: forge::PlaygroundState::Laid,
            project: Some(PROJECT),
            forge: 1,
            account: Some(fixtures::FIRST_LLM_ACCOUNT),
        })
    );
    assert_eq!(read(&driver), PlaygroundState::Starting);
    connect_laid(&mut driver);
    assert_eq!(read(&driver), PlaygroundState::Running);
}

fn start_result(driver: &Driver, key: u8) -> Option<&forge::StartAnswer> {
    driver.delivered.iter().find_map(|value| match value {
        Delivery::Application { to, outcome: Some(engine::ApplicationAnswer::StartPlayground(answer)) }
            if *to == ReplyTo::new(Token::new(u64::from(key))) =>
        {
            Some(answer)
        }
        _ => None,
    })
}

const FIRST_START: u8 = 81;
const JOINED_START: u8 = 83;

#[test]
fn starts_join_the_laid_playground_until_the_forge_connects() {
    let (mut driver, sign_in) = disconnected();
    for key in [FIRST_START, JOINED_START] {
        application(&mut driver, sign_in, key, forge::Ask::StartPlayground, false);
        driver.settle();
        assert_eq!(start_result(&driver, key), None);
    }
    connect_laid(&mut driver);
    for key in [FIRST_START, JOINED_START] {
        assert_eq!(start_result(&driver, key), Some(&forge::StartAnswer::Running));
    }
}

#[test]
fn a_laid_start_uses_the_deadline_armed_at_open() {
    let (mut driver, sign_in) = disconnected();
    let opened = driver.env.now;
    let due = opened.saturating_add(OPEN_DEADLINE);
    driver.advance_to(opened.saturating_add(Duration::from_secs(1)));
    application(&mut driver, sign_in, FIRST_START, forge::Ask::StartPlayground, false);
    driver.settle();
    assert_eq!(start_result(&driver, FIRST_START), None);
    driver.advance_to(due);
    driver.settle();
    assert_eq!(
        start_result(&driver, FIRST_START),
        Some(&forge::StartAnswer::Failed(forge::StartFailure::NotConnected))
    );
    assert_eq!(row(&driver).expect("retryable playground").state, forge::PlaygroundState::Laid);
}

#[test]
fn resetting_a_laid_playground_removes_its_site() {
    let seed = empty_seed();
    let mut world = ordinary_world(&seed);
    // The start's dynamic forge record is removable; a configured forge is not.
    world.config.forges = Box::new([]);
    let record = forge::ForgeRecord {
        number: world.site.forge,
        state: forge::ForgeState::Kept,
        kind: forge::Kind::Forgejo,
        mode: forge::Mode::Fake,
        place: super::place(),
        bot: forge::Bot { login: b"temper".as_slice().into(), name: Box::default(), email: Box::default() },
        asked: false,
        first: None,
        person: None,
        read_only: false,
        git_program: None,
        link_client: None,
    };
    world.store.seed(Box::new([engine::Record::Forge { row: Box::new(forge::Stored::Forge(record)) }]), Box::new([]));
    let (mut driver, sign_in) = open_disconnected(lay(world, &seed));
    let site = row(&driver).expect("laid site");
    super::end(&mut driver, sign_in);
    assert_eq!(super::account_rows(&driver), [] as [&jig_domain_accounts::Stored; 0]);
    assert_eq!(driver.root.forges().rows.as_ref(), []);
    assert!(!driver.store.rows.contains_key(&engine::Key::Core(core::Key::People(people::Key::Policy(PROJECT)))));
    assert!(!driver.store.rows.values().any(|record| matches!(record, engine::Record::Forge { row }
        if matches!(row.as_ref(), forge::Stored::Forge(row) if row.number == site.forge)
            || matches!(row.as_ref(), forge::Stored::Repository(row) if row.project == PROJECT))));
}

#[test]
fn a_laid_seed_opens_as_laid() {
    let seed = small_seed();
    let (mut driver, numbers) = lay_and_open(&seed);
    assert!(!driver.stopped, "open: {:?}", driver.root.start_stop());
    assert!(driver.root.ready());
    let (before, laid) = numbers.deployments();
    let header = driver.store.header();
    for name in [PLAN, ASK, OFFLINE, MERGE, PRESENCE, CURSOR] {
        let task = task(&numbers, name);
        assert!(task > before.tasks && task <= laid.tasks && task <= header.tasks);
        let row = driver.task(task).expect("a numbered seed task is live");
        assert!(row.open_attempt().is_none(), "no open attempt at arrival");
        assert!(
            matches!(row.phase, t::Phase::Waiting | t::Phase::Active(t::Active::Idle)),
            "{name:?}: not due or running"
        );
    }
    let merge = task(&numbers, MERGE);
    let milestone = driver.task(task(&numbers, OFFLINE)).expect("the milestone is live");
    assert_eq!(milestone.delegates.as_ref(), [merge, task(&numbers, PRESENCE)]);
    assert!(!driver.task(merge).expect("the asking goal").application_delegate);
    assert!(milestone.procedure().expect("milestone gathers goals").concluded.is_some());
    let presence = driver.task(task(&numbers, PRESENCE)).expect("the dependent is live");
    assert_eq!(presence.phase, t::Phase::Waiting);
    assert!(!presence.application_delegate);
    assert_eq!(presence.dependencies.as_ref(), [merge]);
    driver.sign_in();
    driver.settle();
    check_question(&mut driver, &numbers, &seed);
    check_cursor(&mut driver, &numbers);
    check_chats(&mut driver, &numbers, &seed);
    assert!(!driver.delivered.iter().any(|out| matches!(out, Delivery::Assigned { .. })));
    let work = engine::StartWork {
        project: PROJECT,
        way: Some(b"change".as_slice().into()),
        words: b"Work after the laid seed".as_slice().into(),
        after: Box::new([]),
        values: ways::WorkValues::EMPTY,
        repository: None,
        into: None,
        from: None,
        llm: None,
    };
    let next = driver.start_work(91, work);
    assert!(next > laid.tasks);
}

#[test]
fn a_laid_chat_answers_new_words_by_its_script() {
    use super::history::{CHANNEL, connect_worker};
    use jig_domain_host::LinkUp;
    use smith_domain_session::llm::{Block, Role};
    use temper_engine_domain_world::protocol;

    const NEW_WORDS: u8 = b'A';
    const NEXT_PLACE: u32 = 2; // The conversation has one laid turn.
    let seed = small_seed();
    let (mut driver, numbers) = lay_and_open(&seed);
    let asking = task(&numbers, ASK);
    let laid_attempt = driver.task(asking).expect("laid chat").attempt;
    driver.use_service_window_text();
    connect_worker(&mut driver, 1);
    driver.sign_in();
    driver.settle();

    let message = driver.say(asking, NEW_WORDS);
    let run = driver.last_assignment();
    let chat = seed.chats.iter().find(|chat| chat.name.as_ref() == ASK).expect("Ask temper seed");
    assert_eq!(run.task, asking);
    assert!(run.attempt > laid_attempt);
    assert!(run.run.policy.resume);
    assert_eq!(run.transcript, chat.conversation);

    let (turn, model_turn) = answer_slow(&run);
    assert_eq!(turn.read, Some(Token::new(message)));
    assert!(!turn.opens_window);
    assert_eq!(model_turn.sequence, NEXT_PLACE);
    let replies: Vec<_> = model_turn.messages.iter().filter(|words| words.role == Role::Assistant).collect();
    let [reply] = replies.as_slice() else { panic!("one assistant reply: {replies:?}") };
    let [Block::Text { text, .. }] = reply.content.as_ref() else { panic!("one text block: {reply:?}") };
    assert_eq!(text.as_ref(), ASK_NEXT);

    let read_turn = reads::Read::Turn { task: asking, attempt: run.attempt, turn: turn.turn };
    let body = turn.body.clone();
    driver.send(protocol::up(
        CHANNEL,
        LinkUp::Turn { run: Token::new(asking), attempt: Token::new(run.attempt), turn },
        engine::Parts::none(),
    ));
    let answer = read(&mut driver, read_turn);
    let reads::Answer::Ended(ended) = answer else { panic!("the engine keeps the new turn: {answer:?}") };
    let reads::EndedValue::Turn(saved) = ended.value else { panic!("the engine returns the new turn: {ended:?}") };
    assert_eq!(saved.transcript, body);
}

pub(super) const SCRIPT_STEPS: u32 = 20_000; // The Smith agent world's settlement bound.

pub(super) fn scripted_agent(
    run: &engine::Assignment,
    script: llm::Script,
) -> (smith_agent_world::World, smith_agent_world::Settings, smith_protocol_channel::Endpoints) {
    let (settings, endpoints, start) = scripted_start(run);
    let agent = smith_agent_world::World::with_workspace_scripts_start(
        settings,
        temper_fake_checkout::Checkout::new(),
        Box::new([script]),
        smith_domain::Event::Start(start),
    );
    (agent, settings, endpoints)
}

pub(super) fn scripted_start(
    run: &engine::Assignment,
) -> (smith_agent_world::Settings, smith_protocol_channel::Endpoints, smith_domain::Start) {
    use skein_lib::List;
    use smith_protocol_channel::{Endpoint, Endpoints, decode_transcript, transcript_piece};

    const SEED: u64 = 191;
    let model = &run.run.policy.model;
    let endpoints = Endpoints::new(List::from_boxed(Box::new([Endpoint {
        number: model.endpoint,
        dialect: model.dialect,
        name: TRANSCRIPT_ENDPOINT.into(),
    }])));
    let mut charter = temper_engine_smith::charter(run);
    let mut settings = smith_agent_world::Settings::calm(SEED);
    // Run the assignment inside Smith's fixture ceiling, without moving either world's limits.
    charter.budget.spend = charter.budget.spend.min(settings.budget.spend);
    charter.budget.turns = charter.budget.turns.min(settings.budget.turns);
    charter.budget.time = charter.budget.time.min(settings.budget.time);
    settings.endpoint = charter.llm.endpoint.0;
    settings.window = model.window;
    settings.output = model.output;
    settings.limits.run.host_tools = u32::try_from(charter.grants.host_tools.len()).expect("host tools");
    settings.limits.run.brief_sections = u32::try_from(charter.brief.sections.len()).expect("brief sections");
    let mut start = smith_agent_world::fixture::start(charter, true);
    start.host_run = Token::new(run.task);
    start.activation = run.attempt;
    if !run.transcript.is_empty() {
        let piece = transcript_piece(&run.transcript).expect("the worker's length-framed transcript");
        let turns = u32::try_from(piece.len() / 4).expect("bound by the framed bytes");
        let limits = smith_transcript::CEILINGS;
        start.transcript = decode_transcript(&piece, turns, limits.found_hits, &limits, &endpoints)
            .expect("Smith decodes the laid turns");
    }
    start.messages = run
        .messages
        .iter()
        .map(|word| smith_domain_run::Message {
            name: Token::new(word.number),
            label: temper_engine_domain_translate::inbox_sender(word),
            text: temper_engine_domain_translate::inbox_words(run.task, word),
            finish_requested: t::finish_requested(word),
        })
        .collect();
    start.grants[0].name.account = start.charter.llm.account.expect("assigned direct credential");
    (settings, endpoints, start)
}

fn answer_slow(run: &engine::Assignment) -> (jig_domain_host::Turn, smith_domain::Turn) {
    use smith_agent_world::messages_referee::Seen;

    let (mut agent, settings, endpoints) = scripted_agent(run, ask_script());
    agent.acknowledge_each_turn();
    agent.run(SCRIPT_STEPS);
    let turns: Vec<_> =
        agent.messages_seen().iter().map(|(_, seen)| seen).filter(|seen| matches!(seen, Seen::Turn { .. })).collect();
    let [Seen::Turn { number, opens_window, read, spent, turn }] = turns.as_slice() else {
        panic!(
            "expected one new turn, got {}: {:?} ({})",
            turns.len(),
            agent.answer(),
            String::from_utf8_lossy(agent.answer_detail())
        );
    };
    let up = encode_turn(&settings, &endpoints, *number, *opens_window, *read, *spent, turn);
    (up, turn.as_ref().clone())
}

pub(super) fn encode_turn(
    settings: &smith_agent_world::Settings,
    endpoints: &smith_protocol_channel::Endpoints,
    number: u32,
    opens_window: bool,
    read: Option<Token>,
    spent: smith_domain_run::Spend,
    turn: &smith_domain::Turn,
) -> jig_domain_host::Turn {
    let capacity = smith_domain::max_turn_bytes(&settings.limits).expect("bounded turn ownership");
    let envelope = smith_host_domain::Turn {
        opens_window,
        number,
        read,
        spent: spent.units,
        body: smith_host_domain::TurnValue::new(turn.clone(), capacity).expect("the worker owns the new turn"),
    };
    jig_protocol_worker_agents::route::encode_turn(envelope, &smith_host_protocol_fixtures::small(), endpoints)
        .expect("the worker encodes the new turn")
}

#[test]
fn a_laid_change_lands_when_its_check_ends() {
    use super::{arrival, history};
    use temper_engine_domain_forge_change::State;

    let (mut driver, numbers) = lay_and_open(&small_seed());
    let cursor = task(&numbers, CURSOR);
    let row = driver.store.change(cursor).expect("laid change");
    let repository = row.repository;
    let State::Checking { head } = row.change.state else { panic!("laid cursor is checking") };
    let home = main_tip(&mut driver, repository);
    let due = driver.env.now.saturating_add(CHECK_LEFT);
    let ends = Wall::from_nanos(START.as_nanos() + CHECK_LEFT.as_nanos());
    let poll_max = driver.env.limits.forge.client.poll_max;
    let latest = due.saturating_add(poll_max);

    let before = Time::from_nanos(due.as_nanos() - 1);
    loop {
        check_cursor(&mut driver, &numbers);
        assert_eq!(main_tip(&mut driver, repository), home, "main cannot move while CI is pending");
        assert_eq!(
            driver.store.change_hot(cursor).expect("cursor's persisted state").change.state,
            State::Checking { head }
        );
        if driver.env.now == before {
            break;
        }
        let next = driver.root.next_deadline(&driver.env).unwrap_or(before).min(before);
        driver.advance_to(next);
        driver.settle();
    }

    history::connect_worker(&mut driver, 1);
    assert!(!driver.delivered.iter().any(|out| matches!(out, Delivery::Assigned { .. })));
    // Finish the check on the forge before the engine runs at this instant.
    driver.advance_to(due);
    assert_eq!(driver.env.wall, ends);
    arrival::publish_ci(&mut driver, repository, head, api::Check::Passed);
    driver.settle();

    let mut reviewed = false;
    let (merge, landed) = loop {
        if !reviewed && driver.delivered.iter().any(|out| matches!(out, Delivery::Assigned { .. })) {
            arrival::approve(&mut driver, cursor);
            reviewed = true;
        }
        let row = driver.store.change_hot(cursor).expect("cursor's persisted state");
        if let State::Landed { merge, since } = row.change.state {
            break (merge, since);
        }
        let next = driver.root.next_deadline(&driver.env).filter(|next| *next <= latest);
        let Some(next) = next else { panic!("cursor did not land within a keep poll: {:?}", row.change.state) };
        driver.advance_to(next);
        driver.settle();
    };
    assert!(reviewed, "cursor's way requires a review");
    assert!(
        (ends.as_nanos()..=ends.as_nanos() + poll_max.as_nanos()).contains(&landed.as_nanos()),
        "cursor landed at {landed:?}, not within one keep poll after {ends:?}"
    );
    assert_ne!(merge, home);
    assert_eq!(main_tip(&mut driver, repository), merge);
    let file = driver
        .forge
        .as_mut()
        .expect("fake forge")
        .read(repository, api::Read::File { head: merge, path: CURSOR_PATH.into(), max_bytes: 64 });
    let api::Answer::File { bytes, truncated: false, .. } = file else { panic!("cursor's file on main: {file:?}") };
    assert_eq!(bytes.as_ref(), CURSOR_BYTES);
}

pub(super) fn main_tip(driver: &mut Driver, repository: api::Repository) -> api::Commit {
    branch_tip(driver, repository, MAIN)
}

fn use_stock_landing_rules(world: &mut World) {
    // The scripted stock world also installs a deployment review on main. This story uses only the stock floor.
    let rules = forge::settings::Kind::DeploymentRules.number();
    world.config.kinds_stock = std::mem::take(&mut world.config.kinds_stock)
        .into_vec()
        .into_iter()
        .filter(|item| item.kind != rules)
        .collect();
}

fn give_inner_change_a_review(world: &mut World) {
    use temper_protocol_temper_dir::{read_change, write_change};

    fn change_text<'a>(ways: &'a mut [ways::Resolved], name: &[u8]) -> &'a mut Box<[u8]> {
        let way = ways.iter_mut().find(|way| way.start.as_ref() == name).expect("stock way");
        let recipe = way.recipes.recipes.iter_mut().find(|row| row.name.as_ref() == b"change").expect("change recipe");
        recipe
            .parameters
            .iter_mut()
            .find_map(|parameter| match parameter {
                t::Parameter::Bytes { name: ways::RECIPE_CHANGE, value } => Some(value),
                _ => None,
            })
            .expect("the change's recorded policy")
    }

    // The laid goal uses its milestone's recipes. Give only the inner change the stock change way's review.
    let ways = &mut world.site.ways;
    let review = read_change(change_text(ways, b"change")).expect("stock change policy").gates;
    let text = change_text(ways, b"milestone");
    let mut inner = read_change(text).expect("the delegated change's policy");
    inner.gates = review;
    *text = write_change(&inner);
}

fn land_reviewed_patch(driver: &mut Driver, task: u64, branch: &[u8], tip: api::Commit) {
    use skein_fake_forge_domain as fake;
    use temper_protocol_worker_wire::v1::{self as wire, Record as _};

    let (channel, job, repository) = driver
        .delivered
        .iter()
        .find_map(|delivery| match delivery {
            Delivery::AssignedJob { channel, job, workspace: Some(workspace) } if job.kind.0 == forge::LAND_KIND => {
                let [repository] = workspace.repositories.as_ref() else { panic!("one land checkout") };
                Some((*channel, job, repository.clone()))
            }
            _ => None,
        })
        .expect("the reviewed direct change requests the land job");
    let request = forge::jobs::land_request(&job.spec).expect("land request");
    assert_eq!((request.branch.as_ref(), request.tip), (branch, tip));
    let wire::Land::Member(member) = request.land else { panic!("the land job takes the member") };
    assert_eq!((member.change, member.combine), (task, wire::LandCombine::Squash));
    let (peer, env) = driver.forge.as_mut().expect("playground forge").laying();
    let tip = fake::commit_count(&tip).expect("fake goal tip");
    let head = fake::commit_count(&member.head).expect("fake reviewed head");
    let files = temper_engine_forge_world::landings::stack_files(peer, tip, head, env.limits.limits.commits);
    let commit = fake::commit_tree(peer, &env.limits, Some(tip), None, files, &member.squash).expect("landed tree");
    let attempt = (channel, job.run.raw(), job.attempt.raw());
    super::tours::push(driver, attempt, &repository, Some(tip), commit);
    let answer = wire::LandAnswer::Landed(wire::Commit { commit: fake::commit_bytes(commit) });
    let event = driver.protocol.answer_job(
        attempt.0,
        attempt.1,
        attempt.2,
        jig_domain_host::JobEnding::Finished {
            result: answer.encode(&wire::CEILINGS).expect("land result"),
            work: jig_domain_host::Work { left: None, saved: None },
        },
    );
    driver.send(event);
    driver.settle();
}

#[test]
fn answering_the_laid_question_lands_its_goal_and_runs_its_dependent() {
    use super::{arrival, history};
    use temper_engine_domain_world::forge_routes::{StoryLimits, World, box_limits};

    const PATCH: &[u8] = b"Keep both offline edits and flag conflicts";
    const PATCH_FILE: &[u8] = b"offline-merges"; // Disjoint from cursor's pending edit to board.
    const WORKER_SLOTS: u32 = 4; // Goal, chat, implementer and reviewer.
    let seed = small_seed();
    let source = World::configured_stock_limits_with(
        &starting::stock_defaults(),
        &stock::box_model(),
        &box_limits(),
        StoryLimits { land_job: true, ..StoryLimits::default() },
    );
    let mut world = world_with_source(ordinary_peer(), &seed, fixtures::adoption(1), None, source);
    use_stock_landing_rules(&mut world);
    give_inner_change_a_review(&mut world);
    let (mut driver, numbers) = open(lay(world, &seed));
    driver.keep_work_home(PROJECT);
    let merge = task(&numbers, MERGE);
    let presence = task(&numbers, PRESENCE);
    driver.sign_in();
    driver.settle();
    history::connect_worker_with_jobs(
        &mut driver,
        WORKER_SLOTS,
        Duration::from_secs(60),
        Box::new([temper_engine_service_vocabulary::limits::land_bound()]),
    );
    assert!(!driver.delivered.iter().any(|out| matches!(out, Delivery::Assigned { .. })));

    let [credit] = driver.task(merge).expect("asking goal").questions.as_ref() else {
        panic!("the laid goal owes one answer");
    };
    let question = credit.number;
    let card = numbers.card(MERGE).expect("laid card");
    answer_person_card(&mut driver, 96, card, CHOICES[1]);
    let chat = task(&numbers, PLAN);
    let holder = arrival::assignment(&driver, |a| a.task == chat);
    assert!(holder.messages.iter().any(|message| message.kind == t::MessageKind::DeferralMet { question }));
    arrival::relay_answer(&mut driver, chat, merge, question, std::str::from_utf8(CHOICES[1]).expect("choice"));
    driver.answer(history::CHANNEL, chat, holder.attempt, 0, t::End::Parked, engine::Parts::none());
    driver.settle();
    let run = arrival::assignment(&driver, |a| a.task == merge);
    let answer = run
        .messages
        .iter()
        .find(|word| word.kind == t::MessageKind::Answer { question })
        .expect("assignment carries the answer");
    assert_eq!(answer.words.as_ref(), CHOICES[1]);

    let inner = arrival::start_change(&mut driver, merge, 1, "recipe", PATCH);
    let row = driver.root.forge().change(inner).expect("inner change");
    let repository = row.repository;
    let branch = row.base.clone();
    assert_ne!(branch.as_ref(), MAIN);
    assert!(row.direct);
    let main = main_tip(&mut driver, repository);
    let before = branch_tip(&mut driver, repository, &branch);
    arrival::produce_file(&mut driver, inner, PATCH, PATCH_FILE, api::Check::Passed);
    assert_eq!(branch_tip(&mut driver, repository, &branch), before, "the patch waits for review");
    arrival::approve(&mut driver, inner);
    land_reviewed_patch(&mut driver, inner, &branch, before);
    let tip = branch_tip(&mut driver, repository, &branch);
    assert_landing(&driver, repository, &branch, tip, inner);
    assert_eq!(main_tip(&mut driver, repository), main);
    assert_waiting(&driver, presence);

    // The branch merge has its own check, distinct from the implementer's head.
    arrival::publish_ci(&mut driver, repository, tip, api::Check::Pending);
    // The closer reads in a fresh forge request window.
    let window = driver.env.limits.forge.client.window;
    driver.advance_to(driver.env.now.saturating_add(window));
    report_goal(&mut driver, &run, answer.number, inner);
    let landing = close_change(&driver, merge, &branch);
    assert_waiting(&driver, presence);
    assert_eq!(main_tip(&mut driver, repository), main, "main waits for the goal branch's CI");

    arrival::publish_ci(&mut driver, repository, tip, api::Check::Passed);
    let latest = driver.env.now.saturating_add(driver.env.limits.forge.client.poll_max);
    let head = loop {
        driver.settle();
        let head = main_tip(&mut driver, repository);
        if head != main {
            break head;
        }
        let next = driver.root.next_deadline(&driver.env).filter(|next| *next <= latest);
        driver.advance_to(next.expect("the close lands within one CI poll"));
    };
    assert_no_close_reviewer(&driver, landing);
    assert_landing(&driver, repository, MAIN, head, landing);
    let file = driver.forge.as_mut().expect("fake forge").read(
        repository,
        api::Read::File { head, path: PATCH_FILE.into(), max_bytes: u32::try_from(PATCH.len()).expect("patch fits") },
    );
    assert!(matches!(file, api::Answer::File { bytes, truncated: false, .. } if bytes.as_ref() == PATCH));
    assert_dependent_started_after_goal_ended(&driver, merge, presence);

    // Teardown: the unrelated pending pull would rejudge its moved base on
    // the oracle's restart. Close it without continuing the cursor story.
    person_act(
        &mut driver,
        97,
        jig_domain_contract::ops::Op::Cancel {
            task: task(&numbers, CURSOR),
            reason: b"Answer story observed".as_slice().into(),
            grace: None,
        },
    );
}

pub(super) fn assert_landing(
    driver: &Driver,
    repository: api::Repository,
    branch: &[u8],
    head: api::Commit,
    task: u64,
) {
    let log = driver.root.forge().landing_log(repository).expect("landing log");
    assert!(
        log.landings.iter().any(|entry| {
            entry.branch.as_ref() == branch && entry.commit == head && entry.changes.iter().any(|row| row.task == task)
        }),
        "T{task} landed at the tip of {}",
        String::from_utf8_lossy(branch)
    );
}

fn close_change(driver: &Driver, merge: u64, branch: &[u8]) -> u64 {
    let goal = driver.task(merge).expect("goal waiting for its closer");
    let closer = goal.closer.unwrap_or_else(|| panic!("goal closer: {:?}, {:?}", goal.phase, goal.escalation));
    let landing = driver.root.forge().closer(closer).expect("closer row").closer.landing.expect("closer's landing");
    let row = driver.root.forge().change(landing).expect("landing change");
    assert_eq!((row.goal, row.branch.as_ref(), row.base.as_ref()), (Some(merge), branch, MAIN));
    landing
}

fn assert_no_close_reviewer(driver: &Driver, landing: u64) {
    let reviewer = driver.root.forge().charters().review;
    for out in &driver.delivered {
        if let Delivery::Assigned { assignment, .. } = out
            && assignment.charter == reviewer
        {
            let requester = driver.transactions.iter().flatten().find_map(|write| match write {
                engine::Write::Save(engine::Record::Core(core::Record::Tasks(t::Stored::Live(row))))
                    if row.number == assignment.task =>
                {
                    Some(row.requester)
                }
                _ => None,
            });
            assert_ne!(requester.expect("the assigned reviewer had a live row"), t::Party::Task(landing));
        }
    }
}

pub(super) fn assert_dependent_started_after_goal_ended(driver: &Driver, goal: u64, dependent: u64) {
    use engine::{Record, Write};

    let ended = driver
        .transactions
        .iter()
        .position(|writes| {
            writes.iter().any(|write| {
                matches!(write, Write::Save(Record::Core(core::Record::Tasks(t::Stored::Ended(row))))
            if row.number == goal && matches!(row.phase, t::Phase::Ended(t::Ending::Done(_))))
            })
        })
        .expect("goal ended successfully");
    let claim = driver
        .transactions
        .iter()
        .position(|writes| {
            writes.iter().any(|write| {
                matches!(write, Write::Save(Record::Core(core::Record::Tasks(t::Stored::Live(row))))
            if row.number == dependent && row.open_attempt().is_some())
            })
        })
        .expect("dependent's first claim");
    assert!(ended <= claim, "the first assignment cannot be released before the goal's successful end commits");
    let run = super::arrival::assignment(driver, |a| a.task == dependent);
    assert_eq!(driver.task(dependent).expect("running dependent").attempt, run.attempt);
}

pub(super) fn person_act(driver: &mut Driver, key: u8, op: jig_domain_contract::ops::Op) {
    use jig_domain_contract::ops::{Act, Actor};
    use jig_domain_contract::requests::ApplicationScope;

    driver.send(engine::Event::Party(engine::PartyInput::Act {
        act: Box::new(Act::one(
            Actor::Party { reply: ReplyTo::new(Token::new(u64::from(key))), sign_in: driver.session(), key: [key; 16] },
            ApplicationScope::Project(PROJECT),
            op,
        )),
        carrying: None,
        models: Box::new([]),
        kinds: Box::new([]),
    }));
    driver.settle();
}

pub(super) fn answer_person_card(driver: &mut Driver, key: u8, card: u64, words: &[u8]) {
    use jig_domain_contract::ops::{Op, party::PersonResult};
    let revision = driver.task(card).expect("live card").revisions.person;
    person_act(
        driver,
        key,
        Op::AnswerPerson { task: card, revision, result: PersonResult::Report { words: words.into() } },
    );
}

pub(super) fn assert_waiting(driver: &Driver, presence: u64) {
    assert_eq!(driver.task(presence).expect("live dependent").phase, t::Phase::Waiting);
    assert!(
        !driver
            .delivered
            .iter()
            .any(|out| { matches!(out, Delivery::Assigned { assignment, .. } if assignment.task == presence) })
    );
}

pub(super) fn branch_tip(driver: &mut Driver, repository: api::Repository, branch: &[u8]) -> api::Commit {
    let peer = driver.forge.as_mut().expect("fake forge");
    let api::Answer::Commit(tip) = peer.read(repository, api::Read::Branch { branch: branch.into() }) else {
        panic!("{} has a tip", String::from_utf8_lossy(branch));
    };
    tip
}

fn report_goal(driver: &mut Driver, run: &engine::Assignment, answer: u64, inner: u64) {
    use temper_engine_domain_world::{host_tool::host_tool, protocol};

    const REPORT: &str = "Offline edits are kept and conflicts are flagged.";
    let result = driver
        .task(run.task)
        .expect("goal waiting for its change")
        .inbox
        .iter()
        .find(|word| word.from == t::Party::Task(inner) && matches!(word.kind, t::MessageKind::Result(_)))
        .expect("goal received its change's result")
        .number;
    // A committed turn takes the answer and the delegate's result before finishing.
    driver.send(protocol::turn(super::history::CHANNEL, run.task, run.attempt, 1, 0, Some(result), REPORT.as_bytes()));
    driver.settle();
    let input = serde_json::json!({
        "scope": {"kind": "goal", "project": PROJECT, "goal": run.task},
        "description": "report", "body": REPORT, "records": [answer],
    });
    let (answer, error) = host_tool(driver, run, 2, b"note", input.to_string().as_bytes());
    assert!(!error, "goal report: {}", String::from_utf8_lossy(&answer));
    super::arrival::finish_run(
        driver,
        run,
        t::TaskResult::Report { raised: Box::new([]), words: REPORT.as_bytes().into() },
    );
}

pub(super) fn task(numbers: &Numbers, name: &[u8]) -> u64 {
    numbers.task(name).expect("named task was allocated")
}

fn check_question(driver: &mut Driver, numbers: &Numbers, seed: &Seed) {
    let asking = seed.pieces.iter().find(|piece| piece.name.as_ref() == MERGE).expect("asking piece in the seed");
    let PieceState::Asking { question: seed_question, choices, .. } = &asking.state else {
        panic!("the seed piece is asking")
    };
    let mut words = seed_question.to_vec();
    for choice in choices {
        words.extend_from_slice(b"\nChoice: ");
        words.extend_from_slice(choice);
    }
    let plan = task(numbers, PLAN);
    let merge = driver.task(task(numbers, MERGE)).expect("asking goal");
    assert_eq!(merge.phase, t::Phase::Active(t::Active::Idle));
    let [question] = merge.questions.as_ref() else { panic!("one unanswered question") };
    assert_eq!(question.asked, t::Party::Task(plan));
    assert_eq!(question.answerer, t::Party::Task(plan));
    let holder = driver.task(plan).expect("question's holder");
    let [word] = holder.inbox.as_ref() else { panic!("one held question") };
    assert_eq!(word.number, question.number);
    assert_eq!(word.words.as_ref(), words.as_slice());
    let message = question.number;
    let answer = read(
        driver,
        reads::Read::Inbox {
            group: reads::Group::Needs,
            filter: reads::Filter { project: Some(PROJECT), goal: None },
            from: None,
        },
    );
    let reads::Answer::Page(page) = answer else { panic!("the person can read Needs you: {answer:?}") };
    let [reads::PageRow::Inbox(need)] = page.rows.as_slice() else { panic!("one need: {page:?}") };
    let card = numbers.card(MERGE).expect("numbered card");
    assert_eq!(need.object, core::documents::InboxObject::PersonTask);
    assert!(matches!(&need.task, core::documents::TaskLink::Live(chip) if chip.number == card));
    let row = driver.task(card).expect("live person task");
    assert!(row.spec.words.starts_with(CARD_QUESTION));
    assert_eq!(row.contract, t::Contract::Report { words: 4096 });
    let decision = driver
        .store
        .rows
        .values()
        .find_map(|row| match row {
            engine::Record::Forge { row } => match row.as_ref() {
                forge::Stored::Decided(d) => Some(d),
                _ => None,
            },
            engine::Record::Core(_) => None,
        })
        .expect("Needs you's passed decision");
    assert_eq!((decision.party, decision.task, decision.took), (PERSON, plan, None));
    assert_eq!(decision.question.as_ref(), CARD_QUESTION);
    assert!(decision.options.is_empty());
    assert_eq!(decision.answered.as_ref().expect("passed question").question, message);
}

fn check_cursor(driver: &mut Driver, numbers: &Numbers) {
    let cursor = task(numbers, CURSOR);
    let branch = numbers.branch(CURSOR).expect("change branch");
    let row =
        driver.root.forge().changes().find_map(|(id, row)| (*id == cursor).then_some(row)).expect("checking change");
    assert!(driver.root.forge().catching_up(row.repository.forge).is_none(), "forge has read afresh");
    let api::Answer::Commit(head) =
        driver.forge.as_mut().expect("fake forge").read(row.repository, api::Read::Branch { branch: branch.into() })
    else {
        panic!("change's branch exists");
    };
    assert_eq!(row.change.state, temper_engine_domain_forge_change::State::Checking { head });
    assert!(row.drift.is_none());
    let api::Answer::Pull(pull) = driver
        .forge
        .as_mut()
        .expect("fake forge")
        .read(row.repository, api::Read::Pull { number: row.pull.expect("saved open pull"), ci: true })
    else {
        panic!("open pull exists")
    };
    assert_eq!((pull.commit, pull.state, pull.ci), (head, api::State::Open, api::Ci::Pending));
}

fn check_chats(driver: &mut Driver, numbers: &Numbers, seed: &Seed) {
    for chat in &seed.chats {
        let task = task(numbers, &chat.name);
        let row = driver.task(task).expect("chat is live");
        assert_eq!(row.phase, t::Phase::Active(t::Active::Idle));
        let attempt = row.attempt;
        let turn = row.turn();
        let [body] = chat.conversation.as_ref() else { panic!("one seeded turn") };
        let answer = read(driver, reads::Read::Turn { task, attempt, turn });
        let reads::Answer::Ended(ended) = answer else { panic!("the engine loads the laid turn: {answer:?}") };
        let reads::EndedValue::Turn(saved) = ended.value else {
            panic!("the engine returns the opaque turn: {ended:?}")
        };
        assert_eq!(&saved.transcript, body);
    }
}

pub(super) fn read(driver: &mut Driver, read: reads::Read) -> reads::Answer {
    let token = Token::new(98);
    driver.send(engine::Event::Party(engine::PartyInput::Read {
        reply_to: ReplyTo::new(token),
        sign_in: driver.session(),
        read: Box::new(read),
    }));
    driver.settle();
    driver
        .delivered
        .iter()
        .rev()
        .find_map(|value| match value {
            Delivery::Read { reply: found, answer } if *found == ReplyTo::new(token) => Some(answer.clone()),
            _ => None,
        })
        .expect("answered person read")
}

pub(super) fn measure(clock: Option<&skein_shell::Clock>, begin: Option<Time>, layer: &str) -> Option<Time> {
    let finish = clock?.now().now;
    eprintln!("timing {layer}: wall_ns={}", finish.as_nanos() - begin?.as_nanos());
    Some(finish)
}

#[test]
#[ignore = "host timing diagnostic; not a timing assertion"]
fn laying_timing() {
    use super::laid_landed as landed;
    let mut seed = small_seed();
    super::laid_triager::add_to(&mut seed);
    time_seed("live seed with Triager", &seed, ordinary_world(&seed), forge_part);
    let seed = landed::timing_seed();
    time_seed("landed seed with Home's brief", &seed, landed::world(&seed), landed::forge_part);
}

fn time_seed(name: &str, seed: &Seed, world: World, forge: ForgePart) {
    eprintln!("{name}:");
    let deployment = world.store.header();
    let clock = skein_shell::Clock::new();
    let clock = Some(&clock);
    let begin = clock.map(|clock| clock.now().now);
    let numbers = laying::number(seed, &deployment);
    let _numbered = measure(clock, begin, "numbering");
    let laid = lay_with(world, seed, numbers, forge, clock);
    let committed = clock.map(|clock| clock.now().now);
    let (mut driver, _) = open(laid);
    let _opened_at = measure(clock, committed, "open");
    driver.keep_work_home(PROJECT);
}
