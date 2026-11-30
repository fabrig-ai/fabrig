use super::{decide, procedure_with_delegation, program_world_with_batch};
use jig_core_world::fixtures::{live_row, member};
use jig_core_world::test_support::answer_connector;
use jig_core_world::world::World;
use jig_domain_contract as jig;
use jig_domain_contract::ops::{Amending, Batch, Op, Proposed, Refused, Why, party};
use jig_domain_core as core;
use jig_domain_tasks as tasks;
use jig_test_connector as connector;
use jig_test_domain as root;
use jig_test_profile::fixtures::unchanged;

fn child(world: &World, words: &[u8]) -> core::Delegate {
    let mut child = member(world, tasks::Executor::Agent { charter: 1 }, words);
    child.authority.budget.spend = 1;
    child.authority.delegation = tasks::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 };
    child
}

fn create(batch: Box<[core::Delegate]>) -> Op {
    Op::Create { batch: Batch::Tasks(batch) }
}

fn message(task: u64, words: &[u8]) -> Op {
    Op::Message { task, kind: tasks::MessageKind::Words, words: words.into() }
}

fn amend(world: &World, task: u64, keep_parameters: bool) -> Op {
    let row = live_row(world, task);
    let mut spec = row.spec.clone();
    spec.words = b"revised delegate".as_slice().into();
    Op::Amend {
        task,
        revision: row.revisions.spec,
        change: Amending::Tasks {
            amendment: Box::new(tasks::Amendment { spec: Some(spec), ..unchanged(b"revision from its procedure") }),
            keep_parameters,
        },
    }
}

fn proposed_batch(world: &World, task: u64) -> tasks::ProposalAction {
    let draft = child(world, b"a proposed delegate");
    tasks::ProposalAction::Batch(Box::new([tasks::New {
        charter: draft.charter,
        recipe: draft.recipe,
        recipes: draft.recipes,
        symbols: Box::new([]),
        label: draft.label,
        flags: draft.flags,
        number: u64::MAX,
        project: live_row(world, task).project,
        executor: draft.executor,
        charter_scope: draft.charter_scope,
        llm: draft.llm,
        spec: draft.spec,
        contract: draft.contract,
        numbers: tasks::Numbers { budget: draft.authority.budget.spend, spent: 0, spent_below: 0, reserved: 0 },
        authority: draft.authority,
        deadline: draft.deadline,
        funder: tasks::Funder::Task(task),
        dependencies: Box::new([]),
        holdings: Box::new([]),
        wake: draft.wake.expect("child wake"),
        recurring: None,
        tracked: draft.tracked,
    }]))
}

const PROPOSAL_REASON: &[u8] = b"one more delegate";

fn propose(action: tasks::ProposalAction, as_holder: bool) -> Op {
    Op::Propose { proposed: Proposed::Task(action), reason: PROPOSAL_REASON.into(), as_holder }
}

fn step(ops: Box<[Op]>) -> core::ProcedureStep {
    core::ProcedureStep { ops, ..core::ProcedureStep::new(core::StepEnd::Wait) }
}

#[test]
fn mixed_procedure_operations_make_one_decision_regardless_of_the_order_of_kinds() {
    const SEED: u64 = 486;
    for reverse in [false, true] {
        let (mut world, task) = procedure_with_delegation(SEED, None, None, Some(2), 4);
        let first_batch = create(Box::new([child(&world, b"amend me"), child(&world, b"cancel me")]));
        decide(&mut world, task, step(Box::new([first_batch])));
        let [amended, cancelled] = *live_row(&world, task).delegates else { panic!("two existing delegates") };
        world.send(root::Event::connector_up(1, jig::Up::Procedures(jig::procedures::Up::Wake { task })));
        let (number, connector, _, _) = *world.procedure_inputs.last().expect("due step");
        let action = proposed_batch(&world, task);
        let mut ops = [
            message(amended, b"one message"),
            create(Box::new([child(&world, b"made first"), child(&world, b"made second")])),
            amend(&world, amended, false),
            Op::Cancel { task: cancelled, reason: b"superseded".as_slice().into(), grace: None },
            propose(action.clone(), false),
        ];
        if reverse {
            ops.reverse();
        }
        let before = world.commits.len();
        decide(&mut world, task, step(Box::new(ops)));
        let made = live_row(&world, task);
        let [_, first, second] = *made.delegates else { panic!("one cancellation and two new delegates: {made:?}") };
        assert_eq!(live_row(&world, first).spec.words.as_ref(), b"made first");
        assert_eq!(live_row(&world, second).spec.words.as_ref(), b"made second");
        let proposal = made.proposal.as_ref().expect("pending batch proposal");
        assert_eq!(proposal.action, action);
        assert_eq!(proposal.reason.as_ref(), PROPOSAL_REASON);
        let outcome = connector::Record::ProcedureDelegateOutcome {
            task,
            step: number,
            child: Some(first),
            revisions: Box::new([(first, 0), (second, 0), (amended, 1)]),
        };
        assert_eq!(
            world.store.rows.get(&root::Key::Connector { number: connector, key: outcome.key() }),
            Some(&root::Record::Connector { number: connector, record: outcome })
        );
        let saved = |commit: &[root::Write], number| {
            commit.iter().rev().find_map(|write| match write {
                root::Write::Save(root::Record::Core(core::Record::Tasks(
                    tasks::Stored::Live(row) | tasks::Stored::Ended(row),
                ))) if row.number == number => Some(row.as_ref().clone()),
                _ => None,
            })
        };
        let commit = world.commits[before..]
            .iter()
            .find(|commit| saved(commit, task).is_some_and(|row| row.proposal.is_some()))
            .expect("proposal commit");
        assert!(saved(commit, first).is_some() && saved(commit, second).is_some());
        let changed = saved(commit, amended).expect("amendment commits with the proposal");
        assert_eq!(changed.spec.words.as_ref(), b"revised delegate");
        assert!(changed.inbox.iter().any(|word| word.words.as_ref() == b"one message"));
        let stopped = saved(commit, cancelled).expect("cancellation commits with the proposal");
        assert!(matches!(stopped.phase, tasks::Phase::Closing(_) | tasks::Phase::Ended(_)));
    }
}

