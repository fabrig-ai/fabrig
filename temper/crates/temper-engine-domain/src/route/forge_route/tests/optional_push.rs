use super::{BriefEnv, adopted, ask_brief, fresh_procedure_forge, restore_forge_with_engine_waits};
use crate::{Decision, Domain, ForgeStart, Work, route::forge_route};
use alloc::boxed::Box;
use jig_domain_contract::{Ask, Up, effects, ops, parts};
use jig_domain_core::test_access;
use temper_engine_domain_forge as forge;

#[test]
fn a_run_claims_its_branch_push_only_where_the_engine_kept_it() {
    for (modify, verdict, optional, writes) in [
        (true, effects::Answer::Allow, [false].as_slice(), false),
        (true, effects::Answer::Allow, [true].as_slice(), true),
        (false, effects::Answer::Allow, [].as_slice(), false),
        (true, effects::Answer::Refuse, [].as_slice(), false),
    ] {
        let Fixture { mut domain, env, task, name, branch, resource } = fixture();
        let requester = ops::Party::Deployment { project: 1 };
        let mut plan = crate::tests::brief_plan(&env, task, requester, task, Box::new([]));
        let executor = plan.executor;
        plan.write_verdict = verdict;
        let tools = test_access::core(&domain.engine).charter(1).unwrap().policy.tools;
        plan.workspace_policy = Some(parts::WorkspacePolicy { tools, inspect: true, modify, shell: false });
        ask_brief(&mut domain, &env, parts::Ask::Plan(Box::new(plan)));
        let Some(Work::Connector(_, Up::Parts(parts::Up::Planned { workspace: parts::Workspace::Items(items), .. }))) =
            domain.work.pop()
        else {
            panic!("the forge planned one workspace");
        };
        assert!(items.writes.is_empty());
        assert!(items.holds.is_empty());
        if optional.is_empty() {
            assert!(items.optional.is_empty());
        } else {
            let [choice] = items.optional.as_ref() else { panic!("one optional push") };
            assert_eq!(choice.hold.as_ref(), Some(&resource));
            assert_eq!(choice.write.effect.kind, 2);
            let home = domain.forge.home(1).unwrap();
            assert_eq!(
                choice.write.effect.name,
                forge_route::resource_name(home, &name.what, env.limits.authority.segments).unwrap()
            );
            assert_eq!(choice.write.held, effects::Writer::Task);
        }
        assert!(domain.forge.hold(&name).is_none(), "planning takes no hold");

        let part = items.token;
        let attempt = 1;
        let request = skein_lib::Token::new(109);
        ask_claim(
            &mut domain,
            &env,
            parts::Ask::Claim { request, task, attempt, part, requester, executor, optional: optional.into() },
        );
        let mut answer = None;
        while let Some(work) = domain.work.pop() {
            if let Work::Connector(_, Up::Parts(parts::Up::Claim { request, part, taken })) = work {
                assert!(answer.replace((request, part, taken)).is_none());
            }
        }
        assert_eq!(answer, Some((request, part, true)));
        assert_eq!(domain.forge.hold(&name).is_some(), writes, "Claim takes only the selected hold");
        ask_claim(
            &mut domain,
            &env,
            parts::Ask::Claimed { task, attempt, part, requester, executor, optional: optional.into() },
        );
        if writes {
            assert_eq!(domain.forge.hold(&name).unwrap().writer, Some(forge::Writer::Run { task, attempt }));
        } else {
            assert!(domain.forge.hold(&name).is_none(), "Claimed records no writer for a dropped push");
        }

        let kept = domain.run_workspaces.remove(&(task, part)).unwrap();
        let [checkout] = kept.run.workspace.repositories.as_ref() else { panic!("one checkout handed over") };
        assert_eq!(checkout.start, ForgeStart::Base(b"main".as_slice().into()));
        assert_eq!(checkout.push.as_deref(), writes.then_some(branch.as_ref()));
        assert_eq!(checkout.save.is_some(), writes);
        assert_eq!(checkout.landing, None);
        assert!(!checkout.delivers);
    }
}

struct Fixture {
    domain: Domain,
    env: BriefEnv,
    task: u64,
    name: forge::Name,
    branch: Box<[u8]>,
    resource: jig_domain_contract::resources::Name,
}

fn fixture() -> Fixture {
    let (mut domain, mut env, task) = crate::tests::live_task(None, ops::Executor::Agent { charter: 1 });
    env.limits.authority.segments = env.limits.forge.authority_segments;
    domain.forge.restore_begin(env.wall);
    fresh_procedure_forge(&mut domain, &env);
    let mut repository = adopted(1);
    repository.project = 1;
    let branch = forge_route::tree_branch(&repository, task, b'r', task, None, env.limits.forge.name_bytes).unwrap();
    let name = forge::Name {
        forge: repository.provider.forge,
        repository: repository.provider.repository,
        what: forge_route::branch_what(&branch, env.limits.forge.name_bytes).unwrap(),
    };
    restore_forge_with_engine_waits(&mut domain, &env, forge::Stored::Repository(repository));
    let resource = forge_route::hub_name(domain.config.forge_connector, &name, &env.limits.tasks).unwrap();
    let context = test_access::core(&domain.engine).tasks.run_context(task).unwrap();
    domain.forge.resource_taken(resource.clone(), context);
    Fixture { domain, env, task, name, branch, resource }
}

fn ask_claim(domain: &mut Domain, env: &BriefEnv, ask: parts::Ask) {
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    let connector = domain.config.forge_connector;
    crate::route::asks::ask(domain, env, &mut decision, connector, Ask::Parts(ask));
    crate::tests::accept_step(domain, env, decision);
}
