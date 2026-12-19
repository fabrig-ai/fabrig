//! What the root refuses a task's forge subscription for: a repository the project cannot read, a topic the root
//! alone subscribes to, a task whose watch room is full; and how a named repository is picked.

use super::{adopted, restore_forge, two_forges};
use temper_engine_domain_forge as forge;

const PROJECT: u32 = 5;
const TASK: u64 = 7;

fn subscriber(topic: forge::Topic) -> forge::Subscriber {
    forge::Subscriber {
        task: TASK,
        number: 1,
        topic,
        own_change: None,
        goal_tasks: None,
        paths: Box::new([]),
        named: false,
    }
}

fn landings(forge: u16, branch: &[u8]) -> forge::Topic {
    forge::Topic::Landings { repository: skein_forge::api::Repository { forge, repository: 1 }, branch: branch.into() }
}

type Row = (&'static str, u32, &'static [u16], u32, forge::Topic, Option<(&'static [u8], Option<u32>)>);

#[test]
fn a_subscription_is_refused_by_its_projects_reach_and_its_tasks_watch_room() {
    const NOT_READABLE: &[u8] = b"repository is not readable in this project; select an adopted owner/name";
    const ROOM: &[u8] = b"resource room exhausted: resources_per_task";
    const ROOT: &[u8] = b"findings subscriptions are made by the root";
    // (case, project asking, forges whose branch the task already watches, the room it has, topic, refusal)
    let rows: [Row; 7] = [
        ("an adopted repository with room", PROJECT, &[], 4, landings(3, b"main"), None),
        ("a repository of another project", 6, &[], 4, landings(3, b"main"), Some((NOT_READABLE, None))),
        ("no room left for another name", PROJECT, &[1], 1, landings(3, b"main"), Some((ROOM, Some(1)))),
        ("the name the task already watches", PROJECT, &[3], 1, landings(3, b"temper/1"), None),
        (
            "a topic only the root subscribes to",
            PROJECT,
            &[],
            4,
            forge::Topic::Findings { project: PROJECT },
            Some((ROOT, None)),
        ),
        ("a copy's topic", PROJECT, &[], 4, forge::Topic::Copy { holder: 3 }, Some((ROOT, None))),
        ("a goal's documents", PROJECT, &[], 4, forge::Topic::Documents { goal: 3 }, Some((ROOT, None))),
    ];
    for (case, project, watched, room, topic, expected) in rows {
        let (mut domain, mut env) = two_forges();
        env.limits.forge.resources_per_task = room;
        if !watched.is_empty() {
            let mut resources = skein_lib::List::with_capacity(2);
            for forge in watched {
                let what = forge::What::Branch(Box::new([Box::from(b"temper".as_slice()), Box::from(b"1".as_slice())]));
                resources.push(forge::Name { forge: *forge, repository: 1, what }).expect("two names");
            }
            restore_forge(&mut domain, &env, forge::Stored::Names { task: TASK, resources: resources.into_boxed() });
        }
        let refusal = super::super::subscription_problem(&domain, &env.limits, project, &subscriber(topic));
        assert_eq!(refusal, expected, "{case}");
    }
}

#[test]
fn a_subscription_picks_its_repository_by_name_or_the_only_one_its_project_reads() {
    let provider = |forge: u16| skein_forge::api::Repository { forge, repository: 1 };
    // (the project asking, the second repository's project, the name given, the repository picked)
    let rows = [
        (5, 6, Some(&b"org/repo"[..]), Some(1)),
        (5, 6, Some(b"org/extra".as_slice()), None),
        (5, 6, None, Some(1)),
        (6, 6, Some(b"org/extra".as_slice()), Some(3)),
        (6, 6, None, Some(3)),
        (7, 6, None, None),
        (5, 5, Some(b"org/extra".as_slice()), Some(3)),
        (5, 5, Some(b"org/repo".as_slice()), Some(1)),
        (5, 5, Some(b"org/missing".as_slice()), None),
        (5, 5, None, None),
    ];
    for (project, second, named, picked) in rows {
        let (mut domain, env) = two_forges();
        let mut extra = adopted(3);
        extra.project = second;
        extra.name = b"extra".as_slice().into();
        restore_forge(&mut domain, &env, forge::Stored::Repository(extra));
        let found = match temper_engine_domain_procedures::change::named_repository(&domain.forge, project, named) {
            Ok(repository) => Some(repository.provider),
            Err(_) => None,
        };
        let expected = match picked {
            Some(forge) => Some(provider(forge)),
            None => None,
        };
        assert_eq!(found, expected, "project {project}, second in {second}, named {named:?}");
    }
}