pub(super) fn assert_refused(world: &mut World, task: u64, offset: u64, decision: core::ProcedureStep, why: Why) {
    let (step, connector, code, _) = *world.procedure_inputs.last().expect("due step");
    let step = step + offset;
    let env = world.env().with(world.env().limits.core);
    let actual = answer_connector(
        world.domain.engine_mut(),
        &env,
        connector,
        jig::Up::Procedures(jig::procedures::Up::Step { task, step, code: u32::from(code), decision }),
    );
    let actual: Vec<_> = actual.iter().collect();
    let expected = core::Request::Ask {
        connector,
        ask: core::Ask::Connector(jig::Ask::Procedures(jig::procedures::Ask::StepRefused {
            task,
            step,
            why: Refused { at: None, why },
        })),
    };
    assert_eq!(actual.len(), 1, "the only output is the connector refusal: {actual:?}");
    assert!(
        matches!(
            (&expected, actual[0]),
            (core::Request::Ask { connector: wanted, ask: core::Ask::Connector(want) },
             core::Request::Ask { connector: got, ask: core::Ask::Connector(got_ask) }) if wanted == got && want == got_ask
        ),
        "expected {expected:?}, got {actual:?}"
    );
}

#[test]
fn an_unoffered_operation_refuses_the_step_before_its_checks() {
    let (mut world, task) = program_world_with_batch(487, None, None, Some(1));
    let before = live_row(&world, task).clone();
    let tasks::Party::Task(parent) = before.requester else { panic!("a task requested the procedure") };
    let parent_before = live_row(&world, parent).clone();
    let create = create(Box::new([child(&world, b"do not make")]));
    let rejected = [
        Op::Stop { task: parent, reason: Box::new([]) },
        Op::Release { task: parent, revision: 0, again: None },
        Op::Create { batch: Batch::People(Box::new([])) },
        amend(&world, parent, true),
        Op::Propose { proposed: Proposed::Batch(Batch::Tasks(Box::new([]))), as_holder: false, reason: Box::new([]) },
        propose(proposed_batch(&world, task), true),
    ];
    let world_spec_bound = world.env().limits.core.tasks.spec_bytes as usize;
    for op in rejected {
        for offset in [0, 1] {
            assert_refused(
                &mut world,
                task,
                offset,
                core::ProcedureStep {
                    words: Some(vec![b'x'; world_spec_bound + 1].into_boxed_slice()),
                    ..step(Box::new([create.clone(), message(parent, b"do not deliver"), op.clone()]))
                },
                Why::Refusal(party::Refusal::NotOffered),
            );
        }
    }
    assert_eq!(live_row(&world, task), &before);
    assert_eq!(live_row(&world, parent), &parent_before);
}

#[test]
fn each_kind_of_procedure_operation_keeps_its_own_bound() {
    let (mut world, task) = program_world_with_batch(488, None, None, Some(1));
    let before = live_row(&world, task).clone();
    let tasks::Party::Task(parent) = before.requester else { panic!("a task requested the procedure") };
    let create = create(Box::new([child(&world, b"do not make")]));
    let propose = propose(proposed_batch(&world, task), false);
    for (operation, why) in [
        (create, tasks::Refusal::Batch),
        (propose, tasks::Refusal::Busy),
        (message(parent, b"do not deliver"), tasks::Refusal::Batch),
    ] {
        assert_refused(
            &mut world,
            task,
            0,
            step(Box::new([operation.clone(), operation])),
            Why::Problem(tasks::Problem::new(Some(task), why)),
        );
    }
    assert_eq!(live_row(&world, task), &before);
}
