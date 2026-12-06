//! Upgrade a store from before the tracked index (jig/docs/design/protocol/store/jobs.md, 3 and 6).
use super::ended_work::{ended, ending, policy};
use jig_domain_core::{Key, Record};
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use jig_protocol_store::{Event, Get, Owner, OwnerSet, OwnerSets, Request, Row, Write};
use jig_store_world::{World, root};
use skein_lib::{Token, Wall};

const JOB: &str = "ended-tracked-by-project";
const CURRENT: OwnerSets =
    OwnerSets { sets: &[jig_protocol_store::SKEIN_SET, jig_protocol_store::SMITH_SET, jig_protocol_accounts::JIG_SET] };
const LIVE: u32 = 1;
const ABSENT: u32 = 2;
const CLOSING: u32 = 3;
const FIRST_TRACKED: u64 = 7;
const UNTRACKED: u64 = 8;
const SECOND_TRACKED: u64 = 9;
const FORGOTTEN: u64 = 10;
const WITHOUT_POLICY: u64 = 11;
const WITH_DELETION: u64 = 12;
const CASES: [(u32, u64, Option<u32>, bool); 6] = [
    (LIVE, FIRST_TRACKED, Some(1), true),
    (LIVE, UNTRACKED, None, false),
    (LIVE, SECOND_TRACKED, Some(3), true),
    (LIVE, FORGOTTEN, Some(4), false),
    (ABSENT, WITHOUT_POLICY, Some(5), false),
    (CLOSING, WITH_DELETION, Some(6), false),
];

fn previous() -> OwnerSets {
    let jig = jig_protocol_accounts::JIG_SET;
    let families = jig
        .families
        .iter()
        .map(|family| {
            if family.name != "jig-store-tasks" {
                return *family;
            }
            let types = family.types.iter().copied().filter(|ty| ty.variant != Some("ended_tracked_by_project"));
            let text = family
                .current
                .replace(", ended_tracked_by_project: EndedTrackedByProject", "")
                .replace("record EndedTrackedByProject { project: u32 ended_at: u64 task: u64 }\n", "");
            let keys = family.keys.iter().map(|range| {
                if range.from == [1, 1, 11] { jig_protocol_store::Keys { to: &[1, 1, 34], ..*range } } else { *range }
            });
            jig_protocol_store::KeptFamily {
                current: Box::leak(text.into_boxed_str()),
                types: Box::leak(types.collect()),
                keys: Box::leak(keys.collect()),
                ..*family
            }
        })
        .collect();
    OwnerSets {
        sets: Box::leak(Box::new([
            jig_protocol_store::SKEIN_SET,
            jig_protocol_store::SMITH_SET,
            OwnerSet { families: Box::leak(families), jobs: &jig.jobs[..2], ..jig },
        ])),
    }
}

fn check_index(world: &mut World) {
    for (project, task, _, present) in CASES {
        let row = tasks::EndedTrackedByProject { project, ended_at: ending(task), task };
        let events = world.request(Request::Get { owner: Token::new(1), key: Get::Jig(Key::Tasks(row.key())) });
        let [Event::Got { row: found, .. }] = events.as_slice() else { panic!("tracked index get: {events:?}") };
        let found = match found {
            Some(Row::Jig(row)) => Some(row),
            None => None,
            Some(Row::Application { .. }) => panic!("Jig row for task {task}: {found:?}"),
        };
        let expected = present.then_some(Record::Tasks(tasks::Stored::EndedTrackedByProject(row)));
        assert_eq!(found, expected.as_ref(), "tracked index row for task {task}");
    }
}

#[test]
fn a_pre_index_store_backfills_only_retained_tracked_tasks_in_open_projects_once() {
    let mut world = World::unopened(915);
    world.owner_sets(previous());
    assert_eq!(world.open(), Some(0), "pre-index store opens: {:?}", world.refusal());
    let mut writes = vec![
        Write::Save(root::header(1)),
        Write::Wires,
        policy(LIVE, "open"),
        policy(CLOSING, "closing"),
        Write::Save(Record::People(people::Stored::Deletion {
            project: CLOSING,
            step: people::DeletionStep::Tasks,
            grace: None,
        })),
        Write::Save(Record::Tasks(tasks::Stored::Retention(tasks::RetentionRow {
            stage: tasks::RetentionStage::Forgotten,
            since: Wall::from_nanos(1_000),
            number: FORGOTTEN,
        }))),
    ];
    for (project, task, tracked, _) in CASES {
        // Tracked tasks don't have to be work roots.
        let mut row = ended(task, project, 0, false);
        row.tracked = tracked;
        writes.push(Write::Save(Record::Tasks(tasks::Stored::Summary(Box::new(tasks::TaskSummary::of(&row))))));
    }
    assert_eq!(world.commit(writes.into_boxed_slice()), Some(1));

    world.crash(916);
    world.owner_sets(CURRENT);
    let last = world.open().unwrap_or_else(|| panic!("backfill opens a copy: {:?}", world.refusal()));
    assert!(world.pending);
    assert_eq!(world.ran(), [(Owner::Jig, JOB.into(), 7, 2)]); // Six summaries, one Forgotten row.
    world.switch().expect("activate backfilled store");
    check_index(&mut world);

    world.crash(917);
    assert_eq!(world.open(), Some(last));
    assert!(!world.pending);
    assert_eq!(world.ran(), []);
    check_index(&mut world);
}
