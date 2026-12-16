use jig_core_world::fixtures::{CONNECTOR, PARTY, finish_chat, live_row, member};
use jig_core_world::world::Setup;
use jig_core_world::world::World;
use jig_domain_contract as jig;
use jig_domain_contract::ops;
use jig_domain_core as core;
use jig_domain_core::engine::Peer;
use jig_domain_tasks as tasks;
use jig_test_connector as connector;
use jig_test_domain as root;
use jig_test_profile::fixtures::unchanged;
use skein_lib::{ReplyTo, Token};

mod notices;
mod operations;

const PROCEDURE_CODE: u32 = 1;
const DELEGATE_CALL: u64 = 9001;
const AMEND_CALL: u64 = 9002;
const COMPLETION: u32 = 1;
const MOVED_COMPLETION: u32 = 2;

fn procedure_world(seed: u64) -> (World, u64) {
    program_world(seed, None)
}

fn program_world(seed: u64, actions: Option<Box<[connector::ProcedureAction]>>) -> (World, u64) {
    program_world_with_deadline(seed, actions, None)
}

fn program_world_with_deadline(
    seed: u64,
    actions: Option<Box<[connector::ProcedureAction]>>,
    deadline: Option<skein_lib::Wall>,
) -> (World, u64) {
    program_world_with_batch(seed, actions, deadline, None)
}

fn program_world_with_batch(
    seed: u64,
    actions: Option<Box<[connector::ProcedureAction]>>,
    deadline: Option<skein_lib::Wall>,
    batch: Option<u32>,
) -> (World, u64) {
    procedure_with_delegation(seed, actions, deadline, batch, 1)
}

fn procedure_with_delegation(
    seed: u64,
    actions: Option<Box<[connector::ProcedureAction]>>,
    deadline: Option<skein_lib::Wall>,
    batch: Option<u32>,
    delegates: u32,
) -> (World, u64) {
    let (mut configuration, mut limits) = jig_core_world::faults::plan_fixture(seed);
    if let Some(batch) = batch {
        limits.engine.tasks.batch = batch;
        limits.engine.authority.batch = batch;
    }
    limits.engine.tasks.delegates = limits.engine.tasks.delegates.max(delegates);
    // The root and the procedure are live alongside the delegates, before any cancellation.
    let live = delegates + 2;
    limits.engine.tasks.tasks = limits.engine.tasks.tasks.max(live);
    limits.engine.tasks.project_tasks = limits.engine.tasks.project_tasks.max(live);
    limits.engine.tasks.tree_tasks = limits.engine.tasks.tree_tasks.max(live);
    // Keep room for the simultaneous result and proposal credits.
    if delegates > 1 {
        limits.engine.tasks.inbox_messages = 10;
        limits.engine.tasks.inbox_bytes = 1024;
    }
    let role = &mut configuration.core.seed_projects[0].policy.policy.roles[0].authority;
    role.delegation.tasks = role.delegation.tasks.max(live);
    if let Some(actions) = actions {
        configuration.first.procedures[0].actions = actions;
        configuration.first.procedures[0].max_steps = 6;
    }
    let mut world = World::new(Setup { seed, configuration: Some(configuration), limits, ..Setup::default() });
    world.hold_procedures = true;
    let root_run = world.assignments[0];
    let mut procedure =
        member(&world, tasks::Executor::Procedure { connector: CONNECTOR, code: PROCEDURE_CODE }, b"procedure");
    procedure.authority.budget.deadline = deadline;
    procedure.authority.delegation.tasks = delegates;
    world.send(world.run_act(
        core::CallKey { task: root_run.0, attempt: root_run.1, completion: COMPLETION, position: 0 },
        ReplyTo::new(Token::new(DELEGATE_CALL)),
        ops::Op::Create { batch: ops::Batch::Tasks(Box::new([procedure])) },
        None,
    ));
    let core::CallPart::Delegated(numbers) = &world.answers.last().expect("procedure made").2 else {
        panic!("procedure refused: {:?}", world.answers.last())
    };
    let task = numbers[0].task;
    (world, task)
}

