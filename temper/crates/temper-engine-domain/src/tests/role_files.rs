//! The durable home, jig and the root share the revision and the role acts.
use super::{
    step_project_fixture::World,
    step_start_fixture::{self, StartStore},
};
use crate::{
    Config, Delivery, Domain, Event, Limits, PartyInput, PartyRequest, Record, Request, RoleAct, StoreInput,
    StoreRequest, Write,
};
use jig_domain_contract::{
    ops::{Act, Actor, Cadence, Op as PartyOp},
    requests::ApplicationScope,
};
use jig_domain_core::{self as core, engine::store as core_store, test_access};
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use skein_fake_forge_domain as fake;
use skein_forge::api::{Error, Op};
use skein_lib::{Duration, Env, List, Queue, ReplyTo, Time, Token, Wall};
use temper_engine_domain_forge as forge;
use temper_engine_step_kit::project_charters::{HOME, MAIN, PROJECT, REPOSITORY, owned_repository};
use temper_protocol_temper_dir::read_role_file;

pub(crate) const OWNER: u64 = 1;
pub(crate) const SECOND_OWNER: u64 = 2;
const OWNER_SIGN_IN: u64 = 1;
const FINDINGS_WATCH: Token = Token::new(415);
const CHARTER: &[u8] = b".temper/charters/triager.md";
pub(crate) const ROLE: &[u8] = b".temper/roles/triager.toml";
const SORTER: &[u8] = b".temper/roles/sorter.toml";
const WORDS: &[u8] = b"+++\nsettings = 'standing-role'\n+++\nLabel questions.\n";
const WORDS_B: &[u8] = b"+++\nsettings = 'standing-role'\n+++\nLabel proposals.\n";
const A: &[u8] =
    b"charter = 'triager'\nbrief = 'Sort the project notes.'\nbudget = '0.60'\ncadence = '2026-12-07T06:00Z/24h'\n";
const B: &[u8] =
    b"charter = 'triager'\nbrief = 'Sort the project findings.'\nbudget = '0.70'\ncadence = '2026-12-07T06:00Z/48h'\n";

fn configuration() -> (Config, Limits) {
    let mut limits = step_start_fixture::limits();
    limits.tasks.charters = 5;
    limits.people.act_grants = 1;
    limits.people.requests = 32;
    limits.authority.executors = 4;
    limits.tasks.executor_kinds = 4;
    limits.documents.executors = limits.tasks.executor_kinds;
    limits.tasks.inbox_bytes = 512;
    let mut config = step_start_fixture::config(7);
    let first = &config.core.defaults.charters[0];
    let mut charters = List::with_capacity(4);
    charters.push(first.clone()).unwrap();
    for (number, name) in [(13, b"standing-role".as_slice()), (14, b"triager"), (15, b"unmanaged")] {
        let mut charter = first.clone();
        charter.number = number;
        charter.name = Some(name.into());
        charter.policy.resume = true;
        charters.push(charter).unwrap();
    }
    config.core.defaults.charters = charters.into_boxed();
    let kinds = [1, 13, 14, 15].map(jig_domain_authority::Executor::Charter);
    config.core.defaults.rules.ceiling.delegation.kinds = kinds.into();
    let policy = &mut config.core.seed_projects[0].policy.policy;
    policy.ceiling.delegation.kinds = kinds.into();
    policy.roles[0].authority.delegation.kinds = kinds.into();
    config.core.grants = Box::new([people::ActGrant {
        connector: 0,
        may: Box::new([people::ActKind::MakeStanding, people::ActKind::AmendStanding, people::ActKind::Close]),
    }]);
    config.core.defaults.templates = Box::new([core::Template {
        number: 7,
        name: Some(b"standing-role".as_slice().into()),
        shown: b"Standing role".as_slice().into(),
        executor: people::TemplateExecutor::Charter(13),
        contract: tasks::Contract::Report { words: limits.tasks.result_bytes },
        shallower: 1,
        budget: jig_domain_contract::recipes::TemplateBudget::Given,
        deadline: jig_domain_contract::recipes::TemplateDeadline::None,
        tracked: None,
        flags: tasks::Flags { ended_by: tasks::EndedBy::Standing, listed: true, ..tasks::Flags::PLAIN },
        grace: None,
        llm: None,
        resources: Box::new([]),
        label: 3,
        cadence: Some(Cadence { anchor: Wall::EPOCH, period: Duration::from_secs(86_400) }),
    }]);
    (config, limits)
}

fn started(store: &mut StartStore, pending: bool) -> (Domain, Env<Limits>) {
    started_with(store, pending, configuration())
}

fn started_with(store: &mut StartStore, pending: bool, (config, limits): (Config, Limits)) -> (Domain, Env<Limits>) {
    let mut root = Domain::new(config, &limits).unwrap();
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    crate::step(&mut root, &env, Event::Restart { pending });
    store.run(&mut root, &env, false);
    (root, env)
}

