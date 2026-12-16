//! Procedure-only job admission (jig/docs/design/domain/engine/executors.md, 5).
use jig_core_kit::jobs::delegate_step;
pub(super) use jig_core_kit::jobs::{bound, finished, hello_hosting_on};
use jig_core_world::{
    fixtures::{delegate, job_world, live_row, member},
    reads,
    world::{Cut, World},
};
use jig_domain_authority as authority;
use jig_domain_contract as jig;
use jig_domain_contract::ops;
use jig_domain_core::{self as core, documents, engine};
use jig_domain_fleet as fleet;
use jig_domain_host as host;
use jig_domain_link::JobKind;
use jig_domain_tasks as tasks;
use jig_test_connector as connector;
use jig_test_domain as root;
use skein_lib::{Duration, Queue, ReplyTo, Token};

fn job(world: &World, kind: u32, bytes: usize, seconds: u64) -> core::Delegate {
    jig_core_world::fixtures::job(world, kind, vec![0; bytes].into_boxed_slice(), Duration::from_secs(seconds))
}

fn no_child(world: &World, task: u64) {
    assert!(live_row(world, task).delegates.is_empty());
    let record = connector::Record::ProcedureDelegateOutcome {
        task,
        step: world.procedure_inputs.last().expect("procedure input").0,
        child: None,
        revisions: Box::new([]),
    };
    assert_eq!(
        world.store.rows.get(&root::Key::Connector { number: 1, key: record.key() }),
        Some(&root::Record::Connector { number: 1, record })
    );
}

// Inspect the core's refusal before the root translates its diagnostics into the
// connector's refusal vocabulary, then deliver the same refused step through the root.
fn decide(world: &mut World, task: u64, child: core::Delegate) -> jig_domain_contract::ops::Refused {
    let event = delegate_step(world, task, child.clone());
    let env = world.env().with(world.env().limits.engine);
    let mut requests = Queue::uncapped();
    engine::step(world.domain.engine_mut(), &env, event, &mut requests);
    let Some(core::Request::Ask(
        jig::Connector(1),
        jig::Ask::Procedures(jig::procedures::Ask::StepRefused { task: named, why, .. }),
    )) = requests.pop()
    else {
        panic!("step refusal ask from the procedure's connector: {requests:?}");
    };
    assert_eq!(named, task);
    assert!(requests.is_empty());
    let event = delegate_step(world, task, child);
    world.send(root::Event::Engine(event));
    no_child(world, task);
    why
}

fn refused(why: &jig_domain_contract::ops::Refused, task: u64, expected: tasks::Refusal) {
    assert_eq!(
        why,
        &jig_domain_contract::ops::Refused {
            at: None,
            why: jig_domain_contract::ops::Why::Problem(tasks::Problem {
                task: Some(task),
                why: expected,
                blocked_by: None,
                recipe: None,
                capacity: None,
                deferral: None,
            })
        }
    );
}

/// An undeclared kind refuses the whole step (jig/docs/design/domain/engine/executors.md, 5).
#[test]
fn a_procedures_job_of_an_undeclared_kind_is_refused_and_its_procedure_told() {
    let (mut world, procedure) = job_world(901, true);
    let child = job(&world, 9, 64, 60);
    refused(&decide(&mut world, procedure, child), procedure, tasks::Refusal::Executor);
}

fn named_job(world: &World, worker: u32) -> core::Delegate {
    let mut child = job(world, 7, 64, 60);
    child.spec.job.as_mut().expect("job spec").worker = Some(worker);
    child
}

/// The job's worker must have a current setting (jig/docs/design/domain/engine/fleet.md, 2).
#[test]
fn a_procedures_job_naming_an_unconfigured_worker_is_refused() {
    use jig_core_world::fixtures::{job_procedure, job_setup};

    let mut setup = job_setup(914, true, jig_protocol_store::OwnerSets::NONE, None);
    let config = setup.configuration.as_mut().expect("job configuration");
    config.core.defaults.workers = Box::new([config.core.defaults.workers[0].clone()]);
    let mut world = World::new(setup);
    let procedure = job_procedure(&mut world, true);
    let child = named_job(&world, 2);
    refused(&decide(&mut world, procedure, child), procedure, tasks::Refusal::Spec);
}

