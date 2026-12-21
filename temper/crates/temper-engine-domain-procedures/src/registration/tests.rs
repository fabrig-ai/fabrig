use super::*;
use skein_lib::{Time, Wall};
use temper_engine_step_kit::{start::limits, task_rows::live_procedure};

#[test]
fn a_held_way_change_opens_its_pull_without_a_producer() {
    const CONNECTOR: u16 = 0;
    const TASK: u64 = 80;
    const BRANCH: &[u8] = b"temper/92/g92";
    const RECIPE: &[u8] = br#"into = "base"
questions = "up"
gates = []
rules = []
landing = { ci = true, up_to_date = true, approvals = [] }
"#;
    let mut forge = crate::change::tests::adopted();
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits() };
    let settings = WorkSettings::new(&jig_test_profile::start_values::core_config(1, 1).defaults);
    let domain = live_procedure(&env, TASK, CONNECTOR, CHANGE_CODE);
    let mut context = domain.run_context(TASK).expect("procedure context");
    context.project = 5;
    context.requester = tasks::Party::Task(93);
    for (task, branch, expected) in [
        (TASK, Some(BRANCH), forge_change::State::Opening { requested: false }),
        (TASK + 1, None, forge_change::State::Producing { requested: false }),
    ] {
        context.task = task;
        context.spec.parameters = [
            tasks::Parameter::Resource { name: 1, connector: CONNECTOR, resource: forge::tag(1, 1) },
            tasks::Parameter::Bytes { name: 2, value: b"main".as_slice().into() },
            tasks::Parameter::Bytes { name: forge::WAY_CHANGE, value: RECIPE.into() },
        ]
        .into_iter()
        .chain(branch.map(|branch| tasks::Parameter::Bytes { name: 3, value: branch.into() }))
        .collect();
        let input = Inputs {
            forge: &mut forge,
            settings: &settings,
            models: &[],
            connector: CONNECTOR,
            close_kind: None,
            write_kind: None,
        };
        let started = start(input, &mut Queue::uncapped(), &env, &context, None, None);
        assert!(matches!(started, Some(Started::Ready { .. })), "{branch:?}: {started:?}");
        assert_eq!(forge.change(task).expect("registered change").change.state, expected, "{branch:?}");
    }
}