fn world() -> World {
    world_with_refusal(None)
}

fn world_with_refusal(refusal: Option<RoleAct>) -> World {
    let mut store = StartStore::new();
    started(&mut store, false);
    for row in store.rows.values_mut() {
        if let Record::Core(core::Record::Core(core::CoreRecord::Deployment(header))) = row {
            header.budgets = jig_domain_contract::settings::Budgets::On;
        }
    }
    let mut repository = owned_repository(HOME.forge);
    repository.project = PROJECT;
    repository.owner = b"acme".as_slice().into();
    repository.name = b"shop".as_slice().into();
    repository.home = true;
    store.keep(Record::Forge { row: Box::new(forge::Stored::Repository(repository)) });
    store.keep(Record::Core(core::Record::People(people::Stored::Person {
        number: SECOND_OWNER,
        identity: people::Identity {
            key: people::IdentityKey { provider: 0, subject: b"second owner".as_slice().into() },
            login: Box::new([]),
            name: Box::new([]),
        },
    })));
    store.keep(Record::Core(core::Record::People(people::Stored::SignIn {
        number: OWNER_SIGN_IN,
        person: OWNER,
        expires: Wall::from_nanos(u64::MAX),
    })));
    for project in [0, PROJECT] {
        store.keep(Record::Core(core::Record::People(people::Stored::Roles {
            project,
            holdings: Box::new([
                people::Holding { person: OWNER, role: people::Role::Owner },
                people::Holding { person: SECOND_OWNER, role: people::Role::Owner },
            ]),
        })));
    }
    let (mut config, limits) = configuration();
    match refusal {
        Some(RoleAct::End) => {
            config.core.grants[0].may = Box::new([people::ActKind::MakeStanding, people::ActKind::AmendStanding]);
        }
        Some(RoleAct::Change) => {
            config.core.grants[0].may = Box::new([people::ActKind::MakeStanding, people::ActKind::Close]);
        }
        Some(RoleAct::Start) | None => {}
    }
    let (root, env) = started_with(&mut store, true, (config, limits));
    let mut world = World::with_engine(&[(CHARTER, WORDS)], root, env, store);
    world.revision_commit();
    world
}

/// Drive this world's existing store and forge replies. A cut persists jig's
/// decision but drops the acknowledgement before the application sees it.
fn settle(world: &mut World, cut: bool, fail_read: bool) -> Option<people::ActKey> {
    settle_watching(world, cut, fail_read, &mut List::uncapped())
}

fn settle_watching(
    world: &mut World,
    cut: bool,
    fail_read: bool,
    findings: &mut List<forge::Findings>,
) -> Option<people::ActKey> {
    let mut out = Queue::uncapped();
    for _ in 0..256_u32 {
        crate::release(&mut world.root, &world.env, &mut out);
        crate::release(&mut world.root, &world.env, &mut out);
        match out.pop() {
            Some(Request::Forge { call, repository, op: Op::Read(read) }) => {
                assert_eq!(repository, HOME);
                let result = if fail_read { Err(Error::Unavailable) } else { world.answer(read) };
                world.event(Event::Forge(Box::new(forge::Event::Client(skein_forge_client::Event::Answered {
                    call,
                    result,
                    cost: 1,
                    free: 0,
                    rate: None,
                }))));
            }
            Some(Request::Store(StoreRequest::Commit { number, writes })) => {
                world.store.apply(&writes);
                if cut {
                    for write in &writes {
                        if let Write::Save(Record::Core(core::Record::People(people::Stored::Acted {
                            key, act, ..
                        }))) = write
                            && let jig_domain_contract::ops::Op::MakeStanding { .. } = act.op
                        {
                            return Some(*key);
                        }
                    }
                }
                world.event(Event::Store(StoreInput::Committed { number, fill: world.store.fill }));
            }
            Some(Request::Store(StoreRequest::Load { owner, range, after, most, .. })) => {
                let (rows, next) = world.store.load(&range, after.as_ref(), most);
                world.event(Event::Store(StoreInput::Loaded { owner, rows, next }));
            }
            Some(Request::Store(StoreRequest::Engine(core_store::Out::Load {
                load,
                range: core_store::Range::Read(range),
            }))) => {
                let core::reads::Scope::Retention { .. } = range.scope else { panic!("retention read") };
                world.event(Event::Store(StoreInput::Engine(core_store::In::Loaded {
                    load,
                    result: core_store::Answer::Rows(core_store::Rows::Read { rows: Box::new([]), next: None }),
                })));
            }
            Some(Request::Party(PartyRequest::Deliver(Delivery::ForgeDocument {
                watcher: FINDINGS_WATCH,
                document,
            }))) => {
                let forge::Document::Findings(document) = *document else {
                    panic!("the findings watch got another document")
                };
                findings.push(document).unwrap();
                world.event(Event::Party(PartyInput::Delivered { watcher: FINDINGS_WATCH }));
            }
            Some(Request::Party(_)) => {}
            Some(Request::ToChild(released)) => world.event(Event::Released(released)),
            Some(other) => panic!("unexpected role output: {other:?}"),
            None => return None,
        }
    }
    panic!("role work did not settle")
}

