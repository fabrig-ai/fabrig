//! Client and run batches outside a way.
use super::{Decision, Delegate, Domain, Env, Limits, work};
use alloc::boxed::Box;
use jig_domain_contract::{
    ops::{Act, Actor},
    requests::ApplicationScope,
};
use jig_domain_core_vocabulary::{people, tasks};
use skein_lib::{Decimal, bytes};
use temper_engine_domain_procedures::{work_roots, work_tools};
use temper_engine_domain_ways::work::{offers, tool_refusal_words};

pub(super) fn party(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    act: &Act,
) -> Option<people::Refusal> {
    let Actor::Party { sign_in, .. } = act.by else { return None };
    let project = match act.scope {
        ApplicationScope::Project(project) => project,
        ApplicationScope::Deployment => people::DEPLOYMENT,
        ApplicationScope::Own => return None,
    };
    let at = work_roots::party(&domain.forge, domain.config.forge_connector, project, act)?;
    // Leave authentication and inaccessible projects to jig; do not disclose their catalogue.
    let frame = super::page_reads::frame(domain, env, decision, sign_in).ok()?;
    let visible = if project == people::DEPLOYMENT {
        frame.deployment_role.is_some()
    } else {
        super::kinds::member(domain, env, decision, &frame, project)
    };
    if !visible {
        return None;
    }
    Some(people::Refusal::Recipe { words: refusal(domain, project, at, b"", b"a root of work") })
}

pub(super) fn run(domain: &Domain, caller: &tasks::RunContext, batch: &[Delegate], tool: &[u8]) -> Option<Box<[u8]>> {
    let at = work_roots::run(&domain.forge, domain.config.forge_connector, caller, batch)?;
    let prefix = bytes::concat(&[tool, b": "]);
    let words = refusal(domain, caller.project, at, &prefix, b"work");
    Some(if work_tools::role(caller) { role_refusal(caller, &words) } else { words })
}

fn refusal(domain: &Domain, project: u32, at: usize, prefix: &[u8], what: &[u8]) -> Box<[u8]> {
    let position = Decimal::of(u64::try_from(at).expect("bounded batch").saturating_add(1));
    let digits = Decimal::of(u64::from(project));
    let name = work::offers::project_name(domain, project, &digits);
    let ways = match work::catalog(domain, project) {
        Ok(catalog) => bytes::concat(&[name, b" offers ", &offers::start_names(&catalog)]),
        Err(why) => bytes::concat(&[name, b": ", &tool_refusal_words(why)]),
    };
    bytes::concat(&[prefix, b"task ", position.as_bytes(), b" would be ", what, b", which starts in a way; ", &ways])
}

fn role_refusal(caller: &tasks::RunContext, words: &[u8]) -> Box<[u8]> {
    let granted = match work_tools::role_grant(caller) {
        Ok(Some(grant)) => bytes::concat(&[b"granted ways: ", &offers::list_names(&grant.ways)]),
        Ok(None) => b"no grant; use the project's default way".as_slice().into(),
        Err(faults) => bytes::concat(&[b"the grant does not read: ", &work_tools::grant_fault(&faults)]),
    };
    bytes::concat(&[words, b"; a standing role starts work with start; ", &granted])
}

#[cfg(test)]
#[path = "roots/tests.rs"]
mod role_refusal_tests;

#[cfg(test)]
#[expect(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "tests build fixtures and compare texts with iterators, strings and vectors"
)]
mod tests {
    use super::run;
    use crate::tests::resume_fixture;
    use crate::{Delegate, Domain, Record};
    use jig_domain_core_vocabulary::{people, tasks};
    use temper_engine_domain_forge as forge;
    use temper_engine_step_kit::{goal_hold, project_charters::owned_repository};

    const IMPLEMENTER: u32 = 2;
    const ASK: &str = "a standing role starts work with start";

    /// The deployment as it restarts, its project's home read-only, writable or none.
    fn project(home: Option<bool>) -> Domain {
        let records: Vec<Record> = home
            .map(|push| {
                let mut repository = forge::Repository { project: 1, ..owned_repository(1) };
                repository.kinds.push = push;
                Record::Forge { row: Box::new(forge::Stored::Repository(repository)) }
            })
            .into_iter()
            .collect();
        let (domain, _) =
            resume_fixture::root_with_records(resume_fixture::config(7), &resume_fixture::limits(), &records);
        domain
    }

