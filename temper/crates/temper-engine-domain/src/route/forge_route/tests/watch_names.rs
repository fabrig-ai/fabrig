//! What a change watches and the words a refused watch holds it with.

use super::{adopted, change_row, change_start_fixture, restore_forge, task_change_row, two_forges};
use crate::Work;
use jig_domain_contract::ops::DueReason;
use skein_lib::bytes;
use temper_engine_domain_forge as forge;

fn branch(forge: u16, segments: Box<[Box<[u8]>]>) -> forge::Name {
    forge::Name { forge, repository: 1, what: forge::What::Branch(segments) }
}

fn change_branch(forge: u16) -> forge::Name {
    branch(forge, Box::new([Box::from(b"temper".as_slice()), Box::from(b"7".as_slice())]))
}

fn base(forge: u16) -> forge::Name {
    branch(forge, Box::new([Box::from(b"main".as_slice())]))
}

fn pull(number: u64) -> forge::Name {
    forge::Name { forge: 3, repository: 1, what: forge::What::Pull(number) }
}

#[test]
fn a_change_watches_its_branch_only_from_its_first_known_head_and_its_pull_in_place_of_its_base() {
    let (domain, env) = two_forges();
    let by_head: [(bool, Option<u64>, bool, &[forge::Name]); 5] = [
        (false, None, false, &[base(3)]),
        (true, None, false, &[change_branch(3), base(3)]),
        (false, Some(23), false, &[pull(23)]),
        (true, Some(23), false, &[change_branch(3), pull(23)]),
        (true, Some(23), true, &[change_branch(3), base(3)]),
    ];
    for (head, opened, direct, expected) in by_head {
        let mut row = change_row(opened);
        row.direct = direct;
        row.change.last_head = if head { Some([1; 32]) } else { None };
        let named = super::super::change_names(&domain, &env.limits, &row);
        assert_eq!(named.as_deref(), Some(expected), "head {head}, pull {opened:?}, direct {direct}");
    }
}

#[test]
fn a_released_change_is_named_again_with_its_branch_only_when_a_head_is_known() {
    for head in [false, true] {
        let (mut domain, env, mut context) = change_start_fixture();
        let task = context.task;
        context.due_reason = DueReason::Released;
        domain.forge.keep_procedure_context(context);
        let mut row = task_change_row(task, None);
        row.repository = adopted(1).provider;
        row.change.last_head = if head { Some([1; 32]) } else { None };
        restore_forge(&mut domain, &env, forge::Stored::Change(Box::new(row)));
        assert!(domain.forge.names(task).is_none(), "the release ended the task's watch");
        super::super::retry_change_names(&mut domain, &env, task);
        let Some(Work::Forge(forge::Event::Names { task: named, resources })) = domain.work.pop() else {
            panic!("the release names the change again")
        };
        assert_eq!(named, task);
        let expected: &[forge::Name] = if head { &[change_branch(1), base(1)] } else { &[base(1)] };
        assert_eq!(resources.as_ref(), expected, "head {head}");
        assert!(domain.work.is_empty());
    }
}

/// The task, operation, resource and cause a refusal names, and the words it holds the task with.
type Refusal = (Option<u64>, &'static [u8], Option<forge::Name>, forge::RefusalCause, Box<[u8]>);

#[test]
fn a_refused_watch_holds_with_the_operation_the_resource_and_the_cause() {
    use skein_forge::api::Error;
    const LIMIT: &[u8] = b": a limit in temper-limits. Ask temper to raise it, or raise it from Needs you. This goes on by itself once room frees or the limit rises.";
    let (mut domain, env) = two_forges();
    restore_forge(&mut domain, &env, forge::Stored::Change(Box::new(task_change_row(7, None))));
    let limit = |member, configured, needed| forge::RefusalCause::Limit { member, configured, needed };
    let rows: [Refusal; 4] = [
        (
            None,
            b"watch resources",
            Some(change_branch(3)),
            limit("forge.resources_per_task", 4, 5),
            bytes::concat(&[
                b"watch resources on branch temper/7 in org/repo: forge.resources_per_task is 4, and this needs 5",
                LIMIT,
            ]),
        ),
        (
            Some(7),
            b"watch resources",
            None,
            limit("forge.tasks", 1, 2),
            bytes::concat(&[
                b"watch resources on branch temper/7 in org/repo: forge.tasks is 1, and this needs 2",
                LIMIT,
            ]),
        ),
        (
            None,
            b"hold resource",
            Some(change_branch(3)),
            limit("forge.holds", 1, 2),
            bytes::concat(&[b"hold resource on branch temper/7 in org/repo: forge.holds is 1, and this needs 2", LIMIT]),
        ),
        (
            None,
            b"read branch",
            Some(change_branch(3)),
            forge::RefusalCause::Backend(Error::Forbidden),
            Box::from(
                b"read branch on branch temper/7 in org/repo: forge refused permission; restore forge access or permission, then release"
                    .as_slice(),
            ),
        ),
    ];
    for (task, operation, resource, cause, expected) in rows {
        let words = temper_engine_domain_translate::resource_hold_words::refused_words(
            &domain.forge,
            task,
            operation,
            resource.as_ref(),
            cause,
        );
        assert_eq!(words, expected, "{operation:?}");
    }
}