fn revision(world: &World) -> &forge::DotTemperRevision {
    world.root.project_temper_revision(PROJECT).expect("home read")
}

fn observe(world: &mut World, cut: bool, fail_read: bool) -> Option<people::ActKey> {
    observe_watching(world, cut, fail_read, &mut List::uncapped())
}

fn observe_watching(
    world: &mut World,
    cut: bool,
    fail_read: bool,
    findings: &mut List<forge::Findings>,
) -> Option<people::ActKey> {
    let before = revision(world).observed;
    world.notice();
    for _ in 0..16_u32 {
        world.event(Event::Resume);
        let saved = settle_watching(world, cut, fail_read, findings);
        if saved.is_some() || revision(world).observed > before {
            return saved;
        }
        let next = world.root.next_deadline(&world.env).expect("the home has an outstanding observation");
        world.env.now = world.env.now.max(next);
        world.fake_env.now = world.env.now;
        crate::fire(&mut world.root, &world.env);
    }
    panic!(
        "the home's observation did not move: now {:?}, next {:?}, ready {}, admitted {}, revision {:?}",
        world.env.now,
        world.root.next_deadline(&world.env),
        world.root.ready(),
        crate::domain::admits(&world.root, &world.env.limits),
        revision(world)
    )
}

fn land(world: &mut World, path: &[u8], content: &[u8]) {
    world.advance(path, content);
    observe(world, false, false);
}

#[test]
fn a_role_write_marks_findings_with_the_files_charter_and_revision() {
    const PROVER: &[u8] = b"charter = 'checks'\nbrief = 'Sort the project notes.'\nbudget = '0.60'\n";
    let mut world = world();
    land(&mut world, b".temper/charters/checks.md", WORDS);
    let connector = world.root.config.forge_connector;
    let filter = forge::FindingsFilter::Triage { state: Some(forge::FindingState::New), mine: false };
    world.event(Event::Party(PartyInput::Watch {
        watcher: FINDINGS_WATCH,
        sign_in: OWNER_SIGN_IN,
        subject: core::documents::Watched::Application {
            scope: ApplicationScope::Project(PROJECT),
            connector,
            subject: Token::new(forge::findings_subject(PROJECT, filter).unwrap()),
        },
        window: core::documents::Window { rows: 1, after: None },
    }));
    let mut docs = List::uncapped();
    assert!(settle_watching(&mut world, false, false, &mut docs).is_none());
    let [before] = docs.as_slice() else { panic!("initial findings document: {docs:?}") };
    assert!(before.roles_from.is_none());
    assert!(before.areas_from.is_none());

    world.advance(b".temper/roles/prover.toml", PROVER);
    let mut docs = List::uncapped();
    assert!(observe_watching(&mut world, false, false, &mut docs).is_none());
    let [after] = docs.as_slice() else { panic!("role write must mark the watch: {docs:?}") };
    let row = revision(&world);
    let roles = after.roles_from.as_ref().expect("there is now a role from a file");
    assert_eq!(roles.revision, forge::AreaRevision { number: row.number, commit: row.commit.unwrap() });
    assert_eq!(
        roles.roles.as_ref(),
        &[forge::findings::RoleFrom {
            name: b"prover".as_slice().into(),
            task: row.roles.first().unwrap().task,
            charter: b"checks".as_slice().into(),
            address: None,
        }]
    );
}

fn reset(world: &mut World, tip: u64) {
    fake::reset_branch(&mut world.forge, &world.fake_env, REPOSITORY, MAIN, tip, 7).unwrap();
    observe(world, false, false);
}

fn live(world: &World, task: u64) -> &tasks::TaskRecord {
    test_access::core(&world.root.engine).tasks.task(task).expect("task is live")
}

fn assert_role(world: &World, name: &[u8], content: &[u8]) -> u64 {
    let row = revision(world);
    let mut found = None;
    for entry in &row.roles {
        if entry.name.as_ref() == name {
            found = Some(entry);
            break;
        }
    }
    let Some(entry) = found else {
        panic!("the file has no role; revision {row:?}, role refusals {:?}", world.root.role_refusals(PROJECT));
    };
    let role = read_role_file(name, content).unwrap();
    assert_eq!(entry.file, skein_lib::sha256::digest(content));
    let task = live(world, entry.task);
    assert_eq!(task.requester, tasks::Party::Person(OWNER));
    assert_eq!(task.name.as_deref(), Some(name));
    assert_eq!(task.label, 3);
    assert_eq!(task.flags.ended_by, tasks::EndedBy::Standing);
    assert_eq!(task.executor(), tasks::Executor::Agent { charter: 13 });
    assert_eq!(task.scope(), Some(&tasks::CharterRef::Project(b"triager".as_slice().into())));
    assert_eq!(task.spec.words, role.spec);
    assert_eq!(task.numbers.budget, role.budget);
    assert_eq!(task.agent().unwrap().cadence.unwrap().cadence, role.cadence.unwrap());
    entry.task
}

