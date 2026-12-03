//! The project's whole live census under the ordinary watch rules (jig/docs/design/domain/engine/views.md, 7).

use jig_core_world::{
    Fault, fixtures, watches,
    world::{Setup, World},
};
use jig_domain_contract::{ops::Op, requests::ApplicationScope};
use jig_domain_core::{
    self as core,
    documents::{Document, ProjectSummary, SummaryGroup, SummaryOn, Watched, Window},
    engine::party::{In, Out},
};
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use jig_test_domain as root;
use skein_lib::{Duration, Token};

const PROJECT: u32 = fixtures::PROJECT;
const WATCHER: u64 = 20;

fn listen(world: &mut World, seed: u64) {
    world.watches = Some(watches::Parties::new(seed, world.store.applied, false, world.sign_in.expect("signed in")));
    watches::open(world, WATCHER, Watched::Summary { project: PROJECT });
}

fn snapshot(world: &World, watcher: u64) -> &ProjectSummary {
    let Document::Summary(value) = watches::latest(world, watcher) else { panic!("summary") };
    value
}

fn latest(world: &World) -> &ProjectSummary {
    snapshot(world, WATCHER)
}

fn names(summary: &ProjectSummary) -> Vec<(&[u8], u32)> {
    summary.names.iter().map(|name| (name.name.as_ref(), name.count)).collect()
}

fn stop(world: &mut World, key: u8, task: u64, project: u32) {
    crate::read_support::request(
        world,
        key,
        people::PartyIntent::one(
            ApplicationScope::Project(project),
            Op::Stop { task, reason: b"parked".as_slice().into() },
        ),
    );
}

#[test]
fn a_summary_counts_whole_past_the_project_query_window() {
    let seed = 12001;
    let (mut configuration, mut limits) = jig_core_world::faults::plan_fixture_with_document_rows(seed, 1);
    configuration.core.defaults.charters[0].name = Some(b"implementer".as_slice().into());
    let mut second = configuration.core.defaults.charters[0].clone();
    second.number = 2;
    second.name = Some(b"goal".as_slice().into());
    configuration.core.defaults.charters = Box::new([configuration.core.defaults.charters[0].clone(), second]);
    limits.engine.tasks.charters = 2;
    limits.engine.authority.executors = 3;
    limits.engine.tasks.executor_kinds = 3;
    limits.engine.documents.executors = 3;
    let kinds: Box<[jig_domain_authority::Executor]> = Box::new([
        jig_domain_authority::Executor::Charter(1),
        jig_domain_authority::Executor::Charter(2),
        jig_domain_authority::Executor::Procedure(1),
    ]);
    let mut rules = configuration.core.defaults.rules.clone();
    rules.ceiling.delegation.kinds.clone_from(&kinds);
    configuration.core.defaults.rules = jig_domain_authority::Domain::new(rules, limits.engine.authority)
        .expect("summary charter policy")
        .rules()
        .clone();
    let policy = &mut configuration.core.seed_projects[0].policy.policy;
    policy.ceiling.delegation.kinds.clone_from(&kinds);
    policy.roles[0].authority.delegation.kinds = kinds;
    let mut world = World::new(Setup { seed, configuration: Some(configuration), limits, ..Setup::default() });
    let parent = world.assignments[0];
    for completion in 1..=2 {
        let child = fixtures::member(&world, tasks::Executor::Agent { charter: completion }, b"run beside the parent");
        fixtures::delegate(&mut world, parent, completion, child);
    }
    assert_eq!(world.assignments.len(), 3);
    listen(&mut world, seed);
    assert_eq!(names(latest(&world)), [(b"implementer".as_slice(), 2), (b"goal".as_slice(), 1)]);
}