/// Withdrawal keeps the worker's number but makes it unavailable to a new job
/// (jig/docs/design/domain/engine/fleet.md, 2).
#[test]
fn a_procedures_job_naming_a_withdrawn_worker_is_refused() {
    use crate::settings_support::{change, changed};
    use core::settings::{Edit, Item, Setting};
    use jig_core_world::client_peer::ClientPeer;

    let (mut world, procedure) = job_world(915, true);
    world.client_peer = Some(ClientPeer::default());
    let signed = world.sign_in.expect("owner signed in");
    let against = world.domain.settings().newest();
    let setting = Setting::Worker(2);
    let reply = change(&mut world, signed, 92, against, Box::new([Item { setting, edit: Edit::Removed }]));
    changed(&reply, against + 1);
    assert!(world.domain.settings().value(setting).unwrap().as_worker().unwrap().withdrawn);
    let child = named_job(&world, 2);
    refused(&decide(&mut world, procedure, child), procedure, tasks::Refusal::Spec);
}

/// A current worker's setting number is kept as part of the task spec
/// (jig/docs/design/domain/engine/fleet.md, 2).
#[test]
fn a_procedures_job_keeps_its_current_workers_number() {
    let (mut world, procedure) = job_world(916, true);
    let event = delegate_step(&world, procedure, named_job(&world, 1));
    world.send(root::Event::Engine(event));
    let [task] = live_row(&world, procedure).delegates.as_ref() else { panic!("a job was made") };
    assert_eq!(live_row(&world, *task).spec.job.as_ref().unwrap().worker, Some(1));
}

/// Each kind's spec and deadline are bounded (jig/docs/design/domain/engine/executors.md, 5).
#[test]
fn a_procedures_job_past_its_kinds_bounds_is_refused() {
    let (mut world, procedure) = job_world(902, true);
    let child = job(&world, 7, 65, 60);
    refused(&decide(&mut world, procedure, child), procedure, tasks::Refusal::Spec);
    let child = job(&world, 7, 64, 61);
    refused(&decide(&mut world, procedure, child), procedure, tasks::Refusal::Spec);
}

fn without_job_delegation(world: &mut World, procedure: u64) {
    let mut authority = live_row(world, procedure).authority.clone();
    authority.delegation.kinds = Box::new([]);
    let run = world.assignments[0];
    world.send(world.run_act(
        core::CallKey { task: run.0, attempt: run.1, completion: 2, position: 0 },
        ReplyTo::new(Token::new(9002)),
        ops::Op::Amend {
            task: procedure,
            revision: 0,
            change: ops::Amending::Tasks {
                amendment: Box::new(tasks::Amendment {
                    authority: Some(authority),
                    ..jig_test_profile::fixtures::unchanged(b"")
                }),
                keep_parameters: false,
            },
        },
        None,
    ));
    assert!(live_row(world, procedure).authority.delegation.kinds.is_empty());
}

fn denied(why: jig_domain_contract::ops::Refused, expected: authority::Answer, source: authority::Source) {
    let jig_domain_contract::ops::Refused { at: None, why: jig_domain_contract::ops::Why::Denied { answer, findings } } =
        why
    else {
        panic!("authority denial: {why:?}")
    };
    assert_eq!(answer, expected);
    assert!(
        findings.contains(&authority::Finding::Executor { source, executor: Some(tasks::AuthorityExecutor::Job(7)) })
    );
}

/// A task may propose a kind covered by its ceilings (jig/docs/design/domain/engine/executors.md, 5;
/// jig/docs/design/domain/authority-checks.md, 1.1).
#[test]
fn a_job_kind_its_procedures_delegation_lacks_is_answered_propose() {
    let (mut world, procedure) = job_world(903, true);
    without_job_delegation(&mut world, procedure);
    let child = job(&world, 7, 64, 60);
    denied(decide(&mut world, procedure, child), authority::Answer::Propose, authority::Source::Task);
}

/// A project's ceiling cannot be proposed past (jig/docs/design/domain/engine/executors.md, 5;
/// jig/docs/design/domain/authority-checks.md, 1.1).
#[test]
fn a_job_kind_its_projects_ceiling_lacks_is_answered_refuse() {
    let (mut world, procedure) = job_world(904, false);
    let child = job(&world, 7, 64, 60);
    denied(decide(&mut world, procedure, child), authority::Answer::Refuse, authority::Source::Project);
}