#[test]
fn landing_starts_a_named_role_for_the_lowest_owner_and_edits_amend_it() {
    let mut world = world();
    land(&mut world, ROLE, A);
    let task = assert_role(&world, b"triager", A);
    assert_eq!(world.root.role_file_path(PROJECT, task).as_deref(), Some(ROLE));
    land(&mut world, ROLE, B);
    assert_eq!(assert_role(&world, b"triager", B), task);
    land(&mut world, ROLE, A);
    assert_eq!(assert_role(&world, b"triager", A), task);
    land(&mut world, ROLE, B);
    assert_eq!(assert_role(&world, b"triager", B), task);
}

#[test]
fn removing_and_relanding_or_renaming_a_file_makes_another_role() {
    let mut world = world();
    let empty = world.tip();
    land(&mut world, ROLE, A);
    let old = assert_role(&world, b"triager", A);
    let original_key = made_key(&world, old);
    reset(&mut world, empty);
    settle(&mut world, false, false);
    assert!(revision(&world).roles.is_empty());
    assert!(test_access::core(&world.root.engine).tasks.task(old).is_none());
    land(&mut world, ROLE, A);
    let again = assert_role(&world, b"triager", A);
    assert_ne!(again, old);
    assert_ne!(made_key(&world, again), original_key, "the later revision derives a new start key");
    // Reset and write the new name before the next observation: one rename revision.
    fake::reset_branch(&mut world.forge, &world.fake_env, REPOSITORY, MAIN, empty, 7).unwrap();
    land(&mut world, SORTER, A);
    assert_ne!(assert_role(&world, b"sorter", A), again);
    assert!(test_access::core(&world.root.engine).tasks.task(again).is_none());
    assert_eq!(revision(&world).roles.len(), 1);
}

#[test]
fn a_fault_failed_read_or_stock_does_not_move_roles() {
    let mut world = world();
    land(&mut world, ROLE, A);
    let task = assert_role(&world, b"triager", A);
    let good = revision(&world).clone();
    land(&mut world, ROLE, b"not TOML!");
    assert!(revision(&world).refused.is_some());
    assert_eq!((revision(&world).number, &revision(&world).roles), (good.number, &good.roles));
    assert_eq!(assert_role(&world, b"triager", A), task);

    world.advance(ROLE, B);
    observe(&mut world, false, true);
    assert!(revision(&world).refused.is_some());
    assert_eq!((revision(&world).number, &revision(&world).roles), (good.number, &good.roles));
    assert_eq!(assert_role(&world, b"triager", A), task);

    let (config, mut limits) = configuration();
    limits.forge.role_budget = 1;
    (world.root, world.env) = started_with(&mut world.store, true, (config, limits));
    let forge::InForce::Stock(_) = world.root.forge.temper_in_force(PROJECT) else {
        panic!("role budget forces stock")
    };
    assert_eq!((revision(&world).number, &revision(&world).roles), (good.number, &good.roles));
    assert_eq!(assert_role(&world, b"triager", A), task);
}

fn restart(world: &mut World) {
    (world.root, world.env) = started(&mut world.store, true);
    world.fake_env.now = world.env.now;
    settle(world, false, false);
}

#[test]
fn restart_replays_an_unanswered_start_and_leaves_matching_entries_alone() {
    let mut world = world();
    land(&mut world, ROLE, A);
    let triager = assert_role(&world, b"triager", A);
    world.advance(SORTER, B);
    let key = observe(&mut world, true, false).expect("a durable start with no answer yet");
    assert_eq!(revision(&world).roles.len(), 1);
    let Some(Record::Core(core::Record::People(people::Stored::Acted {
        outcome: people::Outcome::Created { first, .. },
        ..
    }))) = world.store.rows.get(&crate::Key::Core(core::Key::People(people::Key::Acted(key))))
    else {
        panic!("saved answer")
    };
    let sorter = *first;
    restart(&mut world);
    assert_eq!(assert_role(&world, b"triager", A), triager);
    assert_eq!(assert_role(&world, b"sorter", B), sorter);
    let before = world.root.deployment().tasks;
    restart(&mut world);
    assert_eq!(assert_role(&world, b"sorter", B), sorter);
    assert_eq!(world.root.deployment().tasks, before);
    assert_eq!(acted_rows(&world), 2, "matching roles do not ask for an amendment at startup");
}

fn made_key(world: &World, task: u64) -> people::ActKey {
    for row in world.store.rows.values() {
        if let Record::Core(core::Record::People(people::Stored::Acted {
            key,
            outcome: people::Outcome::Created { first, .. },
            ..
        })) = row
            && *first == task
        {
            return *key;
        }
    }
    panic!("the made role keeps an answer under its own key");
}