pub(super) fn decide(world: &mut World, task: u64, decision: core::ProcedureStep) {
    let (step, number, code, _) = world.procedure_inputs.last().expect("procedure input");
    world.send(root::Event::connector_up(
        *number,
        jig::Up::Procedures(jig::procedures::Up::Step { task, step: *step, code: u32::from(*code), decision }),
    ));
}

fn make_delegate(world: &mut World, procedure: u64) -> u64 {
    let mut child = member(world, tasks::Executor::Agent { charter: 1 }, b"delegate");
    child.authority.budget.spend = 5;
    child.authority.budget.deadline = None;
    child.authority.delegation = tasks::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 };
    decide(
        world,
        procedure,
        core::ProcedureStep {
            card: None,
            ops: Box::new([ops::Op::Create { batch: ops::Batch::Tasks(Box::new([child])) }]),
            ..core::ProcedureStep::new(core::StepEnd::Wait)
        },
    );
    live_row(world, procedure).delegates[0]
}

#[test]
fn a_procedure_hears_the_first_task_its_step_made_with_its_revision() {
    let (mut world, procedure) = procedure_world(461);
    let child = make_delegate(&mut world, procedure);
    let record = connector::Record::ProcedureDelegateOutcome {
        task: procedure,
        step: 1,
        child: Some(child),
        revisions: Box::new([(child, 0)]),
    };
    assert_eq!(
        world.store.rows.get(&root::Key::Connector { number: CONNECTOR, key: record.key() }),
        Some(&root::Record::Connector { number: CONNECTOR, record })
    );
}

#[test]
fn a_step_naming_a_moved_revision_is_refused_and_told_what_it_is_now() {
    let (mut world, procedure) = procedure_world(462);
    let child = make_delegate(&mut world, procedure);
    let run = world.assignments[0];
    let amendment = tasks::Amendment {
        wake_mark: None,
        cadence: None,
        name: None,
        tracked: None,
        addressed: None,
        instructions: None,
        release: None,
        spec: Some(tasks::Spec {
            job: None,
            asks: false,
            words: b"moved".as_slice().into(),
            parameters: Box::new([]),
            inputs: Box::new([]),
        }),
        wake: None,
        dependencies: None,
        authority: None,
        llm: None,
        reason: b"changed".as_slice().into(),
    };
    world.send(world.run_act(
        core::CallKey { task: run.0, attempt: run.1, completion: MOVED_COMPLETION, position: 0 },
        ReplyTo::new(Token::new(AMEND_CALL)),
        ops::Op::Amend {
            task: child,
            revision: 0,
            change: ops::Amending::Tasks { amendment: Box::new(amendment.clone()), keep_parameters: false },
        },
        None,
    ));
    world.send(root::Event::connector_up(1, jig::Up::Procedures(jig::procedures::Up::Wake { task: procedure })));
    let before = live_row(&world, child).clone();
    let op = ops::Op::Amend {
        task: child,
        revision: 0,
        change: ops::Amending::Tasks { amendment: Box::new(amendment), keep_parameters: false },
    };
    operations::assert_refused(
        &mut world,
        procedure,
        0,
        core::ProcedureStep {
            card: None,
            ops: Box::new([op.clone()]),
            ..core::ProcedureStep::new(core::StepEnd::Wait)
        },
        ops::Why::Moved { task: child, now: ops::party::Moved::Spec { revision: before.revisions.spec } },
    );
    decide(
        &mut world,
        procedure,
        core::ProcedureStep { card: None, ops: Box::new([op]), ..core::ProcedureStep::new(core::StepEnd::Wait) },
    );
    assert_eq!(live_row(&world, child), &before);
    let record = connector::Record::ProcedureDelegateOutcome {
        task: procedure,
        step: 2,
        child: None,
        revisions: Box::new([(child, 1)]),
    };
    assert_eq!(
        world.store.rows.get(&root::Key::Connector { number: CONNECTOR, key: record.key() }),
        Some(&root::Record::Connector { number: CONNECTOR, record })
    );
    assert_eq!(before.revisions.spec, 1);
}

