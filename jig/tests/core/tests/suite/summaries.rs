//! The project's whole live census, shared and paced (jig/docs/design/domain/engine/views.md, 7).

use jig_core_world::{
    Fault, fixtures, watches,
    world::{Setup, World},
};
use jig_domain_contract::{ops::Op, requests::ApplicationScope};
use jig_domain_core::{
    self as core,
    documents::{AgentKindMark, Document, ProjectSummary, Watched, Window},
    engine::party::{In, Out},
};
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use jig_test_domain as root;
use skein_lib::{Duration, Token, Wall};

const PROJECT: u32 = fixtures::PROJECT;
const WATCHER: u64 = 20;
const PACE: Duration = Duration::from_secs(2);

fn makings(world: &World) -> u64 {
    world.domain.core().inspection_summary_makings()
}

fn delivered(world: &World) -> usize {
    world.watches.as_ref().expect("summary watches").deliveries.len()
}

fn freeze_clock(world: &mut World) {
    let (now, wall) = world.clocks();
    world.set_clock(now, wall);
}

fn ack(world: &mut World, watcher: u64) {
    world.send(root::Event::Engine(core::Event::Party(In::Delivered { watcher: Token::new(watcher) })));
}

fn job_worker(world: &mut World) {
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
}

fn end_job(world: &mut World, ending: jig_domain_host::JobEnding) {
    let (channel, assignment) = world.jobs.last().expect("job assignment");
    world.answer_job(*channel, assignment.run, assignment.attempt, ending);
}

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

fn names(summary: &ProjectSummary) -> Vec<(&[u8], u32, u8)> {
    summary.names.iter().map(|name| (name.name.as_ref(), name.count, name.mark)).collect()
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
    configuration.core.settings.agent_kind_marks = Box::new([
        AgentKindMark { name: b"implemente".as_slice().into(), mark: 5 },
        AgentKindMark { name: b"implementer".as_slice().into(), mark: 4 },
    ]);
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
    // The exact charter name takes the override; FNV-1a of `goal` gives mark 1.
    assert_eq!(names(latest(&world)), [(b"implementer".as_slice(), 2, 4), (b"goal".as_slice(), 1, 1)]);
}

fn foot(summary: &ProjectSummary) -> [u32; 6] {
    [summary.queued, summary.idle, summary.waiting, summary.closing, summary.paused, summary.stuck]
}

fn total(summary: &ProjectSummary) -> u32 {
    summary.names.iter().map(|name| name.count).sum::<u32>() + foot(summary).iter().sum::<u32>()
}

fn budget_hold(world: &mut World, task: u64) {
    world.send(root::Event::connector_up(
        fixtures::CONNECTOR,
        jig_domain_contract::Up::Resources(jig_domain_contract::resources::Up::Hold {
            fence: None,
            task,
            why: tasks::Hold::Budget,
            source: None,
        }),
    ));
}

#[test]
fn a_core_hold_stays_stuck_when_placement_also_applies() {
    let seed = 12002;
    let mut world = crate::read_support::world(seed);
    let task = world.assignments[0].0;
    freeze_clock(&mut world);
    budget_hold(&mut world, task);
    listen(&mut world, seed);
    let row = fixtures::live_row(&world, task);
    assert!(matches!(row.phase, tasks::Phase::Held { why: tasks::Hold::Budget, .. }));
    assert_eq!(row.placed, None);
    assert!(latest(&world).names.is_empty());
    assert_eq!(foot(latest(&world)), [0, 0, 0, 0, 0, 1]);
    ack(&mut world, WATCHER);
    world.advance(PACE);
    stop(&mut world, 1, task, PROJECT);
    let row = fixtures::live_row(&world, task);
    assert!(row.placed.is_some());
    assert!(matches!(row.phase, tasks::Phase::Held { why: tasks::Hold::Budget, .. }));
    assert_eq!((makings(&world), delivered(&world)), (1, 1));
    assert_eq!(foot(latest(&world)), [0, 0, 0, 0, 0, 1]);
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
    freeze_clock(&mut world);
    listen(&mut world, seed);
    ack(&mut world, WATCHER);
    let summary = latest(&world).clone();
    world.advance(PACE);
    assert_eq!((makings(&world), delivered(&world)), (1, 1));

    let other = fixtures::chat(&world, 2, b"work elsewhere".as_slice().into());
    crate::read_support::request(&mut world, 1, other);
    assert!(matches!(world.people_answers.last(), Some(people::Reply::Outcome(people::Outcome::Created { .. }))));
    assert_eq!((makings(&world), delivered(&world)), (1, 1));

    assert_eq!(world.assigned.as_ref().expect("running task").task, task);
    world.store.fault(Fault::Hold { commits: 1 });
    world.turn(1, 1, None, b"a turn touches the task without changing its census");
    let commit = world.store.release_held().expect("held turn commit");
    world.send(root::Event::Committed { number: commit, fill: 0 });
    assert_eq!((makings(&world), delivered(&world)), (1, 1));
    assert_eq!(latest(&world), &summary);

    world.store.fault(Fault::Hold { commits: 1 });
    stop(&mut world, 2, task, PROJECT);
    assert_eq!(delivered(&world), 1);
    let commit = world.store.release_held().expect("held stop commit");
    world.send(root::Event::Committed { number: commit, fill: 0 });
    assert_eq!((makings(&world), delivered(&world)), (2, 2));
    let (_, durable, _) = world.watches.as_ref().unwrap().deliveries.last().unwrap();
    assert!(*durable >= commit);
    assert!(latest(&world).names.is_empty());
    assert!(matches!(
        fixtures::live_row(&world, task).phase,
        tasks::Phase::Held { why: tasks::Hold::Placed { .. }, .. }
    ));
    assert_eq!(foot(latest(&world)), [0, 0, 0, 0, 1, 0]);
}