fn acted_rows(world: &World) -> u32 {
    let mut count = 0_u32;
    for key in world.store.rows.keys() {
        if let crate::Key::Core(core::Key::People(people::Key::Acted(_))) = key {
            count = count.checked_add(1).expect("bounded act rows");
        }
    }
    count
}

fn party_act(key: u8, op: PartyOp) -> Act {
    Act::one(
        Actor::Party { sign_in: OWNER_SIGN_IN, key: [key; 16], reply: ReplyTo::new(Token::new(u64::from(key))) },
        ApplicationScope::Project(PROJECT),
        op,
    )
}

fn party(world: &mut World, key: u8, op: PartyOp) {
    world.event(Event::Party(PartyInput::Act {
        act: Box::new(party_act(key, op)),
        carrying: None,
        models: Box::new([]),
        kinds: Box::new([]),
    }));
    settle(world, false, false);
}

fn tasks_step(world: &mut World, event: tasks::Event) {
    let mut out = Queue::uncapped();
    tasks::step(
        &mut test_access::core_mut(&mut world.root.engine).tasks,
        &world.env.with(world.env.limits.tasks),
        event,
        &mut out,
    );
    while let Some(request) = out.pop() {
        if let tasks::Request::Save { record } = request {
            world.store.keep(Record::Core(core::Record::Tasks(record)));
        } else if let tasks::Request::Refused { problem, .. } = request {
            panic!("fixture task refused: {problem:?}");
        }
    }
}

fn jig_tasks(world: &mut World, event: tasks::Event) {
    let mut out = Queue::uncapped();
    let env = crate::limits::environment_core(&world.env);
    test_access::step_core(&mut world.root.engine, &env, test_access::CoreEvent::Tasks(event), &mut out);
    let mut decision = crate::Decision::decide(&mut world.root.journal, &world.env.limits.journal);
    super::route_requests_for_test(&mut world.root, &world.env, &mut decision, out);
    let mut now = Queue::uncapped();
    crate::domain::close(&mut world.root, &world.env, decision, &mut now);
    crate::domain::stage_now(&mut world.root, &mut now);
    settle(world, false, false);
}

fn period(world: &mut World, period: u64) {
    let next = Wall::from_nanos(86_400_000_000_000);
    world.event(Event::Party(PartyInput::Period { project: PROJECT, period, budget: 1000, next: Some(next) }));
}

fn name_amendment(name: &[u8], reason: &[u8]) -> Box<people::Amendment> {
    Box::new(people::Amendment {
        tracked: None,
        addressed: None,
        instructions: None,
        spec: None,
        wake: None,
        dependencies: None,
        authority: None,
        llm: None,
        reason: reason.into(),
        cadence: None,
        name: Some(name.into()),
    })
}

fn role_edits(task: u64, revision: u64) -> [PartyOp; 3] {
    let reason = b"Rename on duty".as_slice();
    [
        PartyOp::Amend {
            task,
            revision,
            change: jig_domain_contract::ops::Amending::People {
                amendment: name_amendment(b"on duty", reason),
                release: None,
            },
        },
        PartyOp::Cancel { task, reason: reason.into(), grace: None },
        PartyOp::Conclude { task },
    ]
}

fn file_role() -> (World, u64) {
    let mut world = world();
    land(&mut world, ROLE, A);
    let task = revision(&world).roles.first().expect("fixture file role").task;
    (world, task)
}

const SCREENED: u8 = 58;

fn enter_party(world: &mut World, op: PartyOp) {
    let mut decision = crate::Decision::decide(&mut world.root.journal, &world.env.limits.journal);
    crate::route::party_act(
        &mut world.root,
        &world.env,
        &mut decision,
        Box::new(party_act(SCREENED, op)),
        None,
        Box::default(),
        Box::default(),
    );
    super::accept_step(&mut world.root, &world.env, decision);
}

#[test]
fn party_edits_of_a_file_role_stop_at_the_entrance() {
    let (mut world, task) = file_role();
    let number = skein_lib::Decimal::of(task);
    let words = skein_lib::bytes::concat(&[
        b"task ",
        number.as_bytes(),
        b" is the role .temper/roles/triager.toml: change the file",
    ]);
    for op in role_edits(task, live(&world, task).revisions.spec) {
        enter_party(&mut world, op);
        assert!(world.root.work.is_empty(), "the act must not be sent to jig");
        let mut out = Queue::uncapped();
        crate::release(&mut world.root, &world.env, &mut out);
        let Some(Request::Party(PartyRequest::Deliver(Delivery::WebReply { to, reply }))) = out.pop() else {
            panic!("expected one local refusal")
        };
        assert_eq!(to.into_token(), Token::new(u64::from(SCREENED)));
        assert_eq!(reply, people::Reply::Refused(people::Refusal::Recipe { words: words.clone() }));
        assert!(out.is_empty());
    }
}