const MESSAGE_WORDS: u64 = 12;
const SPEC_WORDS: u64 = 34;

fn delegate_program(action: connector::ProcedureAction) -> Box<[connector::ProcedureAction]> {
    Box::new([connector::ProcedureAction::Delegate { kinds: Box::new([1]) }, action, connector::ProcedureAction::Stall])
}

fn run_program(world: &mut World, task: u64) {
    let context = &world
        .procedure_inputs
        .iter()
        .rev()
        .find(|(_, _, _, context)| context.task == task)
        .expect("procedure input")
        .3;
    let event = root::procedure_input(
        context,
        u16::try_from(PROCEDURE_CODE).expect("test procedure code"),
        jig_test_connector_kit::path(1, 1),
    );
    world.send(root::Event::Connector { number: CONNECTOR, event });
}

fn next_program_step(world: &mut World, task: u64) {
    world.send(root::Event::connector_up(1, jig::Up::Procedures(jig::procedures::Up::Wake { task })));
    run_program(world, task);
}

#[test]
fn a_procedure_amends_its_delegate_naming_the_revision_it_was_told() {
    let (mut world, procedure) = program_world(
        463,
        Some(delegate_program(connector::ProcedureAction::Amend { words: SPEC_WORDS, priority: None })),
    );
    run_program(&mut world, procedure);
    let child = live_row(&world, procedure).delegates[0];
    next_program_step(&mut world, procedure);
    assert_eq!(live_row(&world, child).spec.words.as_ref(), b"amended 34");
    assert_eq!(live_row(&world, child).revisions.spec, 1);
}

#[test]
fn a_procedure_steps_again_after_its_amendment_is_refused_as_moved() {
    let (mut world, procedure) = program_world(
        464,
        Some(delegate_program(connector::ProcedureAction::Amend { words: SPEC_WORDS, priority: None })),
    );
    run_program(&mut world, procedure);
    let child = live_row(&world, procedure).delegates[0];
    let run = world.assignments[0];
    let amendment = tasks::Amendment {
        wake_mark: None,
        cadence: None,
        name: None,
        spec: Some(tasks::Spec {
            job: None,
            asks: false,
            words: b"moved".as_slice().into(),
            parameters: Box::new([]),
            inputs: Box::new([]),
        }),
        tracked: None,
        addressed: None,
        instructions: None,
        release: None,
        wake: None,
        dependencies: None,
        authority: None,
        llm: None,
        reason: Box::new([]),
    };
    world.send(world.run_act(
        core::CallKey { task: run.0, attempt: run.1, completion: MOVED_COMPLETION, position: 0 },
        ReplyTo::new(Token::new(AMEND_CALL)),
        ops::Op::Amend {
            task: child,
            revision: 0,
            change: ops::Amending::Tasks { amendment: Box::new(amendment), keep_parameters: false },
        },
        None,
    ));
    next_program_step(&mut world, procedure);
    let key = root::Key::Connector { number: CONNECTOR, key: connector::RecordKey::Procedure(procedure) };
    let Some(root::Record::Connector { record: connector::Record::Procedure(state), .. }) = world.store.rows.get(&key)
    else {
        panic!("procedure state committed");
    };
    assert_eq!(state.steps, 3);
    assert_eq!(state.revision, 2);
    assert_eq!(live_row(&world, child).spec.words.as_ref(), b"amended 34");
    assert_eq!(live_row(&world, child).revisions.spec, 2);
}