/// An agent cannot make a job (jig/docs/design/domain/engine/executors.md, 5).
#[test]
fn an_agents_delegate_naming_a_job_is_refused() {
    let (mut world, procedure) = job_world(905, true);
    let before = live_row(&world, world.assignments[0].0).delegates.clone();
    let run = world.assignments[0];
    let child = job(&world, 7, 64, 60);
    world.send(world.run_act(
        core::CallKey { task: run.0, attempt: run.1, completion: 2, position: 0 },
        ReplyTo::new(Token::new(9002)),
        ops::Op::Create { batch: ops::Batch::Tasks(Box::new([child])) },
        None,
    ));
    assert_eq!(
        world.answers.last().expect("delegation refusal").2,
        core::CallPart::DelegationRefused(tasks::Problem {
            task: None,
            why: tasks::Refusal::Executor,
            blocked_by: None,
            recipe: None,
            capacity: None,
            deferral: None,
        })
    );
    assert_eq!(live_row(&world, run.0).delegates, before);
    assert!(live_row(&world, procedure).delegates.is_empty());
}

/// A connector's job action reaches core admission through the test kits
/// (jig/docs/design/domain/engine/executors.md, 5).
#[test]
fn a_connector_procedure_programmed_with_an_undeclared_job_hears_its_step_refused() {
    let seed = 906;
    let (mut configuration, limits) = jig_core_world::faults::plan_fixture(seed);
    configuration.core.jobs = Box::new([bound(7)]);
    configuration.first.procedures[0].actions = Box::new([
        connector::ProcedureAction::Job { kind: 9, spec: Box::new([0; 64]), deadline: Duration::from_secs(60) },
        connector::ProcedureAction::Finish { result: connector::ProcedureResult::Succeeded },
    ]);
    configuration.first.procedures[0].max_steps = 2;
    let mut world = World::new(jig_core_world::world::Setup {
        seed,
        configuration: Some(configuration),
        limits,
        ..jig_core_world::world::Setup::default()
    });
    let run = world.assignments[0];
    let mut procedure = member(&world, tasks::Executor::Procedure { connector: 1, code: 1 }, b"program");
    procedure.authority.budget.spend = 0;
    procedure.authority.delegation = tasks::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 };
    let task = delegate(&mut world, run, 2, procedure);
    no_child(&world, task);
    let key = root::Key::Connector { number: 1, key: connector::RecordKey::Procedure(task) };
    let Some(root::Record::Connector { record: connector::Record::Procedure(state), .. }) = world.store.rows.get(&key)
    else {
        panic!("procedure program committed")
    };
    assert_eq!(state.steps, 1);
    assert_eq!(state.index, 0);
    assert!(!state.awaiting);
    // Close the waiting procedure before the restart oracle resumes live work.
    crate::read_support::request(
        &mut world,
        91,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Cancel { task, reason: b"story complete".as_slice().into(), grace: None },
        ),
    );
}

pub(super) fn start(seed: u64) -> (World, u64, u64) {
    start_with_store(seed, jig_protocol_store::OwnerSets::NONE, None)
}

pub(super) fn start_with_store(seed: u64, sets: jig_protocol_store::OwnerSets, rows: Option<u32>) -> (World, u64, u64) {
    let (mut world, procedure) = jig_core_world::fixtures::job_world_with_store(seed, true, sets, rows);
    let child = job(&world, 7, 64, 60);
    let event = delegate_step(&world, procedure, child);
    world.send(root::Event::Engine(event));
    let task = live_row(&world, procedure).delegates[0];
    (world, procedure, task)
}

fn assert_due(world: &World, task: u64) {
    let row = live_row(world, task);
    assert_eq!(row.phase, tasks::Phase::Active(tasks::Active::Due));
    assert_eq!(row.tries(), tasks::Tries::NONE);
    assert!(!world.store.rows.contains_key(&root::Key::Core(core::Key::Core(core::CoreKey::RunProof(task)))));
}

fn proof(world: &World, task: u64) -> &core::RunProof {
    let key = root::Key::Core(core::Key::Core(core::CoreKey::RunProof(task)));
    let Some(root::Record::Core(core::Record::Core(core::CoreRecord::RunProof(proof)))) = world.store.rows.get(&key)
    else {
        panic!("job claim proof")
    };
    proof
}