fn assert_party_forwarded(world: &mut World, op: PartyOp) {
    enter_party(world, op.clone());
    let Some(crate::Work::JudgedAct { input, .. }) = world.root.work.pop() else { panic!("{op:?} did not reach jig") };
    let core::Event::Party(core::engine::party::In::Act { act, .. }) = *input else {
        panic!("{op:?} moved to the wrong door: {input:?}")
    };
    assert_eq!(*act, party_act(SCREENED, op));
    assert!(world.root.work.is_empty());
}

#[test]
fn party_edits_of_a_role_without_a_file_reach_jig() {
    let mut world = world();
    let task = party_role(&mut world, 59, 15);
    for op in role_edits(task, live(&world, task).revisions.spec) {
        assert_party_forwarded(&mut world, op);
    }
}

#[test]
fn party_stop_and_release_of_a_file_role_reach_jig() {
    let (mut world, task) = file_role();
    for op in [
        PartyOp::Stop { task, reason: b"Pause on duty".as_slice().into() },
        PartyOp::Release { task, revision: live(&world, task).revisions.spec, again: None },
    ] {
        assert_party_forwarded(&mut world, op);
    }
}

/// A real declined connector act, for the approvals watch tests.
pub(crate) fn refused_role(at: RoleAct) -> (World, u64) {
    let mut world = world_with_refusal(Some(at));
    let without_role = world.tip();
    match at {
        RoleAct::Start => {
            party_role(&mut world, 59, 15);
            party(&mut world, 60, PartyOp::SetPool { person: OWNER, budget: 80 });
            land(&mut world, ROLE, A);
        }
        RoleAct::Change => {
            land(&mut world, ROLE, A);
            land(&mut world, ROLE, B);
        }
        RoleAct::End => {
            land(&mut world, ROLE, A);
            reset(&mut world, without_role);
        }
    }
    (world, without_role)
}

pub(crate) fn fund_and_retry(world: &mut World) {
    party(world, 61, PartyOp::SetPool { person: OWNER, budget: 200 });
    period(world, 2);
    settle(world, false, false);
}

pub(crate) fn remove_role_file(world: &mut World, without_role: u64) {
    reset(world, without_role);
}

#[test]
fn a_refused_start_keeps_its_reason_and_retries_at_the_next_period() {
    let mut world = world();
    let already = party_role(&mut world, 59, 15);
    party(&mut world, 60, PartyOp::SetPool { person: OWNER, budget: 80 });
    let core = test_access::core(&world.root.engine);
    assert_eq!(core.person_pool(PROJECT, OWNER).1.budget, 80);
    assert_eq!(live(&world, already).numbers.budget, 60);
    assert_eq!(core.person_pool(PROJECT, OWNER).1.reserved, 60);
    land(&mut world, ROLE, A);
    let row = revision(&world);
    assert!(
        row.roles.is_empty(),
        "pool after landing: {:?}",
        test_access::core(&world.root.engine).person_pool(PROJECT, OWNER)
    );
    assert_eq!(test_access::core(&world.root.engine).tasks.person_standing_tasks(PROJECT).as_ref(), [already]);
    let failures = world.root.role_refusals(PROJECT);
    assert_eq!(failures.len(), 1);
    let refusal = failures.as_slice()[0];
    assert_eq!(refusal.name.as_ref(), b"triager");
    assert_eq!(refusal.act, RoleAct::Start);
    assert_eq!(Some(refusal.commit), row.commit);
    assert!(refusal.words.starts_with(b"budget needs "), "{:?}", refusal.words);
    party(&mut world, 61, PartyOp::SetPool { person: OWNER, budget: 200 });
    assert!(revision(&world).roles.is_empty(), "funding alone does not retry the file");
    period(&mut world, 2);
    settle(&mut world, false, false);
    assert_role(&world, b"triager", A);
    assert!(world.root.role_refusals(PROJECT).is_empty());
}

#[test]
fn a_role_ended_elsewhere_starts_again_even_if_its_replacement_answer_is_lost() {
    let mut world = world();
    land(&mut world, ROLE, A);
    let task = assert_role(&world, b"triager", A);
    let number = revision(&world).number;
    jig_tasks(
        &mut world,
        tasks::Event::Cancel {
            by: tasks::Party::Person(OWNER),
            reply_to: ReplyTo::new(Token::new(70)),
            operation: tasks::Cancel { task, reason: b"ended elsewhere".as_slice().into(), grace: None, message: None },
        },
    );
    assert!(test_access::core(&world.root.engine).tasks.task(task).is_none());
    period(&mut world, 2);
    let key = settle(&mut world, true, false).expect("durable replacement start");
    assert_eq!(revision(&world).roles[0].task, task, "the ended task still supplies the replay key");
    let Some(Record::Core(core::Record::People(people::Stored::Acted {
        outcome: people::Outcome::Created { first, .. },
        ..
    }))) = world.store.rows.get(&crate::Key::Core(core::Key::People(people::Key::Acted(key))))
    else {
        panic!("saved replacement")
    };
    let replacement = *first;
    restart(&mut world);
    assert_eq!(revision(&world).number, number);
    assert_ne!(replacement, task);
    assert_eq!(assert_role(&world, b"triager", A), replacement);
    assert_eq!(test_access::core(&world.root.engine).tasks.person_standing_tasks(PROJECT).as_ref(), [replacement]);
}