#[test]
fn a_procedure_messages_its_delegate_in_its_step() {
    let (mut world, procedure) =
        program_world(465, Some(delegate_program(connector::ProcedureAction::Message { words: MESSAGE_WORDS })));
    run_program(&mut world, procedure);
    let child = live_row(&world, procedure).delegates[0];
    next_program_step(&mut world, procedure);
    assert!(live_row(&world, child).inbox.iter().any(|word| {
        word.from == tasks::Party::Task(procedure)
            && word.kind == tasks::MessageKind::Words
            && word.words.as_ref() == b"12"
    }));
}

#[test]
fn a_procedure_program_proposes_a_widening() {
    let (mut world, procedure) = program_world(466, Some(Box::new([connector::ProcedureAction::Propose { spend: 5 }])));
    run_program(&mut world, procedure);
    let row = live_row(&world, procedure);
    let proposal = row.proposal.as_ref().expect("procedure proposal");
    let mut authority = row.authority.clone();
    authority.budget.spend = 25;
    assert_eq!(proposal.action, tasks::ProposalAction::Widen { task: procedure, authority });
    assert_eq!(proposal.proposer, procedure);
}

#[test]
fn a_procedure_proposes_a_widening_while_its_message_commits() {
    let (mut world, procedure) = procedure_world(467);
    let child = make_delegate(&mut world, procedure);
    world.send(root::Event::connector_up(1, jig::Up::Procedures(jig::procedures::Up::Wake { task: procedure })));
    let mut authority = live_row(&world, procedure).authority.clone();
    authority.budget.spend += 5;
    let action = tasks::ProposalAction::Widen { task: procedure, authority };
    decide(
        &mut world,
        procedure,
        core::ProcedureStep {
            card: None,
            ops: Box::new([
                ops::Op::Message { task: child, kind: tasks::MessageKind::Words, words: b"hello".as_slice().into() },
                ops::Op::Propose {
                    proposed: ops::Proposed::Task(action.clone()),
                    reason: Box::new([]),
                    as_holder: false,
                },
            ]),
            ..core::ProcedureStep::new(core::StepEnd::Wait)
        },
    );
    assert_eq!(live_row(&world, procedure).proposal.as_ref().expect("pending proposal").action, action);
    assert!(
        live_row(&world, child)
            .inbox
            .iter()
            .any(|word| word.words.as_ref() == b"hello" && word.from == tasks::Party::Task(procedure))
    );
    assert!(world.commits.iter().any(|commit| {
        let proposal = commit.iter().any(|write| {
            matches!(write,
                root::Write::Save(root::Record::Core(core::Record::Tasks(tasks::Stored::Live(row))))
                    if row.number == procedure && row.proposal.is_some()
            )
        });
        let message = commit.iter().any(|write| {
            matches!(write,
                root::Write::Save(root::Record::Core(core::Record::Tasks(tasks::Stored::Live(row))))
                    if row.number == child && row.inbox.iter().any(|word| word.words.as_ref() == b"hello")
            )
        });
        proposal && message
    }));
}

const CANCEL_GRACE: skein_lib::Duration = skein_lib::Duration::from_secs(5);
const PRIORITY: u32 = 7;

#[test]
fn a_procedure_cancels_its_delegate_with_a_grace_it_finishes_within() {
    let (mut world, procedure) =
        program_world(468, Some(delegate_program(connector::ProcedureAction::Cancel { grace: CANCEL_GRACE })));
    run_program(&mut world, procedure);
    let child = live_row(&world, procedure).delegates[0];
    next_program_step(&mut world, procedure);
    let grace = live_row(&world, child).grace.as_ref().expect("finish requested");
    assert_eq!(grace.by, tasks::Party::Task(procedure));
    assert_eq!(grace.reason.as_ref(), b"procedure cancelled delegate");
    assert_eq!(world.inbound.last().expect("finish word").number, grace.message);
    finish_chat(&mut world, 0, b"finished in time");
    let key = root::Key::Core(core::Key::Tasks(tasks::Key::Ended(child)));
    let Some(root::Record::Core(core::Record::Tasks(tasks::Stored::Ended(row)))) = world.store.rows.get(&key) else {
        panic!("delegate ended")
    };
    assert_eq!(
        row.phase,
        tasks::Phase::Ended(tasks::Ending::Done(tasks::TaskResult::Report {
            raised: Box::new([]),
            words: b"finished in time".as_slice().into(),
        }))
    );
}