pub(super) fn ended(world: &World, task: u64) -> &tasks::TaskRecord {
    let key = root::Key::Core(core::Key::Tasks(tasks::Key::Ended(task)));
    let Some(root::Record::Core(core::Record::Tasks(tasks::Stored::Ended(row)))) = world.store.rows.get(&key) else {
        panic!("ended job row")
    };
    row
}

pub(super) fn answer(world: &mut World, ending: host::JobEnding) {
    let (channel, job) = world.jobs.last().expect("job assignment");
    world.answer_job(*channel, job.run, job.attempt, ending);
}

pub(super) fn failed(failure: host::JobFailure) -> host::JobEnding {
    host::JobEnding::Failed { failure, detail: Box::new([]), work: host::Work { left: None, saved: None } }
}

pub(super) fn finish_procedure(world: &mut World, procedure: u64) {
    let (step, connector, code, context) = world.procedure_inputs.last().expect("next procedure input");
    assert_eq!(context.task, procedure);
    world.send(root::Event::connector_up(
        *connector,
        jig::Up::Procedures(jig::procedures::Up::Step {
            task: procedure,
            step: *step,
            code: u32::from(*code),
            decision: core::ProcedureStep::new(core::StepEnd::Result(tasks::TaskResult::Report {
                raised: Box::new([]),
                words: Box::new([]),
            })),
        }),
    ));
    assert!(matches!(ended(world, procedure).phase, tasks::Phase::Ended(tasks::Ending::Done(_))));
}

/// A job waits for its kind, claims without an account, and returns its bytes to its procedure
/// (jig/docs/design/domain/engine/fleet.md, 2; jig/docs/design/domain/engine/executors.md, 5).
#[test]
fn a_procedures_job_waits_for_a_worker_declaring_its_kind_and_its_result_reaches_the_next_step() {
    let (mut world, procedure, task) = start(907);
    let row = live_row(&world, task);
    assert_eq!(row.executor(), tasks::Executor::Job { kind: 7 });
    assert_eq!(row.contract, tasks::Contract::Job { bytes: 32 });
    assert_eq!(row.numbers.reserved, 0);
    assert_due(&world, task);
    assert_eq!(world.jobs.len(), 0);

    let short_worker = 1;
    world.job_hello(Token::new(8), short_worker, Box::new([bound(9)]));
    assert_eq!(world.jobs.len(), 0);
    assert_due(&world, task);
    world.reads = Some(reads::Parties::new(world.store.applied));
    reads::ask(&mut world, 1, core::reads::Read::Task { task });
    let core::reads::Answer::Document(document) = reads::latest(&world) else {
        panic!("task read: {:?}", reads::latest(&world));
    };
    let documents::Document::Task(document) = document.as_ref() else { panic!("task document") };
    assert_eq!(
        document.run_wait,
        Some(documents::TaskRunWait::Refused(documents::TaskWaitRefused::Job {
            kind: 7,
            refusal: fleet::JobRefusal {
                worker: Some(short_worker),
                short: Some(fleet::JobShortfall { why: fleet::JobShort::Kind, figures: None }),
            },
        }))
    );

    // Stop at the durable claim; the rest of the drain delivers the job and marks it running.
    let claim = Cut::Durable(world.store.applied + 1);
    world.cut = Some(claim);
    world.job_hello(Token::new(9), 2, Box::new([bound(7)]));
    assert_eq!(world.reached_cut, Some(claim));
    let row = live_row(&world, task);
    assert!(
        matches!(row.phase, tasks::Phase::Active(tasks::Active::Claimed { .. })),
        "after the covering hello: {:?}, {} assignments",
        row.phase,
        world.jobs.len()
    );
    let proof = proof(&world, task);
    assert!(proof.accounts.is_empty());
    assert_eq!(proof.window, None);
    assert_eq!(proof.conversation, proof.attempt);
    world.drain();
    assert_eq!(world.jobs.len(), 1);
    let (channel, assignment) = &world.jobs[0];
    assert_eq!(*channel, Token::new(9));
    assert_eq!(assignment.run, Token::new(task));
    assert_eq!(assignment.kind, JobKind(7));
    assert_eq!(assignment.spec.as_ref(), [0; 64]);
    assert_eq!(assignment.deadline, Duration::from_secs(60));
    assert!(assignment.grants.is_empty());
    assert_eq!(assignment.workspace, None);
    answer(&mut world, finished());
    assert_eq!(
        ended(&world, task).phase,
        tasks::Phase::Ended(tasks::Ending::Done(tasks::TaskResult::Job { bytes: b"result".as_slice().into() }))
    );
    let context = &world.procedure_inputs.last().expect("procedure woken").3;
    assert_eq!(context.task, procedure);
    assert!(context.inbox.iter().any(
        |word| word.kind == tasks::MessageKind::Result(tasks::ResultKind::Job) && word.words.as_ref() == b"result"
    ));
    assert!(!world.store.rows.contains_key(&root::Key::Core(core::Key::Core(core::CoreKey::RunProof(task)))));
    finish_procedure(&mut world, procedure);
}