fn party_role(world: &mut World, key: u8, charter: u32) -> u64 {
    let mut member = jig_test_profile::fixtures::people_member(b"a person's role", 60);
    member.flags.ended_by = people::EndedBy::Standing;
    member.executor = people::TaskExecutor::Agent { charter };
    member.label = 3;
    member.authority.spend = 60;
    member.budget = people::Budget::Named;
    member.contract = people::Contract::Report { words: world.env.limits.tasks.result_bytes };
    party(world, key, PartyOp::Create { batch: jig_domain_contract::ops::Batch::People(Box::new([member])) });
    let task = world.root.deployment().tasks;
    assert_eq!(live(world, task).executor(), tasks::Executor::Agent { charter });
    task
}

#[test]
fn takes_over_the_lowest_live_role_by_binding_name_and_keeps_its_person_and_name() {
    let mut world = world();
    let first = party_role(&mut world, 71, 14);
    let unrelated = party_role(&mut world, 72, 15);
    let other = live(&world, unrelated).clone();
    let name = b"weekend triager".as_slice();
    let amendment = name_amendment(name, b"Name the role");
    let spec_revision = live(&world, first).revisions.spec;
    party(
        &mut world,
        73,
        PartyOp::Amend {
            task: first,
            revision: spec_revision,
            change: jig_domain_contract::ops::Amending::People { amendment, release: None },
        },
    );
    land(&mut world, ROLE, A);
    assert_eq!(revision(&world).roles[0].task, first);
    let row = live(&world, first);
    assert_eq!(row.requester, tasks::Party::Person(OWNER));
    assert_eq!(row.name.as_deref(), Some(name));
    assert_eq!(row.executor(), tasks::Executor::Agent { charter: 13 });
    assert_eq!(row.scope(), Some(&tasks::CharterRef::Project(b"triager".as_slice().into())));
    assert_eq!(row.spec.words.as_ref(), b"Sort the project notes.");
    assert_eq!(live(&world, unrelated), &other);
    assert!(world.root.role_file_path(PROJECT, unrelated).is_none());
}

#[test]
fn a_charter_only_edit_moves_the_role_to_the_new_words_without_a_role_act() {
    let mut world = world();
    land(&mut world, ROLE, A);
    let task = assert_role(&world, b"triager", A);
    let old = revision(&world).clone();
    land(&mut world, CHARTER, WORDS_B);
    let row = revision(&world);
    assert!(row.number > old.number);
    assert_eq!(row.roles, old.roles);
    assert_eq!(live(&world, task).charters, row.number);
    let set = test_access::core(&world.root.engine).project_charter_set(PROJECT, row.number).unwrap();
    assert_eq!(set.named(b"triager").unwrap().instructions.as_ref(), b"Label proposals.");
    assert_eq!(
        test_access::standing_run_instructions(&world.root.engine, task, tasks::Reasons::CADENCE).as_ref(),
        b"Label proposals."
    );
    assert_eq!(assert_role(&world, b"triager", A), task);
}

fn number(world: &mut World, family: core::Family) -> u64 {
    core::fresh(&mut test_access::core_mut(&mut world.root.engine).counters, family).unwrap()
}

fn set_now(world: &mut World, task: u64) -> crate::Key {
    use jig_domain_notes as notes;
    let scope = notes::Scope::Goal { project: PROJECT, goal: task };
    let name = number(world, core::Family::Message);
    let live_attempt = live(world, task).attempt;
    let mut out = Queue::uncapped();
    notes::step(
        &mut test_access::core_mut(&mut world.root.engine).notes,
        &world.env.with(world.env.limits.notes),
        notes::Event::Write {
            owner: Token::new(1),
            entry: notes::New {
                name,
                scope: scope.clone(),
                description: b"now".as_slice().into(),
                body: b"Sorting the inbox.\nOne finding left.".as_slice().into(),
                references: List::with_capacity(0),
                author: notes::Author::Task { task, attempt: live_attempt },
            },
            recalled: None,
        },
        &mut out,
    );
    let mut key = None;
    while let Some(request) = out.pop() {
        if let notes::Request::Load { owner, range: notes::Range::Lines { .. } | notes::Range::Entry { .. } } = request
        {
            notes::step(
                &mut test_access::core_mut(&mut world.root.engine).notes,
                &world.env.with(world.env.limits.notes),
                notes::Event::Loaded { owner, rows: notes::Rows { records: List::with_capacity(0) }, more: false },
                &mut out,
            );
        } else if let notes::Request::Save { record } = request {
            let row = Record::Core(core::Record::Notes(record));
            if let crate::Key::Core(core::Key::Notes(notes::Key::Entry { .. })) = row.key() {
                key = Some(row.key());
            }
            world.store.keep(row);
        } else if let notes::Request::Refused { why, .. } = request {
            panic!("fixture note refused: {why:?}");
        }
    }
    key.expect("Now note kept")
}