#[test]
fn a_summary_groups_each_first_wait_once_and_keeps_oldest_times() {
    let seed = 12002;
    let (configuration, mut limits) = crate::person_support::person_world_fixture(seed);
    limits.engine.tasks.person_stall = Duration::from_secs(60);
    limits.engine.documents.rows = 1;
    let mut world = World::new(Setup { seed, configuration: Some(configuration), limits, ..Setup::default() });
    let parent = world.assignments[0];
    let role = people::Role::Owner.number();
    let mut made = Vec::new();
    for (completion, address) in [
        tasks::PersonAddress::Role(role),
        tasks::PersonAddress::Person(fixtures::PARTY),
        tasks::PersonAddress::Person(fixtures::PARTY),
    ]
    .into_iter()
    .enumerate()
    {
        let mut child = fixtures::member(&world, tasks::Executor::Person(address), b"answer the request");
        child.authority.delegation = tasks::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 };
        let task = fixtures::delegate(&mut world, parent, u32::try_from(completion + 1).unwrap(), child);
        let wait = world.domain.core().waits(task).first.expect("person or role wait");
        made.push((task, wait.since));
        world.advance(Duration::from_secs(1));
    }
    assert_eq!(world.domain.core().waits(parent.0).first.expect("delegated party wait").task, made[0].0);
    listen(&mut world, seed);
    assert_eq!(
        latest(&world).groups.as_slice(),
        [
            SummaryGroup {
                held: false,
                on: SummaryOn::Whom(people::Whom::Person(fixtures::PARTY)),
                count: 2,
                oldest: made[1].1
            },
            SummaryGroup {
                held: false,
                on: SummaryOn::Whom(people::Whom::Role { project: PROJECT, role }),
                count: 1,
                oldest: made[0].1
            },
        ]
    );
    world.send(root::Event::Engine(core::Event::Party(In::Delivered { watcher: Token::new(WATCHER) })));
    stop(&mut world, 1, parent.0, PROJECT);
    // The placed stop at the root holds all four tasks and removes their waits.
    let oldest = [parent.0, made[0].0, made[1].0, made[2].0]
        .into_iter()
        .map(|task| fixtures::live_row(&world, task).changed)
        .min()
        .expect("held tasks");
    assert_eq!(latest(&world).groups.as_slice(), [SummaryGroup { held: true, on: SummaryOn::Other, count: 4, oldest }]);
    assert!(latest(&world).names.is_empty());
}

#[test]
fn a_summary_requires_a_role_in_the_named_project() {
    let seed = 12003;
    let (configuration, limits) = fixtures::two_projects(seed);
    let mut world = World::new(Setup { seed, configuration: Some(configuration), limits, ..Setup::default() });
    let member = fixtures::second_party(&mut world, b"project one member", people::Role::Owner);
    world.client_peer = Some(jig_core_world::client_peer::ClientPeer::routed());
    for (watcher, project) in [(WATCHER + 1, 2), (WATCHER, PROJECT)] {
        world.send(root::Event::Engine(core::Event::Party(In::Watch {
            watcher: Token::new(watcher),
            sign_in: member,
            subject: Watched::Summary { project },
            window: Window { rows: 1, after: None },
        })));
    }
    let peer = world.client_peer.as_ref().expect("watch caller");
    assert!(
        peer.delivered.iter().any(|(_, delivery)| matches!(delivery,
            root::Delivery::Party(Out::Delivery { watcher, document })
            if *watcher == Token::new(WATCHER) && matches!(document.as_ref(), Document::Summary(_))
        )),
        "{peer:?}"
    );
    assert!(peer.now.iter().any(|answer| matches!(answer,
        Out::WatchRefused { watcher, why }
        if *watcher == Token::new(WATCHER + 1) && *why == core::WatchRefusal::NotAllowed
    )));
}

#[test]
fn a_summary_is_marked_by_its_project_and_its_update_waits_for_the_commit() {
    let seed = 12004;
    let (configuration, limits) = fixtures::two_projects(seed);
    let mut world = World::new(Setup { seed, configuration: Some(configuration), limits, ..Setup::default() });
    let task = world.assignments[0].0;
    listen(&mut world, seed);
    world.send(root::Event::Engine(core::Event::Party(In::Delivered { watcher: Token::new(WATCHER) })));
    let count = |world: &World| world.watches.as_ref().unwrap().deliveries.len();
    let summary = latest(&world).clone();
    assert_eq!(count(&world), 1);
    let other = fixtures::chat(&world, 2, b"work elsewhere".as_slice().into());
    crate::read_support::request(&mut world, 1, other);
    assert!(matches!(world.people_answers.last(), Some(people::Reply::Outcome(people::Outcome::Created { .. }))));
    assert_eq!(count(&world), 1);
    assert_eq!(world.assigned.as_ref().expect("running task").task, task);
    world.store.fault(Fault::Hold { commits: 1 });
    world.turn(1, 1, None, b"a turn touches the task without changing its census");
    assert_eq!(count(&world), 1);
    let commit = world.store.release_held().expect("held commit");
    world.send(root::Event::Committed { number: commit, fill: 0 });
    assert_eq!(count(&world), 2);
    let (_, durable, _) = world.watches.as_ref().unwrap().deliveries.last().unwrap();
    assert!(*durable >= commit);
    assert_eq!(latest(&world), &summary);
}

