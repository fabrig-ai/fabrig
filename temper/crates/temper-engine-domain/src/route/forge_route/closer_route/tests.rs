use super::super::forge_change::{CloseAt, CloseOutdated};
use super::super::tests::{adopted, change_choice_world, change_start_fixture};
use super::*;
use temper_engine_domain_views::closer::{landing_words, prepared_words};

const GOAL: u64 = 8;
const GOAL_BRANCH: &[u8] = b"temper/8/g8";
const OUTDATED_CLOSE: u64 = 20;
const AT: CloseAt = CloseAt {
    branch: [0x12; 32],
    landing: [0xab; 32],
    asked: true,
    refused: None,
    outdated: Some(CloseOutdated::Ancestry),
};

#[test]
fn a_catch_up_change_uses_the_outdated_closes_pinned_main() {
    const HALF_SPEND: u64 = 50; // Half of the test delegation's budget.
    const PARAMETERS: u32 = 4; // Repository, goal branch, questions and merge commit.
    let (mut fixture, fixture_env, context) = change_start_fixture();
    assert!(super::super::start_change(&mut fixture, &fixture_env, &context));
    let mut close = fixture.forge.change(context.task).unwrap().clone();
    close.base = GOAL_BRANCH.into();
    close.close_at = Some(AT);
    let (domain, mut env, delegation) = change_choice_world();
    env.limits.tasks.parameters = PARAMETERS;
    let mut origin =
        super::super::ChangeOrigin { authority: delegation.authority, tasks_left: delegation.tasks_left, source: None };
    let merge = tasks::AuthorityExecutor::Job(forge::MERGE_KIND);
    origin.authority.delegation.kinds = Box::new([merge]);
    for (subject, words) in [
        (c::Subject::Goal(GOAL), b"Catch goal 8 up from main at abababababab.".as_slice()),
        (c::Subject::Milestone(GOAL), b"Catch milestone 8 up from main at abababababab.".as_slice()),
    ] {
        let step = temper_engine_domain_procedures::closer::catch_up_delegate(
            &domain.forge,
            domain.config.forge_connector,
            &env,
            &origin,
            &adopted(1),
            &close,
            subject,
            HALF_SPEND,
            domain.deployment().budgets,
        )
        .unwrap();
        assert_eq!(step.spec.words.as_ref(), words);
        assert_eq!(
            step.spec.parameters.as_ref(),
            &[
                tasks::Parameter::Resource {
                    name: 1,
                    connector: domain.config.forge_connector,
                    resource: forge::tag(1, 1)
                },
                tasks::Parameter::Bytes { name: 2, value: GOAL_BRANCH.into() },
                tasks::Parameter::Number { name: 14, value: 2 },
                tasks::Parameter::Bytes {
                    name: 16,
                    value: b"abababababababababababababababababababababababababababababababab".as_slice().into()
                },
            ]
        );
        assert!(step.authority.delegation.kinds.contains(&merge));
    }
}

#[test]
fn an_unavailable_catch_up_explains_what_it_lacks() {
    let merge = [tasks::AuthorityExecutor::Job(forge::MERGE_KIND)];
    for (declared, kinds, expected) in [
        (false, merge.as_slice(), "the engine declares no merge job kind"),
        (true, &[], "its authority does not delegate to the merge job"),
    ] {
        let lack = catch_up::lack(declared, kinds).expect("catch-up is unavailable");
        let words = forge::closer_words::outdated(OUTDATED_CLOSE, b"main", AT, CloseOutdated::Ancestry, Err(lack));
        let expected = skein_lib::bytes::concat(&[
            b"the close step's change T20 found the goal's branch at 121212121212 outdated: its ancestry was incomplete; the closer can't catch it up from main: ",
            expected.as_bytes(),
            b". Merge main into the goal's branch and release the closer to close again.",
        ]);
        assert_eq!(words, expected);
    }
    assert_eq!(catch_up::lack(true, &merge), None);
}

#[test]
fn a_closers_landing_uses_the_goal_title_and_draft() {
    assert_eq!(landing_words(b"TITLE\n\nBuild PATH.\nDraft: PATH").as_ref(), b"TITLE\n\nDraft: PATH");
    assert_eq!(landing_words(b"TITLE\n\nOther words").as_ref(), b"TITLE");
}

#[test]
fn a_recheck_at_a_stale_revision_leaves_the_new_acceptance_hold_untouched() {
    const PROJECT: u32 = 1;
    let executor = tasks::Executor::Procedure { connector: 0, code: super::super::GOAL_CLOSER_CODE };
    let (mut domain, env, task) = crate::tests::live_task(None, executor);
    let mut row = forge::CloserRow {
        task,
        goal: GOAL,
        closer: c::Closer::new(),
        making: None,
        close_changes: Box::new([]),
        catch_up_changes: Box::new([]),
        superseded: Box::new([]),
        landing_changes: Box::new([]),
        relay: c::relay::Relay::new(),
        done: false,
    };
    row.closer.acceptance.stands = c::AcceptanceStands::Held;
    row.closer.acceptance.set = Box::new([1, 2]);
    row.closer.acceptance.left = Box::new([1, 2]);
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    let source = super::super::holds::source(&domain, None, view::acceptance_hold_words(PROJECT, &row.closer));
    assert!(super::super::holds::apply_from(
        &mut domain,
        &env,
        &mut decision,
        task,
        tasks::Hold::Procedure,
        &source,
        resources::HoldFence::Unheld,
    ));
    let revision = domain.forge.task_hold(task).expect("first hold").1;

    row.closer.acceptance.left = Box::new([2]);
    let source = super::super::holds::source(&domain, None, view::acceptance_hold_words(PROJECT, &row.closer));
    assert!(super::super::holds::apply_from(
        &mut domain,
        &env,
        &mut decision,
        task,
        tasks::Hold::Procedure,
        &source,
        resources::HoldFence::Revision(revision),
    ));
    let current = domain.forge.task_hold(task).expect("new hold").1;
    assert!(current > revision);
    crate::route::forge_event(&mut domain, &env, &mut decision, forge::Event::Closer { row: row.clone() });
    assert!(domain.forge.goal_acceptance(PROJECT, GOAL, Some(&row.closer.acceptance.set)).left.is_empty());

    recheck_acceptance(&mut domain, &env, &mut decision, task, PROJECT, revision);
    assert_eq!(domain.forge.closer(task), Some(&row), "a stale release must not keep the new check passed");
    assert_eq!(domain.forge.task_hold(task).expect("new hold remains").1, current);
}

#[test]
fn prepared_words_name_the_listed_plan_and_count_omissions() {
    let files = [b"a.md".as_slice().into(), b"z.md".as_slice().into()];
    let title = || Box::from(b"Title".as_slice());
    assert_eq!(
        prepared_words(GOAL, title(), &files, 2).as_ref(),
        b"Title\n\nGoal 8's plan stays on its record in temper and lands nothing: .goal/a.md, .goal/z.md, and 2 more."
    );
    assert_eq!(prepared_words(GOAL, title(), &[], 2).as_ref(), b"Title");
}