fn lost_job_link(channel: Token) -> root::Event {
    root::Event::Link { channel, link: root::link::Event::Lost }
}

fn list_for_job_worker(world: &mut World, channel: Token, position: u32, (task, attempt): (u64, u64)) {
    world.send(root::Event::Link {
        channel,
        link: root::link::Event::Hello {
            worker: position,
            hello: jig_domain_link::Hello {
                fresh: false,
                application: Box::new([]),
                reads_usage: true,
                models: false,
                jobs: Box::new([bound(7)]),
                bounds: jig_test_profile::fixtures::bounds(),
                stop_bound: Duration::from_millis(100),
                slots: 2,
                workstreams: Box::new([]),
                hosting: Box::new([jig_domain_link::Hosting {
                    run: Token::new(task),
                    attempt: Token::new(attempt),
                    phase: jig_domain_link::Phase::Active,
                }]),
            },
        },
    });
}

fn let_worker_one_take_jobs(world: &mut World) {
    let caller = world.assignments[0];
    world.send(lost_job_link(Token::new(7)));
    // Worker 1 keeps the caller and has a free slot for jobs on its new channel.
    list_for_job_worker(world, Token::new(8), 0, caller);
}

fn start_named_job(world: &mut World, procedure: u64) -> u64 {
    let event = delegate_step(world, procedure, named_job(world, 2));
    world.send(root::Event::Engine(event));
    live_row(world, procedure).delegates[0]
}

fn assert_host_wait(world: &mut World, task: u64) {
    world.reads = Some(reads::Parties::new(world.store.applied));
    reads::ask(world, 1, core::reads::Read::Task { task });
    let core::reads::Answer::Document(document) = reads::latest(world) else { panic!("task read") };
    let documents::Document::Task(document) = document.as_ref() else { panic!("task document") };
    assert_eq!(document.run_wait, Some(documents::TaskRunWait::Host));
}

/// The job waits across loss before its first claim and retries only on its worker after grace
/// (jig/docs/design/domain/engine/fleet.md, 2).
#[test]
fn a_named_job_waits_for_its_worker_across_a_lost_link_and_runs_there() {
    let (mut world, procedure) = job_world(917, true);
    let_worker_one_take_jobs(&mut world);
    let first = Token::new(9);
    world.job_hello(first, 1, Box::new([bound(7)]));
    world.send(lost_job_link(first));
    let task = start_named_job(&mut world, procedure);
    world.advance(Duration::from_secs(1));
    assert_due(&world, task);
    assert_eq!(live_row(&world, task).attempt, 0);
    assert_host_wait(&mut world, task);
    assert!(world.jobs.is_empty(), "worker 1 must not take it");

    let second = Token::new(10);
    world.job_hello(second, 1, Box::new([bound(7)]));
    let [(channel, job)] = world.jobs.as_slice() else { panic!("one job assignment after redial") };
    assert_eq!((*channel, job.run), (second, Token::new(task)));
    let attempt = job.attempt;
    world.send(lost_job_link(second));
    world.advance(world.env().limits.engine.fleet.grace);
    world.advance(world.env().limits.engine.tasks.retries.lost.max);
    let row = live_row(&world, task);
    assert_eq!(row.phase, tasks::Phase::Active(tasks::Active::Due));
    assert_eq!(row.tries(), tasks::Tries { lost: 1, ..tasks::Tries::NONE });
    assert_eq!(row.attempt, attempt.raw());
    assert_host_wait(&mut world, task);
    assert_eq!(world.jobs.len(), 1, "worker 1 must not take the retry");

    let third = Token::new(11);
    world.job_hello(third, 1, Box::new([bound(7)]));
    let [_, (channel, job)] = world.jobs.as_slice() else { panic!("one new job assignment") };
    assert_eq!((*channel, job.run), (third, Token::new(task)));
    assert!(job.attempt > attempt);
    answer(&mut world, finished());
    assert!(matches!(ended(&world, task).phase, tasks::Phase::Ended(tasks::Ending::Done(_))));
    let context = &world.procedure_inputs.last().expect("procedure woken").3;
    assert_eq!(context.task, procedure);
    assert!(context.inbox.iter().any(|word| {
        word.from == tasks::Party::Task(task)
            && word.kind == tasks::MessageKind::Result(tasks::ResultKind::Job)
            && word.words.as_ref() == b"result"
    }));
    finish_procedure(&mut world, procedure);
}

