//! A goal's landing change keeps its goal's title, its branch and the goal's held recipe.
use super::super::{ChangeOrigin, forge, tasks};
use super::{adopted, change_choice_world};
use temper_engine_domain_procedures::change::{ChangeHead, build_change};
use temper_engine_domain_views::closer::landing_words;

const BRANCH: &[u8] = b"temper/92/g92";
const RECIPE: &[u8] = b"format = 1\n[change]\nquestions = 'up'\n";

#[test]
fn a_goals_landing_change_is_made_with_its_first_line_its_branch_and_the_held_recipe() {
    let (domain, mut env, context) = change_choice_world();
    env.limits.tasks.parameters = 8;
    let origin = ChangeOrigin { authority: context.authority.clone(), tasks_left: context.tasks_left, source: None };
    let repository = adopted(1);
    for (goal_words, title, words) in [
        (b"Land the goal\r\nWhat it built: ...".as_slice(), b"Land the goal".as_slice(), b"Land the goal".as_slice()),
        (b"Land the goal\nWhat it built: ...", b"Land the goal", b"Land the goal"),
        (
            b"  Land v1.2. Keep punctuation!  \nWhat it built: ...",
            b"  Land v1.2. Keep punctuation!  ",
            b"  Land v1.2. Keep punctuation!  ",
        ),
        (b"Land the goal\n\nBuild PATH.\nDraft: PATH", b"Land the goal", b"Land the goal\n\nDraft: PATH"),
    ] {
        let change = crate::ChangeCall::words(landing_words(goal_words), None);
        let delegate = match build_change(
            &domain.forge,
            domain.config.forge_connector,
            &env,
            &origin,
            &change,
            &repository,
            b"main".as_slice().into(),
            ChangeHead::Held(BRANCH.into()),
            Some(RECIPE),
            50,
            domain.deployment().budgets,
        ) {
            Ok(delegate) => delegate,
            Err(why) => panic!("{goal_words:?}: a landing fits: {why:?}"),
        };
        assert_eq!(delegate.spec.words.as_ref(), words, "{goal_words:?}");
        assert_eq!(
            delegate.spec.parameters.as_ref(),
            &[
                tasks::Parameter::Resource {
                    name: 1,
                    connector: domain.config.forge_connector,
                    resource: forge::tag(1, 1)
                },
                tasks::Parameter::Bytes { name: 2, value: b"main".as_slice().into() },
                tasks::Parameter::Bytes { name: 3, value: BRANCH.into() },
                tasks::Parameter::Bytes { name: 10, value: title.into() },
                tasks::Parameter::Bytes { name: forge::WAY_CHANGE, value: RECIPE.into() },
            ],
            "{goal_words:?}"
        );
    }
}

#[test]
fn an_admitted_closer_step_is_recorded_beside_its_kind_and_the_closer_waits_on_its_landing() {
    use super::super::{Work, closer_route, forge};
    use temper_engine_domain_forge_closer as c;
    const GOAL: u64 = 92;
    const LANDING: u64 = 97;
    let executor = tasks::Executor::Procedure { connector: 0, code: super::super::GOAL_CLOSER_CODE };
    for (step, close_changes, landing_changes, landing) in
        [(c::Step::Land, &[][..], &[LANDING][..], Some(LANDING)), (c::Step::Close, &[LANDING][..], &[][..], None)]
    {
        let (mut domain, env, task) = crate::tests::live_task(None, executor);
        let row = forge::CloserRow {
            task,
            goal: GOAL,
            closer: c::Closer::new(),
            making: Some(step),
            close_changes: Box::new([]),
            catch_up_changes: Box::new([]),
            superseded: Box::new([]),
            landing_changes: Box::new([]),
            relay: c::relay::Relay::new(),
            done: false,
        };
        let environment = crate::route::environment_forge(&env);
        forge::step(&mut domain.forge, &environment, forge::Event::Closer { row }, &mut skein_lib::Queue::uncapped());
        domain.work = skein_lib::Queue::uncapped();
        closer_route::made(&mut domain, task, 1, Some(LANDING), &[]);
        let Some(Work::Forge(forge::Event::Closer { row })) = domain.work.pop() else {
            panic!("the closer's row is saved: {step:?}")
        };
        assert_eq!(row.close_changes.as_ref(), close_changes, "{step:?}");
        assert_eq!(row.landing_changes.as_ref(), landing_changes, "{step:?}");
        assert_eq!(row.closer.landing, landing, "{step:?}");
        assert_eq!(row.closer.running, Some(c::Running { step, change: LANDING }), "{step:?}");
        assert_eq!(row.making, None);
    }
}