#[test]
fn a_procedure_asked_to_finish_by_a_grace_steps_as_on_an_amendment() {
    let (mut world, procedure) = procedure_world(469);
    decide(&mut world, procedure, core::ProcedureStep::new(core::StepEnd::Wait));
    let before = world.procedure_inputs.len();
    crate::read_support::request(
        &mut world,
        75,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            ops::Op::Cancel {
                task: procedure,
                reason: b"finish procedure".as_slice().into(),
                grace: Some(CANCEL_GRACE),
            },
        ),
    );
    assert_eq!(world.procedure_inputs.len(), before + 1);
    let (step, _, _, context) = world.procedure_inputs.last().expect("finish wake");
    assert_eq!(*step, 2);
    assert_eq!(live_row(&world, procedure).grace.as_ref().expect("durable grace").reason.as_ref(), b"finish procedure");
    assert_eq!(
        context.inbox.last().expect("finish amendment").kind,
        tasks::MessageKind::FinishRequested { revision: 1 }
    );
    decide(
        &mut world,
        procedure,
        core::ProcedureStep::new(core::StepEnd::Result(tasks::TaskResult::Report {
            raised: Box::new([]),
            words: b"finished".as_slice().into(),
        })),
    );
    assert!(world.store.rows.contains_key(&root::Key::Core(core::Key::Tasks(tasks::Key::Ended(procedure)))));
}

fn move_delegate(world: &mut World, child: u64) {
    let run = world.assignments[0];
    world.send(world.run_act(
        core::CallKey { task: run.0, attempt: run.1, completion: MOVED_COMPLETION, position: 0 },
        ReplyTo::new(Token::new(AMEND_CALL)),
        ops::Op::Amend {
            task: child,
            revision: 0,
            change: ops::Amending::Tasks {
                amendment: Box::new(tasks::Amendment {
                    tracked: Some(tasks::Tracking::Tracked { priority: 1 }),
                    spec: Some(tasks::Spec {
                        job: None,
                        asks: false,
                        words: b"new spec".as_slice().into(),
                        parameters: Box::new([]),
                        inputs: Box::new([]),
                    }),
                    ..unchanged(b"")
                }),
                keep_parameters: false,
            },
        },
        None,
    ));
}

#[test]
fn a_procedures_priority_change_names_no_revision_and_commits_after_a_spec_change() {
    let (mut world, procedure) = program_world(
        470,
        Some(delegate_program(connector::ProcedureAction::Amend { words: SPEC_WORDS, priority: Some(PRIORITY) })),
    );
    run_program(&mut world, procedure);
    let child = live_row(&world, procedure).delegates[0];
    move_delegate(&mut world, child);
    assert_eq!(live_row(&world, child).revisions.spec, 1);
    next_program_step(&mut world, procedure);
    assert_eq!(live_row(&world, child).tracked, Some(PRIORITY));
    assert_eq!(live_row(&world, child).spec.words.as_ref(), b"new spec");
    assert_eq!(live_row(&world, child).revisions.spec, 1);
    let key = root::Key::Connector { number: CONNECTOR, key: connector::RecordKey::Procedure(procedure) };
    let Some(root::Record::Connector { record: connector::Record::Procedure(state), .. }) = world.store.rows.get(&key)
    else {
        panic!("procedure state committed")
    };
    assert_eq!(state.steps, 2, "the priority step had no moved retry");
}