fn assert_permanent_worker_hold(world: &mut World, procedure: u64, task: u64, words: &[u8]) {
    let retries = world.env().limits.engine.tasks.retries.permanent;
    for count in 1..=retries.retries + 1 {
        let row = live_row(world, task);
        assert_eq!(row.tries(), tasks::Tries { permanent: count, ..tasks::Tries::NONE });
        assert_eq!(row.attempt, 0, "preparation failure commits no attempt");
        assert_eq!(world.jobs.as_slice(), &[]);
        assert!(!world.store.rows.contains_key(&root::Key::Core(core::Key::Core(core::CoreKey::RunProof(task)))));
        assert_eq!(
            row.retry_notice(),
            Some(&tasks::RetryNotice::Failed {
                class: tasks::Class::Permanent,
                count,
                allowance: retries.retries,
                reason: Some(words.into()),
            })
        );
        if count <= retries.retries {
            assert!(matches!(row.phase, tasks::Phase::Active(tasks::Active::BackingOff { .. })));
            world.advance(retries.max);
        }
    }
    let tasks::Phase::Held { why: tasks::Hold::Failures(tasks::Class::Permanent), source: Some(source), .. } =
        &live_row(world, task).phase
    else {
        panic!("permanent job hold")
    };
    assert_eq!(source.as_ref(), &tasks::HoldSource::Preparation { words: words.into() });
    let context = &world.procedure_inputs.last().expect("procedure hears escalation").3;
    assert_eq!(context.task, procedure);
    assert!(
        context
            .inbox
            .iter()
            .any(|word| matches!(word.kind, tasks::MessageKind::Escalation { task: held, .. } if held == task))
    );
}

/// The settings decision wakes a due named job even when its worker was already unlinked
/// (jig/docs/design/domain/engine/fleet.md, 2).
#[test]
fn a_named_job_whose_worker_is_removed_is_held_saying_so() {
    use crate::settings_support::{change, changed};
    use core::settings::{Edit, Item, Setting};
    use jig_core_world::client_peer::ClientPeer;

    let (mut world, procedure) = job_world(918, true);
    let_worker_one_take_jobs(&mut world);
    let task = start_named_job(&mut world, procedure);
    assert_due(&world, task);
    world.client_peer = Some(ClientPeer::default());
    let signed = world.sign_in.expect("owner signed in");
    let against = world.domain.settings().newest();
    let reply =
        change(&mut world, signed, 92, against, Box::new([Item { setting: Setting::Worker(2), edit: Edit::Removed }]));
    changed(&reply, against + 1);
    assert_permanent_worker_hold(&mut world, procedure, task, b"worker 2 was removed");
}

/// The intended worker's short hello fails a named job even when another worker covers it
/// (jig/docs/design/domain/engine/fleet.md, 2).
#[test]
fn a_named_job_its_worker_cannot_take_is_held_saying_why() {
    let (mut world, procedure) = job_world(919, true);
    let_worker_one_take_jobs(&mut world);
    let task = start_named_job(&mut world, procedure);
    assert_due(&world, task);
    world.job_hello(Token::new(9), 1, Box::new([bound(9)]));
    assert_permanent_worker_hold(&mut world, procedure, task, b"worker 2 runs no job of kind 7");
}

