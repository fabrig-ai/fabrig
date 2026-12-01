use super::super::Work;
use super::*;
use skein_lib::Queue;

fn goal_branch() -> forge::Name {
    forge::Name {
        forge: 1,
        repository: 2,
        what: forge::What::Branch(Box::new([
            b"temper".as_slice().into(),
            b"7".as_slice().into(),
            b"g7".as_slice().into(),
        ])),
    }
}

#[test]
fn a_long_resource_keeps_both_heads_in_the_drift_account() {
    let (domain, _, _) = crate::tests::live_task(Some(1), tasks::Executor::Agent { charter: 1 });
    let mut resource = goal_branch();
    let branch = [b'x'; 240];
    resource.what = forge::What::Branch(Box::new([branch.as_slice().into()]));
    let expected = [0xab; 32];
    let observed = [0xcd; 32];
    let recorded = forge::Drift {
        at: skein_lib::Wall::from_nanos(u64::MAX),
        change: forge::DriftChange::Branch { expected, observed: Some(observed) },
    };
    let mut words = resource_hold_words::drift_words(&domain.forge, &resource, Some(&recorded));
    forge::hold_words::append_recovery(u64::MAX, u64::MAX, &mut words);
    for text in [
        super::super::commit_text(&expected),
        super::super::commit_text(&observed),
        b"18446744073709551615".as_slice().into(),
        b"branch ".as_slice().into(),
    ] {
        let mut found = false;
        for part in words.as_slice().windows(text.len()) {
            if part == text.as_ref() {
                found = true;
                break;
            }
        }
        assert!(found, "whole field {text:?} in {words:?}");
    }
    assert!(words.len() <= tasks::HOLD_ACCOUNT_BYTES);
}

#[test]
fn a_failed_goal_branch_making_holds_the_goal_with_the_forge_answer() {
    let (mut domain, env, task) = crate::tests::live_task(Some(1), tasks::Executor::Agent { charter: 1 });
    let mut out = Queue::uncapped();
    out.push(forge::Request::MakeFailed {
        task,
        resource: goal_branch(),
        reason: b"forge refused permission".as_slice().into(),
    });
    let mut decision = crate::Decision::decide(&mut domain.journal, &env.limits.journal);
    super::super::outputs(&mut domain, &env, &mut decision, &mut out);
    let Some(Work::Connector(connector, up @ Up::Resources(resources::Up::Hold { source: Some(_), .. }))) =
        domain.work.pop()
    else {
        panic!("the making failure holds its goal");
    };
    super::super::tests::connector_event(&mut domain, &env, connector, up);
    let tasks::Phase::Held { why, source: Some(source), .. } =
        &jig_domain_core::test_access::core(&domain.engine).tasks.task(task).unwrap().phase
    else {
        panic!("the goal retains the making's failure");
    };
    assert_eq!(*why, tasks::Hold::EffectFailed);
    let tasks::HoldSource::Account { words, .. } = source.as_ref() else { panic!("retained forge answer") };
    assert!(
        words.starts_with(b"branch temper/7/g7 in forge 1 repository 2 could not be made: forge refused permission")
    );
}

#[test]
fn a_taking_routes_the_cores_entry_to_the_forge() {
    use jig_domain_contract::{Ask, resources};
    const ENTRY: u64 = 21;
    let (mut domain, env, task) = crate::tests::live_task(Some(1), tasks::Executor::Agent { charter: 1 });
    let connector = domain.config.forge_connector;
    let resource = super::super::hub_name(connector, &goal_branch(), &env.limits.tasks).unwrap();
    let context = jig_domain_core::test_access::core(&domain.engine).tasks.task_context(task).unwrap();
    let mut decision = crate::Decision::decide(&mut domain.journal, &env.limits.journal);
    crate::route::asks::ask(
        &mut domain,
        &env,
        &mut decision,
        connector,
        Ask::Resources(resources::Ask::Hold {
            task,
            resource: resource.clone(),
            entry: ENTRY,
            context: context.clone(),
        }),
    );
    let Some(Work::Forge(event)) = domain.work.pop() else { panic!("the forge hears the taking") };
    assert_eq!(domain.forge.resource_holder_context(&resource), Some(context.as_ref()));
    assert_eq!(event, forge::Event::ResourceHold { entry: ENTRY, task, resource });
}
