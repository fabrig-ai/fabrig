//! The change's step carries what its authority and its live delegates give the merge job and the producer's wait.
use super::super::{forge, tasks};
use super::*;
use jig_domain_contract::ops::DelegateState;

/// The change's step, with its task's authority and delegates as given.
fn step_of(kinds: &[tasks::AuthorityExecutor], delegates: &[(Child, tasks::Phase)]) -> (bool, bool) {
    let (mut domain, env, mut context) = change_start_fixture();
    let task = context.task;
    context.authority.delegation.kinds = kinds.into();
    let mut states = skein_lib::List::uncapped();
    let mut child_task = 100_u64;
    for (child, phase) in delegates {
        let state = child.state(&context, domain.config.forge_connector, child_task, phase.clone());
        states.push(state).expect("room for test delegates");
        child_task = child_task.checked_add(1).expect("fixture task number");
    }
    context.delegates = states.into_boxed();
    domain.forge.keep_procedure_context(context);
    let mut row = task_change_row(task, None);
    row.repository = adopted(1).provider;
    restore_forge_with_engine_waits(&mut domain, &env, forge::Stored::Change(Box::new(row)));
    let forge::Event::StepChange { merge_job, heard, .. } =
        super::super::change_step(&domain, &env, task, 1, adopted(1).provider, b"main", false)
    else {
        panic!("the root offers the change step")
    };
    (merge_job, heard.delegate_live)
}

/// The merge job is the change's only where its authority delegates to that job kind.
#[test]
fn a_change_uses_the_merge_job_only_where_its_authority_delegates_to_it() {
    let merge = tasks::AuthorityExecutor::Job(forge::MERGE_KIND);
    let prepare = tasks::AuthorityExecutor::Job(forge::PREPARE_KIND);
    let charter = tasks::AuthorityExecutor::Charter(2);
    let kinds: &[(&[tasks::AuthorityExecutor], bool)] =
        &[(&[merge], true), (&[prepare, charter, merge], true), (&[prepare, charter], false), (&[], false)];
    for &(kinds, expected) in kinds {
        assert_eq!(step_of(kinds, &[]).0, expected, "{kinds:?}");
    }
}

#[derive(Clone, Copy)]
enum Child {
    Change,
    Gate,
    MergeJob,
    Foreign,
}

impl Child {
    fn state(self, context: &tasks::RunContext, connector: u16, task: u64, phase: tasks::Phase) -> DelegateState {
        let (executor, contract) = match self {
            Self::Change => (
                tasks::Executor::Agent { charter: 2 },
                tasks::Contract::Change { connector, kind: 2, words: 128, choices: Box::new([]) },
            ),
            Self::Foreign => (
                tasks::Executor::Agent { charter: 2 },
                tasks::Contract::Change {
                    connector: connector.checked_add(1).expect("another fixture connector"),
                    kind: 2,
                    words: 128,
                    choices: Box::new([]),
                },
            ),
            Self::Gate => (tasks::Executor::Agent { charter: 3 }, tasks::Contract::Verdict { choices: Box::new([]) }),
            Self::MergeJob => (tasks::Executor::Job { kind: forge::MERGE_KIND }, tasks::Contract::Job { bytes: 512 }),
        };
        DelegateState {
            task,
            spec: context.spec.clone(),
            executor,
            contract,
            phase,
            revisions: context.revisions,
            gathering_delegates: Box::new([]),
        }
    }
}

/// A producer still running keeps a conflict waiting, whichever delegate is the change's current one.
#[test]
fn a_live_producer_or_job_of_the_change_keeps_its_conflict_waiting() {
    use tasks::{Active, Ending, Phase};
    let ended = Phase::Ended(Ending::Failed { reason: Box::from(b"stopped".as_slice()) });
    let idle = Phase::Active(Active::Idle);
    let none: &[(Child, Phase)] = &[];
    for (name, delegates, expected) in [
        ("no delegate", none, false),
        ("a producer waiting", &[(Child::Change, Phase::Waiting)], true),
        ("a producer idle", &[(Child::Change, idle.clone())], true),
        ("a producer ended", &[(Child::Change, ended.clone())], false),
        ("a gate running", &[(Child::Gate, idle.clone())], false),
        ("a producer displaced by a gate", &[(Child::Change, idle.clone()), (Child::Gate, idle.clone())], true),
        ("a producer ended beside a gate", &[(Child::Change, ended), (Child::Gate, idle.clone())], false),
        ("a merge job waiting", &[(Child::MergeJob, Phase::Waiting)], true),
        ("a change of another connector", &[(Child::Foreign, idle)], false),
    ] {
        assert_eq!(step_of(&[], delegates).1, expected, "{name}");
    }
}