/// Job deadlines retry by the run class, then escalate to the procedure
/// (jig/docs/design/domain/engine/executors.md, 5).
#[test]
fn a_failing_job_is_held_past_its_tries_and_its_procedure_hears_it() {
    let (mut world, procedure, task) = start(908);
    world.job_hello(Token::new(8), 1, Box::new([bound(7)]));
    let retries = world.env().limits.engine.tasks.retries.run;
    for count in 1..=retries.retries + 1 {
        let attempt = world.jobs.last().expect("job assigned").1.attempt;
        answer(&mut world, failed(host::JobFailure::Deadline));
        assert_eq!(live_row(&world, task).tries().run, count);
        if count <= retries.retries {
            let assigned = world.jobs.len();
            assert!(matches!(live_row(&world, task).phase, tasks::Phase::Active(tasks::Active::BackingOff { .. })));
            world.advance(retries.max);
            assert_eq!(world.jobs.len(), assigned + 1);
            assert!(world.jobs.last().expect("retry assigned").1.attempt > attempt);
        }
    }
    assert!(matches!(
        live_row(&world, task).phase,
        tasks::Phase::Held { why: tasks::Hold::Failures(tasks::Class::Run), .. }
    ));
    let context = &world.procedure_inputs.last().expect("procedure hears escalation").3;
    assert_eq!(context.task, procedure);
    assert!(
        context
            .inbox
            .iter()
            .any(|word| matches!(word.kind, tasks::MessageKind::Escalation { task: held, .. } if held == task))
    );
}

/// A permanently unprepared workspace spends a permanent try and backs off
/// (jig/docs/design/domain/engine/executors.md, 5).
#[test]
fn a_job_whose_workspace_could_not_be_prepared_for_good_fails_permanent() {
    let (mut world, _, task) = start(909);
    world.job_hello(Token::new(8), 1, Box::new([bound(7)]));
    answer(&mut world, failed(host::JobFailure::Unprepared(host::Preparation::Permanent { resource: None })));
    assert_eq!(live_row(&world, task).tries(), tasks::Tries { permanent: 1, ..tasks::Tries::NONE });
    assert!(matches!(live_row(&world, task).phase, tasks::Phase::Active(tasks::Active::BackingOff { .. })));
}

/// A subtree cancel immediately stops its job without a grace word
/// (jig/docs/design/domain/engine/executors.md, 5).
#[test]
fn cancelling_the_requesters_subtree_ends_a_running_job_at_once() {
    let (mut world, procedure, task) = start(910);
    world.job_hello(Token::new(8), 1, Box::new([bound(7)]));
    let attempt = world.jobs[0].1.attempt.raw();
    let ancestor = world.assignments[0].0;
    crate::read_support::request(
        &mut world,
        92,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Cancel {
                task: ancestor,
                reason: b"cancel subtree".as_slice().into(),
                grace: None,
            },
        ),
    );
    assert!(world.cancellations.contains(&(task, attempt)));
    assert!(live_row(&world, task).inbox.is_empty());
    answer(&mut world, failed(host::JobFailure::Cancelled(host::Reason::Engine)));
    assert!(matches!(ended(&world, task).phase, tasks::Phase::Ended(tasks::Ending::Cancelled { .. })));
    assert!(matches!(ended(&world, procedure).phase, tasks::Phase::Ended(tasks::Ending::Cancelled { .. })));
}

pub(super) fn restart(world: &mut World) {
    world.restart_with(jig_core_kit::clone_configuration(world.configuration()));
}

fn hello_hosting(world: &mut World, task: u64, attempt: u64) {
    hello_hosting_on(world, Token::new(9), task, attempt);
}

/// A listed claimed job survives a cold restart and its answer finishes it
/// (jig/docs/design/domain/engine/executors.md, 5 and jig/docs/design/domain/engine/restart.md).
#[test]
fn a_restart_adopts_a_claimed_job_its_worker_still_lists() {
    let (mut world, procedure, task) = start(911);
    world.job_hello(Token::new(8), 1, Box::new([bound(7)]));
    let attempt = world.jobs[0].1.attempt.raw();
    restart(&mut world);
    hello_hosting(&mut world, task, attempt);
    assert_eq!(world.cancellations.len(), 0);
    assert_eq!(proof(&world, task).attempt, attempt);
    world.answer_job(Token::new(9), Token::new(task), Token::new(attempt), finished());
    assert!(matches!(ended(&world, task).phase, tasks::Phase::Ended(tasks::Ending::Done(_))));
    finish_procedure(&mut world, procedure);
}

