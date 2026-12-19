//! The change's step carries what its authority and its live delegates give the merge job and the producer's wait.
use super::super::{forge, tasks};
use super::*;
use jig_domain_contract::ops::DelegateState;

/// The change's step, with its task's authority and delegates as given.
fn step_of(
    kinds: Box<[tasks::AuthorityExecutor]>,
    delegates: impl FnOnce(&tasks::RunContext, u16) -> Box<[DelegateState]>,
) -> (bool, bool) {
    let (mut domain, env, mut context) = change_start_fixture();
    let task = context.task;
    context.authority.delegation.kinds = kinds;
    context.delegates = delegates(&context, domain.config.forge_connector);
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
    let others = [tasks::AuthorityExecutor::Job(forge::PREPARE_KIND), tasks::AuthorityExecutor::Charter(2)];
    for (kinds, expected) in
        [(vec![merge], true), (vec![others[0], others[1], merge], true), (others.to_vec(), false), (vec![], false)]
    {
        assert_eq!(step_of(kinds.clone().into(), |_, _| Box::new([])).0, expected, "{kinds:?}");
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
                tasks::Contract::Change { connector: connector + 1, kind: 2, words: 128, choices: Box::new([]) },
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
    let ended = || Phase::Ended(Ending::Failed { reason: Box::from(b"stopped".as_slice()) });
    let idle = || Phase::Active(Active::Idle);
    for (name, delegates, expected) in [
        ("no delegate", vec![], false),
        ("a producer waiting", vec![(Child::Change, Phase::Waiting)], true),
        ("a producer idle", vec![(Child::Change, idle())], true),
        ("a producer ended", vec![(Child::Change, ended())], false),
        ("a gate running", vec![(Child::Gate, idle())], false),
        ("a producer displaced by a gate", vec![(Child::Change, idle()), (Child::Gate, idle())], true),
        ("a producer ended beside a gate", vec![(Child::Change, ended()), (Child::Gate, idle())], false),
        ("a merge job waiting", vec![(Child::MergeJob, Phase::Waiting)], true),
        ("a change of another connector", vec![(Child::Foreign, idle())], false),
    ] {
        let live = step_of(Box::new([]), |context, connector| {
            delegates
                .iter()
                .enumerate()
                .map(|(index, (child, phase))| {
                    child.state(context, connector, 100 + u64::try_from(index).unwrap(), phase.clone())
                })
                .collect()
        })
        .1;
        assert_eq!(live, expected, "{name}");
    }
}