    fn role(words: &str) -> tasks::RunContext {
        let mut row = goal_hold::holder(Box::new([]));
        row.ended_by = tasks::EndedBy::Standing;
        row.recipe = None;
        row.recipes = None;
        row.work_root = None;
        row.spec.words = words.as_bytes().into();
        row
    }

    fn member(executor: tasks::Executor) -> Delegate {
        let held = goal_hold::holder(Box::new([]));
        Delegate {
            charter: None,
            recipe: None,
            recipes: None,
            executor,
            charter_scope: tasks::CharterScope::Project,
            spec: tasks::Spec {
                job: None,
                asks: false,
                words: b"Read the examples".as_slice().into(),
                parameters: Box::new([]),
                inputs: Box::new([]),
            },
            contract: tasks::Contract::Report { words: 64 },
            authority: tasks::Authority { tools: tasks::Tools(0), ..held.authority },
            deadline: tasks::Deadline::Named,
            llm: None,
            symbolic_grants: Box::new([]),
            dependencies: Box::new([]),
            wake: None,
            wake_mark: false,
            tracked: None,
            label: 0,
            flags: tasks::Flags::PLAIN,
            budget: people::Budget::Named,
        }
    }

    fn person() -> Delegate {
        member(tasks::Executor::Person(tasks::PersonAddress::Person(1)))
    }

    fn leaf() -> Delegate {
        member(tasks::Executor::Agent { charter: IMPLEMENTER })
    }

    fn tracked() -> Delegate {
        Delegate { tracked: Some(1), ..leaf() }
    }

    fn delegating() -> Delegate {
        let mut member = leaf();
        member.authority.delegation =
            tasks::Delegation { kinds: Box::new([tasks::AuthorityExecutor::Charter(IMPLEMENTER)]), tasks: 1, depth: 1 };
        member
    }

    fn change() -> Delegate {
        member(tasks::Executor::Procedure { connector: 1, code: temper_engine_domain_translate::CHANGE_CODE })
    }

    fn words(domain: &Domain, caller: &tasks::RunContext, batch: &[Delegate]) -> Option<String> {
        run(domain, caller, batch, b"delegate").map(|words| String::from_utf8_lossy(&words).into_owned())
    }

    #[test]
    fn a_standing_role_makes_person_tasks_and_plain_leaves_but_no_work_outside_a_way() {
        let granted = role("Watch\n\nWays: deliver, give\n");
        let ungranted = role("Watch without a grant");
        let ways = "1 offers change, goal, milestone";
        let refused = |at: usize, grant: &str| {
            Some(format!("delegate: task {at} would be work, which starts in a way; {ways}; {ASK}; {grant}"))
        };
        let no_grant = "no grant; use the project's default way";
        let no_home = project(None);
        for (what, caller, batch, expected) in [
            (
                "a tracked task after a person's",
                &granted,
                vec![person(), tracked()],
                refused(2, "granted ways: deliver, give"),
            ),
            (
                "a task that may delegate",
                &granted,
                vec![person(), delegating()],
                refused(2, "granted ways: deliver, give"),
            ),
            ("a change procedure", &granted, vec![person(), change()], refused(2, "granted ways: deliver, give")),
            ("no grant: the project's default way", &ungranted, vec![person(), tracked()], refused(2, no_grant)),
            ("the first work member is named", &ungranted, vec![change(), tracked()], refused(1, no_grant)),
            (
                "a grant that does not read: where",
                &role("Watch\n\nMay set: ci\n"),
                vec![tracked()],
                refused(1, "the grant does not read: line 3: `May set:` needs a `Ways:` line"),
            ),
            ("a person's task", &granted, vec![person()], None),
            ("a plain leaf, with no home to hold a branch", &granted, vec![person(), leaf()], None),
        ] {
            assert_eq!(words(&no_home, caller, &batch), expected, "{what}");
        }
        // A plain leaf holds the home's branch where the home is writable, and no branch where it is read-only.
        assert_eq!(words(&project(Some(false)), &granted, &[leaf()]), None, "a read-only home");
        assert_eq!(
            words(&project(Some(true)), &granted, &[person(), leaf()])
                .map(|text| text.starts_with("delegate: task 2 would be work")),
            Some(true),
            "a writable home"
        );
    }
}