/// A cold restart keeps a named claim on its worker but makes no new offer to refuse
/// (jig/docs/design/domain/engine/fleet.md, 2; jig/docs/design/domain/engine/restart.md, 1).
#[test]
fn a_restart_adopts_a_named_job_only_on_its_worker_and_ignores_an_unoffered_busy() {
    let (mut world, procedure) = job_world(920, true);
    world.job_hello(Token::new(9), 1, Box::new([bound(7)]));
    let task = start_named_job(&mut world, procedure);
    let attempt = world.jobs[0].1.attempt;
    restart(&mut world);
    let assignments = world.jobs.len();
    let wrong = Token::new(10);
    list_for_job_worker(&mut world, wrong, 0, (task, attempt.raw()));
    assert!(world.cancellations.contains(&(task, attempt.raw())), "the wrong worker's listing is rejected");
    assert_eq!(live_row(&world, task).attempt, attempt.raw());

    let right = Token::new(11);
    list_for_job_worker(&mut world, right, 1, (task, attempt.raw()));
    world.answer_job(right, Token::new(task), attempt, host::JobEnding::Refused(host::JobRefusal::Busy));
    assert_eq!(world.jobs.len(), assignments, "adoption didn't offer a new assignment");
    assert_eq!(proof(&world, task).attempt, attempt.raw());
    assert_eq!(live_row(&world, task).tries(), tasks::Tries::NONE);
    world.answer_job(right, Token::new(task), attempt, finished());
    assert!(matches!(ended(&world, task).phase, tasks::Phase::Ended(tasks::Ending::Done(_))));
    finish_procedure(&mut world, procedure);
}

/// An unlisted job is lost past the restart grace and retries with a new attempt
/// (jig/docs/design/domain/engine/executors.md, 5 and jig/docs/design/domain/engine/restart.md).
#[test]
fn a_claimed_job_no_worker_lists_after_a_restart_is_lost_and_tried_again() {
    let (mut world, procedure, task) = start(912);
    world.job_hello(Token::new(8), 1, Box::new([bound(7)]));
    let attempt = world.jobs[0].1.attempt;
    restart(&mut world);
    let grace = world.env().limits.engine.fleet.grace;
    world.advance(Duration::from_nanos(grace.as_nanos() - 1));
    assert_eq!(live_row(&world, task).tries().lost, 0);
    world.advance(Duration::from_nanos(1));
    assert_eq!(live_row(&world, task).tries().lost, 1);
    world.job_hello(Token::new(9), 1, Box::new([bound(7)]));
    world.advance(world.env().limits.engine.tasks.retries.lost.max);
    assert_eq!(world.jobs.len(), 2);
    assert!(world.jobs[1].1.attempt > attempt);
    answer(&mut world, finished());
    finish_procedure(&mut world, procedure);
}

/// A worker shutdown spends no try; loss of contact still spends a lost try
/// (jig/docs/design/domain/hosts/hub.md, 9; domain/tasks/lifecycle.md, 2).
#[test]
fn a_job_cancelled_for_shutdown_is_claimed_afresh_without_a_lost_try() {
    for (reason, lost) in [(host::Reason::Shutdown, 0), (host::Reason::Contact, 1)] {
        let (mut world, _, task) = start(913);
        world.job_hello(Token::new(8), 1, Box::new([bound(7)]));
        let attempt = world.jobs.last().expect("first job claim").1.attempt;
        answer(&mut world, failed(host::JobFailure::Cancelled(reason)));
        assert_eq!(live_row(&world, task).tries(), tasks::Tries { lost, ..tasks::Tries::NONE });
        if reason == host::Reason::Contact {
            assert!(matches!(live_row(&world, task).phase, tasks::Phase::Active(tasks::Active::BackingOff { .. })));
            world.advance(world.env().limits.engine.tasks.retries.lost.max);
        }
        assert_eq!(world.jobs.len(), 2, "a fresh claim without waiting on shutdown");
        let (_, fresh) = world.jobs.last().expect("job claimed afresh");
        assert_eq!(fresh.run, Token::new(task));
        assert!(fresh.attempt > attempt);
        assert_eq!(live_row(&world, task).tries().lost, lost);
    }
}