fn assert_cancel_refused(world: &mut World, procedure: u64, child: u64, cancels: Box<[ops::Op]>) {
    world.send(root::Event::connector_up(1, jig::Up::Procedures(jig::procedures::Up::Wake { task: procedure })));
    let before = live_row(world, child).clone();
    let parent = live_row(world, procedure).clone();
    let mut ops = cancels.into_vec();
    ops.push(ops::Op::Message { task: child, kind: tasks::MessageKind::Words, words: b"atomic".as_slice().into() });
    decide(
        world,
        procedure,
        core::ProcedureStep {
            card: None,
            ops: ops.into_boxed_slice(),
            ..core::ProcedureStep::new(core::StepEnd::Wait)
        },
    );
    assert_eq!(live_row(world, child), &before);
    assert_eq!(live_row(world, procedure), &parent);
}

#[test]
fn a_cancel_of_an_unknown_task_leaves_the_whole_procedure_step_unmade() {
    let (mut world, procedure) = procedure_world(471);
    let child = make_delegate(&mut world, procedure);
    assert_cancel_refused(
        &mut world,
        procedure,
        child,
        Box::new([ops::Op::Cancel { task: u64::MAX, reason: Box::new([]), grace: None }]),
    );
}

#[test]
fn a_cancel_of_itself_leaves_the_whole_procedure_step_unmade() {
    let (mut world, procedure) = procedure_world(472);
    let child = make_delegate(&mut world, procedure);
    assert_cancel_refused(
        &mut world,
        procedure,
        child,
        Box::new([ops::Op::Cancel { task: procedure, reason: Box::new([]), grace: None }]),
    );
}

#[test]
fn a_cancel_past_the_grace_bound_leaves_the_whole_procedure_step_unmade() {
    let (mut world, procedure) = procedure_world(473);
    let child = make_delegate(&mut world, procedure);
    assert_cancel_refused(
        &mut world,
        procedure,
        child,
        Box::new([ops::Op::Cancel {
            task: child,
            reason: Box::new([]),
            grace: Some(skein_lib::Duration::from_secs(601)),
        }]),
    );
}

#[test]
fn a_duplicate_cancel_leaves_the_whole_procedure_step_unmade() {
    let (mut world, procedure) = procedure_world(474);
    let child = make_delegate(&mut world, procedure);
    assert_cancel_refused(
        &mut world,
        procedure,
        child,
        Box::new([
            ops::Op::Cancel { task: child, reason: Box::new([]), grace: None },
            ops::Op::Cancel { task: child, reason: Box::new([]), grace: None },
        ]),
    );
}

const AMENDMENT_WALL: skein_lib::Wall = skein_lib::Wall::from_nanos(100_000_000);

fn kept_procedure(seed: u64) -> (World, u64, u64) {
    let (mut world, procedure) = procedure_world(seed);
    decide(&mut world, procedure, core::ProcedureStep::new(core::StepEnd::Wait));
    let parent = world.assignments[0];
    let dependency = member(&world, tasks::Executor::Agent { charter: 1 }, b"prerequisite");
    let dependency = jig_core_world::fixtures::delegate(&mut world, parent, 2, dependency);
    let mut amendment = unchanged(b"wait for prerequisite");
    amendment.dependencies = Some(Box::new([dependency]));
    world.set_clock(skein_lib::Time::from_nanos(AMENDMENT_WALL.as_nanos()), AMENDMENT_WALL);
    world.send(world.run_act(
        core::CallKey { task: parent.0, attempt: parent.1, completion: 3, position: 0 },
        ReplyTo::new(Token::new(AMEND_CALL)),
        ops::Op::Amend {
            task: procedure,
            revision: 0,
            change: ops::Amending::Tasks { amendment: Box::new(amendment), keep_parameters: false },
        },
        None,
    ));
    (world, procedure, dependency)
}