#[test]
fn a_summary_counts_queued_running_retry_and_idle_work() {
    let seed = 12005;
    let (mut world, _, job) = super::jobs::start(seed);
    assert_eq!(fixtures::live_row(&world, job).phase, tasks::Phase::Active(tasks::Active::Due));
    listen(&mut world, seed);
    assert_eq!(names(latest(&world)), [(b"agent".as_slice(), 1, 3)]);
    assert_eq!((latest(&world).queued, latest(&world).idle), (1, 0));
    job_worker(&mut world);
    world.advance(PACE);
    watches::open(&mut world, WATCHER + 1, Watched::Summary { project: PROJECT });
    let value = snapshot(&world, WATCHER + 1);
    assert_eq!(names(value), [(b"agent".as_slice(), 1, 3), (b"job".as_slice(), 1, 0)]);
    assert_eq!((value.queued, value.idle), (0, 0));
    world.park_for_message(0);
    world.advance(PACE);
    watches::open(&mut world, WATCHER + 2, Watched::Summary { project: PROJECT });
    let value = snapshot(&world, WATCHER + 2);
    assert_eq!(fixtures::live_row(&world, world.assignments[0].0).phase, tasks::Phase::Active(tasks::Active::Idle));
    assert_eq!(names(value), [(b"job".as_slice(), 1, 0)]);
    assert_eq!((value.queued, value.idle), (0, 1));
    world.advance(PACE);
    end_job(
        &mut world,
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
    assert_eq!(foot(value), [1, 1, 0, 0, 0, 0]);
    // Only the agent and job count, even though the procedure is still live.
    assert_eq!(total(value), 2);
}

#[test]
fn a_procedures_sign_off_wait_does_not_count() {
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
    assert_eq!(names(latest(&world)), [(b"agent".as_slice(), 1, 3)]);
    assert_eq!(foot(latest(&world)), [0; 6]);
}

#[test]
fn a_summary_counts_a_worker_waiting_on_a_dependency() {
    let seed = 12007;
    let (configuration, limits) = jig_core_world::faults::plan_fixture(seed);
    let mut world = World::new(Setup { seed, configuration: Some(configuration), limits, ..Setup::default() });
    let parent = world.assignments[0];
    let worker = tasks::Executor::Agent { charter: 1 };
    let prerequisite = fixtures::member(&world, worker, b"finish first");
    let prerequisite = fixtures::delegate(&mut world, parent, 1, prerequisite);
    let mut dependent = fixtures::member(&world, worker, b"wait for the other delegate");
    dependent.dependencies = Box::new([core::Dependency::Existing(prerequisite)]);
    let dependent = fixtures::delegate(&mut world, parent, 2, dependent);
    assert_eq!(fixtures::live_row(&world, dependent).phase, tasks::Phase::Waiting);
    listen(&mut world, seed);
    assert_eq!(names(latest(&world)), [(b"agent".as_slice(), 2, 3)]);
    assert_eq!(foot(latest(&world)), [0, 0, 1, 0, 0, 0]);
    assert_eq!(total(latest(&world)), 3);
}

#[test]
fn a_quiet_summary_updates_at_once_then_folds_two_moves_until_two_seconds_after_making() {
    let seed = 12008;
    let (mut world, _, job) = super::jobs::start(seed);
    freeze_clock(&mut world);
    listen(&mut world, seed);
    ack(&mut world, WATCHER);
    assert_eq!(latest(&world).queued, 1);

    world.advance(PACE);
    let (made, _) = world.clocks();
    job_worker(&mut world);
    assert_eq!(world.clocks().0, made);
    assert!(matches!(fixtures::live_row(&world, job).phase, tasks::Phase::Active(tasks::Active::Running { .. })));
    assert_eq!((makings(&world), delivered(&world)), (2, 2));
    assert_eq!((latest(&world).queued, latest(&world).idle), (0, 0));
    assert_eq!(names(latest(&world)), [(b"agent".as_slice(), 1, 3), (b"job".as_slice(), 1, 0)]);
    ack(&mut world, WATCHER);

    world.advance(Duration::from_millis(500));
    world.park_for_message(0);
    world.advance(Duration::from_millis(500));
    end_job(
        &mut world,
        jig_domain_host::JobEnding::Finished {
            result: b"done".as_slice().into(),
            work: jig_domain_host::Work { left: None, saved: None },
        },
    );
    assert_eq!((makings(&world), delivered(&world)), (2, 2));
    let (now, wall) = world.clocks();
    // Wall time alone does not release the pace.
    let jumped = Wall::from_nanos(wall.as_nanos() + PACE.as_nanos());
    world.fire_due(now, jumped);
    assert_eq!((makings(&world), delivered(&world)), (2, 2));
    let deadline = made.saturating_add(PACE);
    assert_eq!(world.next_due(), Some(deadline));
    world.advance(Duration::from_nanos(Duration::from_secs(1).as_nanos() - 1));
    assert_eq!((makings(&world), delivered(&world)), (2, 2));
    world.fire_due(deadline, world.clocks().1);
    assert_eq!((makings(&world), delivered(&world)), (3, 3));
    assert!(latest(&world).names.is_empty());
    assert_eq!((latest(&world).queued, latest(&world).idle), (0, 1));
}

fn open_as(world: &mut World, watcher: u64, sign_in: u64) {
    world.send(root::Event::Engine(core::Event::Party(In::Watch {
        watcher: Token::new(watcher),
        sign_in,
        subject: Watched::Summary { project: PROJECT },
        window: Window { rows: 1, after: None },
    })));
}

fn party_snapshots(world: &World, watcher: u64) -> Vec<&ProjectSummary> {
    world
        .client_peer
        .as_ref()
        .expect("two parties")
        .delivered
        .iter()
        .filter_map(|(_, delivery)| {
            if let root::Delivery::Party(Out::Delivery { watcher: received, document }) = delivery
                && received.raw() == watcher
                && let Document::Summary(value) = document.as_ref()
            {
                Some(value)
            } else {
                None
            }
        })
        .collect()
}

#[test]
fn two_parties_share_the_paced_snapshot_until_the_last_watch_closes() {
    let (mut world, _, _) = super::jobs::start(12009);
    let first = world.sign_in.expect("first party");
    let second = fixtures::second_party(&mut world, b"another viewer", people::Role::Owner);
    world.client_peer = Some(jig_core_world::client_peer::ClientPeer::routed());
    freeze_clock(&mut world);
    let (made, _) = world.clocks();
    let other = WATCHER + 1;
    open_as(&mut world, WATCHER, first);
    job_worker(&mut world);
    open_as(&mut world, other, second);
    assert_eq!(makings(&world), 1);
    assert_eq!(party_snapshots(&world, WATCHER), party_snapshots(&world, other));
    assert_eq!(party_snapshots(&world, other)[0].queued, 1, "admission takes the snapshot even while a mark waits");
    ack(&mut world, WATCHER);
    let (_, wall) = world.clocks();
    world.fire_due(made.saturating_add(PACE), wall);
    assert_eq!(makings(&world), 2);
    assert_eq!(party_snapshots(&world, WATCHER).len(), 2);
    assert_eq!(party_snapshots(&world, other).len(), 1, "second viewer still holds its first delivery");
    ack(&mut world, other);
    assert_eq!(makings(&world), 2);
    assert_eq!(party_snapshots(&world, WATCHER), party_snapshots(&world, other));
    assert_eq!(party_snapshots(&world, other)[1].queued, 0);

    world.park_for_message(0);
    let deadline = world.clocks().0.saturating_add(PACE);
    assert_eq!(world.next_due(), Some(deadline));
    super::row_parts::close(&mut world, WATCHER);
    assert_eq!(world.next_due(), Some(deadline), "the remaining watch keeps the pace");
    super::row_parts::close(&mut world, other);
    assert_ne!(world.next_due(), Some(deadline), "ending the last watch cancels the pace");
    open_as(&mut world, WATCHER + 2, first);
    assert_eq!(makings(&world), 3);
    assert_eq!(party_snapshots(&world, WATCHER + 2)[0].idle, 1, "reopening takes a new snapshot");
}

#[test]
fn changing_a_paused_tasks_time_does_not_mark_its_summary() {
    let seed = 12010;
    let mut world = crate::read_support::world(seed);
    let task = world.assignments[0].0;
    stop(&mut world, 1, task, PROJECT);
    listen(&mut world, seed);
    ack(&mut world, WATCHER);
    let old = fixtures::live_row(&world, task).changed;

    world.advance(PACE);
    crate::read_support::request(
        &mut world,
        2,
        people::PartyIntent::one(
            ApplicationScope::Project(PROJECT),
            Op::Message { task, kind: tasks::MessageKind::Words, words: b"while still held".as_slice().into() },
        ),
    );
    let changed = fixtures::live_row(&world, task).changed;
    assert!(changed > old);
    assert_eq!((makings(&world), delivered(&world)), (1, 1));
    assert_eq!(foot(latest(&world)), [0, 0, 0, 0, 1, 0]);
}

#[test]
fn a_new_person_task_does_not_mark_the_summary() {
    let seed = 12011;
    let (configuration, limits) = crate::person_support::person_world_fixture(seed);
    let mut world = World::new(Setup { seed, configuration: Some(configuration), limits, ..Setup::default() });
    let parent = world.assignments[0];
    listen(&mut world, seed);
    ack(&mut world, WATCHER);
    let before = latest(&world).clone();

    world.advance(PACE);
    let executor = tasks::Executor::Person(tasks::PersonAddress::Person(fixtures::PARTY));
    let mut child = fixtures::member(&world, executor, b"answer the new request");
    child.authority.delegation = tasks::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 };
    let task = fixtures::delegate(&mut world, parent, 1, child);
    let wait = world.domain.core().waits(task).first.expect("person wait");
    assert_eq!(wait.kind, core::WaitKind::Party);
    assert_eq!((makings(&world), delivered(&world)), (1, 1));
    assert_eq!(latest(&world), &before);
    assert_eq!(total(&before), 1);
}