#[test]
fn a_summary_counts_queued_running_retry_and_idle_work() {
    let seed = 12005;
    let (mut world, _, job) = super::jobs::start(seed);
    listen(&mut world, seed);
    assert_eq!(names(latest(&world)), [(b"agent".as_slice(), 1)]);
    assert_eq!((latest(&world).queued, latest(&world).idle), (1, 0));
    world.job_hello(
        Token::new(8),
        1,
        Box::new([jig_domain_link::JobBound {
            kind: jig_domain_link::JobKind(7),
            spec: 64,
            result: 32,
            deadline: Duration::from_secs(60),
        }]),
    );
    watches::open(&mut world, WATCHER + 1, Watched::Summary { project: PROJECT });
    let value = snapshot(&world, WATCHER + 1);
    assert_eq!(names(value), [(b"agent".as_slice(), 1), (b"job".as_slice(), 1)]);
    assert_eq!((value.queued, value.idle), (0, 0));
    world.park_for_message(0);
    watches::open(&mut world, WATCHER + 2, Watched::Summary { project: PROJECT });
    let value = snapshot(&world, WATCHER + 2);
    assert_eq!(fixtures::live_row(&world, world.assignments[0].0).phase, tasks::Phase::Active(tasks::Active::Idle));
    assert_eq!(names(value), [(b"job".as_slice(), 1)]);
    assert_eq!((value.queued, value.idle), (0, 1));
    let (channel, assignment) = world.jobs.last().expect("job assignment");
    world.answer_job(
        *channel,
        assignment.run,
        assignment.attempt,
        jig_domain_host::JobEnding::Failed {
            failure: jig_domain_host::JobFailure::Deadline,
            detail: Box::new([]),
            work: jig_domain_host::Work { left: None, saved: None },
        },
    );
    watches::open(&mut world, WATCHER + 3, Watched::Summary { project: PROJECT });
    let value = snapshot(&world, WATCHER + 3);
    assert!(matches!(fixtures::live_row(&world, job).phase, tasks::Phase::Active(tasks::Active::BackingOff { .. })));
    assert_eq!(value.names.len(), 0);
    assert_eq!((value.queued, value.idle), (1, 1));
}

#[test]
fn a_summary_counts_a_procedures_sign_off_wait() {
    let seed = 12006;
    let (configuration, limits) = jig_core_world::faults::plan_fixture(seed);
    let mut world = World::new(Setup { seed, configuration: Some(configuration), limits, ..Setup::default() });
    world.hold_procedures = true;
    let parent = world.assignments[0];
    let procedure = fixtures::member(&world, tasks::Executor::Procedure { connector: 1, code: 1 }, b"await sign-off");
    let procedure = fixtures::delegate(&mut world, parent, 2, procedure);
    let (step, connector, code, _) = world.procedure_inputs.last().expect("procedure input");
    world.send(root::Event::connector_up(
        *connector,
        jig_domain_contract::Up::Procedures(jig_domain_contract::procedures::Up::Step {
            task: procedure,
            step: *step,
            code: u32::from(*code),
            decision: core::ProcedureStep::new(core::StepEnd::Wait),
        }),
    ));
    let since = world.wall_time();
    world.send(root::Event::connector_up(
        1,
        jig_domain_contract::Up::Procedures(jig_domain_contract::procedures::Up::Waits {
            task: procedure,
            waits: skein_lib::List::from_boxed(Box::new([core::Reported {
                kind: core::WaitKind::SignOff,
                object: core::WaitObject::Procedure { step: 0, things: skein_lib::List::with_capacity(0) },
                bound: core::ReportedBound::Figure(core::AtBound::Overdue),
                since,
            }])),
        }),
    ));
    let sign_off = world.domain.core().waits(procedure).first.expect("sign-off wait");
    assert_eq!(sign_off.kind, core::WaitKind::SignOff);
    listen(&mut world, seed);
    assert_eq!(
        latest(&world).groups.as_slice(),
        [SummaryGroup { held: false, on: SummaryOn::SignOff, count: 1, oldest: sign_off.since },]
    );
}

#[test]
fn a_summary_counts_a_question_wait_as_other() {
    let seed = 12007;
    let mut world = crate::read_support::world(seed);
    let parent = world.assignments[0].0;
    super::task_queries::delegate_question(&mut world, parent);
    let child = world.assigned.as_ref().expect("assigned delegate").task;
    world.park_for_message(0);
    let question = world.domain.core().waits(child).first.expect("question wait");
    assert_eq!(question.kind, core::WaitKind::Question);
    listen(&mut world, seed);
    assert_eq!(
        latest(&world).groups.as_slice(),
        [SummaryGroup { held: false, on: SummaryOn::Other, count: 1, oldest: question.since },]
    );
}