#[test]
fn a_kept_procedures_result_refuses_its_whole_step_including_its_message() {
    let (mut world, procedure, dependency) = kept_procedure(885);
    let before = live_row(&world, dependency).clone();
    let procedure_before = live_row(&world, procedure).clone();
    decide(
        &mut world,
        procedure,
        core::ProcedureStep {
            card: None,
            ops: Box::new([ops::Op::Message {
                task: dependency,
                kind: tasks::MessageKind::Words,
                words: b"must not arrive".as_slice().into(),
            }]),
            ..core::ProcedureStep::new(core::StepEnd::Result(tasks::TaskResult::Report {
                raised: Box::new([]),
                words: b"done".as_slice().into(),
            }))
        },
    );
    assert_eq!(live_row(&world, dependency), &before);
    assert_eq!(live_row(&world, procedure), &procedure_before);
}

#[test]
fn a_procedure_receives_pending_dependencies_with_their_amendment_provenance() {
    let (world, procedure, dependency) = kept_procedure(886);
    let (_, _, _, context) = world
        .procedure_inputs
        .iter()
        .rev()
        .find(|(_, _, _, context)| context.task == procedure)
        .expect("kept procedure input");
    assert_eq!(context.pending.as_ref(), &[dependency]);
    assert_eq!(
        context.added.as_ref(),
        &[tasks::Added { task: dependency, at: AMENDMENT_WALL, by: tasks::Party::Task(world.assignments[0].0) }]
    );
    let connector::Event::Procedure { pending, added, .. } = root::procedure_input(
        context,
        u16::try_from(PROCEDURE_CODE).expect("test code"),
        jig_test_connector_kit::path(1, 1),
    ) else {
        panic!("procedure event")
    };
    assert_eq!(pending.as_ref(), &[dependency]);
    assert_eq!(
        added.as_ref(),
        &[connector::Added {
            task: dependency,
            at: AMENDMENT_WALL,
            by: connector::application_core::Party::Task(world.assignments[0].0),
        }]
    );
}

#[test]
fn a_procedure_delegate_naming_no_deadline_ends_with_its_procedures() {
    let deadline = Some(skein_lib::Wall::from_nanos(20_000_000_000));
    let (mut world, procedure) = program_world_with_deadline(475, None, deadline);
    let child = make_delegate(&mut world, procedure);
    assert_eq!(live_row(&world, child).authority.budget.deadline, deadline);
}