#[test]
fn closing_work_counts_until_its_host_finishes() {
    let seed = 12012;
    let mut world = crate::read_support::world(seed);
    let task = world.task();
    freeze_clock(&mut world);
    let cancel = super::parking::cancel_event(&world, task, 1);
    world.send(cancel);
    assert!(matches!(fixtures::live_row(&world, task).phase, tasks::Phase::Closing(_)));
    listen(&mut world, seed);
    assert!(latest(&world).names.is_empty());
    assert_eq!(foot(latest(&world)), [0, 0, 0, 1, 0, 0]);
    ack(&mut world, WATCHER);

    world.advance(PACE);
    world.end(tasks::End::Parked, 0);
    assert!(world.store.rows.contains_key(&root::Key::Core(core::Key::Tasks(tasks::Key::Ended(task)))));
    assert!(latest(&world).names.is_empty());
    assert_eq!(foot(latest(&world)), [0; 6]);
}

#[test]
fn preparing_work_counts_under_its_running_name() {
    let seed = 12013;
    let (configuration, limits) = jig_core_world::faults::plan_fixture(seed);
    let mut world = World::new(Setup { seed, configuration: Some(configuration), limits, ..Setup::default() });
    freeze_clock(&mut world);
    world.domain.script_workspaces();
    let ask = fixtures::chat(&world, PROJECT, b"prepare while being watched".as_slice().into());
    crate::read_support::request(&mut world, 1, ask);
    let Some(people::Reply::Outcome(people::Outcome::Created { first: task, .. })) = world.people_answers.last() else {
        panic!("chat created: {:?}", world.people_answers.last());
    };
    let task = *task;
    assert_eq!(
        world.domain.core().tasks.task(task).expect("live chat").phase,
        tasks::Phase::Active(tasks::Active::Preparing)
    );
    listen(&mut world, seed);
    assert_eq!(names(latest(&world)), [(b"agent".as_slice(), 2, 3)]);
    assert_eq!(foot(latest(&world)), [0; 6]);
    ack(&mut world, WATCHER);

    world.advance(PACE);
    let reply = world.domain.take_workspace().expect("scripted preparation");
    world.send(reply);
    assert!(matches!(fixtures::live_row(&world, task).phase, tasks::Phase::Active(tasks::Active::Running { .. })));
    assert_eq!((makings(&world), delivered(&world)), (1, 1));
}

#[test]
fn claimed_jobs_count_under_their_running_name() {
    let seed = 12014;
    let (mut world, _, job) = super::jobs::start(seed);
    freeze_clock(&mut world);
    world.store.fault(Fault::Hold { commits: 1 });
    job_worker(&mut world);
    let row = world.domain.core().tasks.task(job).expect("claimed job");
    assert!(matches!(row.phase, tasks::Phase::Active(tasks::Active::Claimed { .. })));
    listen(&mut world, seed);
    assert_eq!(delivered(&world), 0);

    let commit = world.store.release_held().expect("held claim commit");
    world.send(root::Event::Committed { number: commit, fill: 0 });
    assert_eq!(names(latest(&world)), [(b"agent".as_slice(), 1, 3), (b"job".as_slice(), 1, 0)]);
    assert_eq!(foot(latest(&world)), [0; 6]);
}
