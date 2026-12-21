//! Standing role follows: their delegation and words notices.
use super::{Box, Domain, Env, List, Work, forge, procedures, seeded, tasks};
use crate::tests::resume_fixture as fixture;
use jig_domain_contract::{Connector, Up, settings::Budgets};
use jig_domain_core::test_access;
use skein_lib::{Time, Wall};
use temper_engine_domain_procedures::follow::end_words;

#[test]
fn a_role_follow_inherits_authority_with_capped_spend_even_when_budgets_are_off() {
    const PROJECT: u32 = 1;
    const ROLE: u64 = 20;
    const FOLLOW_TASK: u64 = 21;
    const SEED_CEILING: u64 = 60;
    const ROLE_DEPTH: u32 = 3;
    const FOLLOW_DEPTH: u32 = 2;
    const ROLE_TASKS: u32 = 4;
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits: fixture::limits() };
    let mut domain = Domain::new(fixture::config(7), &env.limits).expect("fixture configuration");
    let connector = domain.config.forge_connector;
    let row = forge::FollowRow {
        project: PROJECT,
        follow: 1,
        source: skein_forge::api::Repository { forge: 1, repository: 1 },
        branch: b"main".as_slice().into(),
        heard: None,
        task: None,
        stopped: None,
        queue: Box::new([]),
        skips: Box::new([]),
        parity: None,
        questions: Box::new([]),
        pending: None,
    };
    let seed_authority = temper_engine_step_kit::assignment::held_assignment().run.authority;
    for (name, budgets, owner_budget, spend) in [
        ("owner balance caps spend", Budgets::On, 40, 40),
        ("seed ceiling caps spend", Budgets::On, 200, SEED_CEILING),
        ("an empty balance still allows a delegate", Budgets::Off, 0, 0),
    ] {
        test_access::core_mut(&mut domain.engine).counters =
            crate::Counters::new(crate::Deployment { budgets, ..domain.deployment() });
        domain.refresh_status(&env);
        let mut authority = seed_authority.clone();
        authority.delegation = tasks::Delegation {
            kinds: Box::new([tasks::AuthorityExecutor::Charter(1)]),
            tasks: ROLE_TASKS,
            depth: ROLE_DEPTH,
        };
        authority.budget.spend = owner_budget;
        authority.notes = tasks::Scopes::PROJECT;
        let context = procedures::DelegationContext {
            project: PROJECT,
            requester: tasks::Party::Person(1),
            deciding: true,
            authority,
            numbers: tasks::Numbers { budget: owner_budget, spent: 0, spent_below: 0, reserved: 0 },
            tasks_left: ROLE_TASKS,
        };
        let seed = procedures::RepairSeed {
            number: FOLLOW_TASK,
            project: PROJECT,
            funder: tasks::Funder::Period { project: PROJECT, period: 1 },
            opens: (None, None),
            authority: seed_authority.clone(),
            budget: SEED_CEILING,
        };
        let owner = forge::settings::FollowOwner::Task(ROLE);
        assert!(seeded(&mut domain, &env, row.clone(), owner, List::uncapped(), seed, Some(&context)), "{name}");

        let mut follow = None;
        let mut delegate = None;
        while let Some(work) = domain.work.pop() {
            if let Work::Forge(forge::Event::Follow { row }) = work {
                follow = Some(row);
            } else if let Work::Connector(
                to,
                Up::Procedures(procedures::Up::MakeApplicationDelegate { task, batch, .. }),
            ) = work
            {
                delegate = Some((to, task, batch));
            }
        }
        let follow = follow.expect("the seeded follow row is queued");
        assert_eq!((follow.task, follow.stopped), (Some(FOLLOW_TASK), None), "{name}");
        let (to, task, batch) = delegate.expect("the role's delegate is requested");
        let [child] = batch.as_ref() else { panic!("one follow delegate: {name}") };
        assert_eq!((to, task), (Connector(connector), ROLE), "{name}");
        assert_eq!(child.number, FOLLOW_TASK, "{name}");
        assert_eq!(child.executor, tasks::Executor::Procedure { connector, code: super::super::FOLLOW_CODE }, "{name}");
        assert_eq!(child.funder, tasks::Funder::Task(ROLE), "{name}");
        assert_eq!(child.numbers.budget, spend, "{name}");
        assert_eq!(child.authority.budget.spend, spend, "{name}: spend ceiling");
        assert_eq!(child.authority.budget.deadline, context.authority.budget.deadline, "{name}: inherited deadline");
        assert_eq!(child.authority.delegation.depth, FOLLOW_DEPTH, "{name}: one level of authority used");
        assert_eq!(child.authority.delegation.tasks, context.authority.delegation.tasks, "{name}: inherited task room");
        assert_eq!(child.authority.delegation.kinds, context.authority.delegation.kinds, "{name}: inherited executors");
        assert_eq!(child.authority.tools, context.authority.tools, "{name}: inherited tools");
        assert_eq!(child.authority.models, context.authority.models, "{name}: inherited models");
        assert_eq!(child.authority.grants, context.authority.grants, "{name}: inherited grants");
        assert_eq!(child.authority.notes, context.authority.notes, "{name}: inherited note scopes");
        assert_eq!(
            child.authority.note_resources, context.authority.note_resources,
            "{name}: inherited note resources"
        );
    }
}

#[test]
fn a_role_end_message_cuts_only_the_reason() {
    const FOLLOW: u32 = 1;
    const CHANGE: u64 = 20;
    const AFTER: [u8; 32] = [0xab; 32];
    const EXPECTED: &[u8] = "Follow 1's change 20 ended without landing: revise é…\n\nStart it again or skip it with your follow tool: landing abababababababababababababababababababababababababababababababab.".as_bytes();
    // One more byte than the expected line leaves half of the next character.
    const MESSAGE_BYTES: usize = EXPECTED.len() + 1;
    let words = end_words(FOLLOW, CHANGE, "revise ééé before trying again".as_bytes(), &AFTER, MESSAGE_BYTES);
    assert_eq!(words.as_ref(), EXPECTED);
}