#[test]
fn a_party_amendment_dropping_a_started_from_dependency_is_refused_naming_it() {
    use jig_domain_people as people;
    const SEED: u64 = 896;
    let (mut world, procedure, dependency) = kept_procedure(SEED);
    decide(
        &mut world,
        procedure,
        core::ProcedureStep {
            card: None,
            words: Some(b"execution identity".as_slice().into()),
            started_from: Box::new([dependency]),
            ..core::ProcedureStep::new(core::StepEnd::Wait)
        },
    );
    assert_eq!(live_row(&world, procedure).started_from(), [dependency]);
    assert_eq!(live_row(&world, procedure).spec.words.as_ref(), b"execution identity");
    let before = live_row(&world, procedure).clone();
    let (_, limits) = jig_core_world::faults::plan_fixture(SEED);
    let env = skein_lib::Env { now: skein_lib::Time::ZERO, wall: world.wall_time(), limits: limits.engine };
    let mut amendment = unchanged(b"remove prerequisite");
    amendment.dependencies = Some(Box::new([]));
    // Inspect the task refusal before the engine resolves it against the retained host payloads.
    let mut outputs = jig_core_kit::fixtures::drive_engine(
        world.domain.engine_mut(),
        &env,
        jig_test_domain::test_support::task_input(tasks::Event::Amend {
            reads_project: false,
            operation: tasks::Amend {
                funder: None,
                task: procedure,
                message: before.last_message + 1,
                stop_run: false,
                amendment: Box::new(amendment.clone()),
            },
            reply_to: ReplyTo::new(Token::new(9900)),
            by: tasks::Party::Person(PARTY),
            places: Box::new([]),
        }),
    );
    let problem = tasks::Problem::naming(Some(procedure), tasks::Refusal::Dependencies, &[dependency]);
    let mut named = false;
    while let Some(output) = outputs.pop() {
        if let core::Request::Now(work) = output
            && let Peer::Application(core::engine::application::Out::RequestRefused { problem: refused, .. }) = work
        {
            assert_eq!(refused, problem);
            named = true;
        }
    }
    assert!(named, "the core preserves the party amendment's exact task problem");
    assert_eq!(world.domain.core().tasks.task(procedure), Some(&before));
    let mut party_amendment = jig_test_profile::fixtures::person_unchanged(b"remove prerequisite");
    party_amendment.dependencies = Some(Box::new([]));
    crate::read_support::request(
        &mut world,
        91,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            ops::Op::Amend {
                task: procedure,
                revision: before.revisions.spec,
                change: ops::Amending::People { amendment: Box::new(party_amendment), release: None },
            },
        ),
    );
    assert_eq!(
        world.people_answers.last(),
        Some(&people::Reply::Outcome(people::Outcome::refused(people::Refusal::Limit {
            which: people::LimitKind::Dependencies
        })))
    );
    assert_eq!(live_row(&world, procedure), &before);

    let parent = world.assignments[0];
    let revision = before.revisions.spec;
    world.send(world.run_act(
        core::CallKey { task: parent.0, attempt: parent.1, completion: 4, position: 0 },
        ReplyTo::new(Token::new(9901)),
        ops::Op::Amend {
            task: procedure,
            revision,
            change: ops::Amending::Tasks { amendment: Box::new(amendment), keep_parameters: false },
        },
        None,
    ));
    assert!(matches!(&world.answers.last().expect("tool refusal").2,
        core::CallPart::ControlRefused(refused) if *refused == problem
    ));
    assert_eq!(live_row(&world, procedure), &before);
}

#[test]
fn a_procedure_step_replaces_only_its_own_words() {
    let (mut world, procedure) = procedure_world(481);
    let before = live_row(&world, procedure).clone();
    let requester = live_row(&world, procedure).requester;
    let tasks::Party::Task(parent) = requester else { panic!("task requester") };
    let parent_before = live_row(&world, parent).spec.clone();
    decide(
        &mut world,
        procedure,
        core::ProcedureStep {
            card: None,
            words: Some(b"execution identity".as_slice().into()),
            ..core::ProcedureStep::new(core::StepEnd::Wait)
        },
    );
    let after = live_row(&world, procedure);
    let mut expected = before.spec;
    expected.words = b"execution identity".as_slice().into();
    assert_eq!(after.spec, expected);
    assert_eq!(after.revision, before.revision);
    assert_eq!(after.revisions, before.revisions);
    assert_eq!(live_row(&world, parent).spec, parent_before);
}

#[test]
fn procedure_words_require_the_due_task_connector_and_code() {
    let (mut world, procedure) = procedure_world(482);
    let before = live_row(&world, procedure).clone();
    let (step, connector, code, _) = world.procedure_inputs.last().expect("due procedure");
    let (step, connector, code) = (*step, *connector, *code);
    for (task, owner, program) in [
        (procedure, connector + 1, u32::from(code)),
        (procedure, connector, u32::from(code) + 1),
        (world.assignments[0].0, connector, u32::from(code)),
    ] {
        world.send(root::Event::connector_up(
            owner,
            jig::Up::Procedures(jig::procedures::Up::Step {
                task,
                step,

                code: program,
                decision: core::ProcedureStep {
                    card: None,
                    words: Some(b"refused words".as_slice().into()),
                    ..core::ProcedureStep::new(core::StepEnd::Wait)
                },
            }),
        ));
        assert_eq!(live_row(&world, procedure), &before);
        assert_ne!(live_row(&world, task).spec.words.as_ref(), b"refused words");
    }
}