#[test]
fn a_file_amendment_keeps_now_and_ends_the_open_session() {
    let mut world = world();
    land(&mut world, ROLE, A);
    let task = assert_role(&world, b"triager", A);
    let attempt = number(&mut world, core::Family::Run);
    for event in [
        tasks::Event::Prepare { reply_to: ReplyTo::new(Token::new(1)), task },
        tasks::Event::Claim {
            reply_to: ReplyTo::new(Token::new(2)),
            task,
            attempt,
            resumed: false,
            budget: 1,
            session_end: None,
            fresh: None,
            account: None,
            reasons: tasks::Reasons::FIRST,
            offered: tasks::Reasons::ALL,
            writes: Box::new([]),
            sources: None,
        },
        tasks::Event::Started { task, attempt },
    ] {
        tasks_step(&mut world, event);
    }
    assert_eq!(live(&world, task).session().unwrap().first, attempt);
    let now = set_now(&mut world, task);
    let note = world.store.rows[&now].clone();
    land(&mut world, ROLE, B);
    assert_eq!(assert_role(&world, b"triager", B), task);
    assert!(live(&world, task).session().is_none());
    assert_eq!(world.store.rows[&now], note);
    let mut rules = false;
    for row in world.store.rows.values() {
        if let Record::Core(core::Record::Tasks(tasks::Stored::Activity(row))) = row
            && row.task == task
            && let tasks::Line::SessionEnded { end: tasks::SessionEnd::Rules, .. } = row.line
        {
            rules = true;
        }
    }
    assert!(rules, "the open session ended at Rules");
}

#[test]
fn removing_the_file_moves_the_role_delegate_and_its_question_to_the_owner() {
    let mut world = world();
    let empty = world.tip();
    land(&mut world, ROLE, A);
    let task = assert_role(&world, b"triager", A);
    let child = number(&mut world, core::Family::Task);
    let mut new = super::funded_task(
        child,
        PROJECT,
        tasks::Executor::Agent { charter: 13 },
        live(&world, task).authority.clone(),
    );
    new.funder = tasks::Funder::Task(task);
    new.numbers.budget = 10;
    new.authority.budget.spend = 10;
    tasks_step(
        &mut world,
        super::plain_task_batch(ReplyTo::new(Token::new(3)), tasks::Party::Task(task), Box::new([new])),
    );
    assert_eq!(live(&world, child).funder, tasks::Funder::Task(task));
    let question = number(&mut world, core::Family::Message);
    jig_tasks(
        &mut world,
        tasks::Event::Message {
            reply_to: ReplyTo::new(Token::new(4)),
            project: PROJECT,
            operation: tasks::Message {
                task,
                word: tasks::Word {
                    number: question,
                    from: tasks::Party::Task(child),
                    kind: tasks::MessageKind::Question,
                    forced: false,
                    words: b"Continue?".as_slice().into(),
                    at: Wall::EPOCH,
                    hits: 1,
                    eligible: true,
                    each: false,
                    passed: None,
                },
            },
        },
    );
    assert_eq!(live(&world, child).questions[0].answerer, tasks::Party::Task(task));
    reset(&mut world, empty);
    settle(&mut world, false, false);
    assert!(revision(&world).roles.is_empty());
    assert!(test_access::core(&world.root.engine).tasks.task(task).is_none());
    let row = live(&world, child);
    assert_eq!(row.requester, tasks::Party::Person(OWNER));
    let tasks::Funder::Pool { project: PROJECT, person: OWNER, .. } = row.funder else {
        panic!("owner funds the moved delegate")
    };
    assert_eq!(row.questions[0].answerer, tasks::Party::Person(OWNER));
    let mut in_inbox = false;
    let core_env = crate::limits::environment_core(&world.env);
    for entry in &test_access::core(&world.root.engine).waiting_entries(&core_env.limits, row) {
        in_inbox |= entry.whom == people::Whom::Person(OWNER)
            && entry.kind == (people::EntryKind::Question { message: question });
    }
    assert!(in_inbox, "the owner's inbox has the question");
    party(
        &mut world,
        75,
        PartyOp::Message {
            task: child,
            kind: jig_domain_contract::ops::MessageKind::Answer { question },
            words: b"Continue.".as_slice().into(),
        },
    );
    let row = live(&world, child);
    assert!(row.questions.is_empty());
    let mut answered = false;
    for word in &row.inbox {
        answered |= word.kind == (tasks::MessageKind::Answer { question }) && word.words.as_ref() == b"Continue.";
    }
    assert!(answered, "the delegate receives the owner's answer");
}
