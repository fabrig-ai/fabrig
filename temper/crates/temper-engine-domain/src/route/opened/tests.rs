use super::*;

#[test]
fn opening_either_copy_ref_is_refused_before_creating_a_task() {
    let (mut domain, env, task) =
        crate::tests::live_task(None, tasks::Executor::Person(tasks::PersonAddress::Person(1)));
    let project = jig_domain_core::test_access::core(&domain.engine).tasks.task(task).unwrap().project;
    let mut repository = crate::tests::owned_repository(1);
    repository.project = project;
    repository.prefix = b"own/".as_slice().into();
    domain.forge.restore_begin(env.wall);
    let mut out = Queue::uncapped();
    forge::step(
        &mut domain.forge,
        &env.with(env.limits.forge),
        forge::Event::Restore { record: forge::Stored::Repository(repository) },
        &mut out,
    );
    for branch in [b"own/7/p7".as_slice(), b"own/7/o7"] {
        let call = forge::OpenChange {
            project,
            repository: None,
            branch: branch.into(),
            at: None,
            into: None,
            title: b"Fix a typo".as_slice().into(),
            body: None,
            budget: forge::OpenBudget::AsAllowed,
        };
        let Err(why) = member(&domain, &env, 1, call, None) else { panic!("copy source opened") };
        assert_eq!(why, forge::ApplicationOutcome::OpenRefused(forge::OpenRefusal::CopyRef { branch: branch.into() }));
    }
}
