//! Backfill from a fixture with no index type or job (jig/docs/design/protocol/store/jobs.md, 3 and 6).
use jig_domain_core::{Key, Record};
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use jig_protocol_store::{Event, Get, Owner, OwnerSet, OwnerSets, Request, Row, Write, codec::component::Manifest};
use jig_store_world::{World, root};
use skein_lib::{Token, Wall};

const JOB: &str = "ended-work-by-project";
const CURRENT: OwnerSets =
    OwnerSets { sets: &[jig_protocol_store::SKEIN_SET, jig_protocol_store::SMITH_SET, jig_protocol_accounts::JIG_SET] };
const OPEN: u32 = 1;
const ABSENT: u32 = 2;
const CLOSING: u32 = 3;
const LOGGED: u64 = 7;
const SUMMARY_ONLY: u64 = 8;
const UNNAMED: u64 = 9;
const FORGOTTEN: u64 = 10;
const NO_WORK: u64 = 11;
const DELEGATE: u64 = 12;
const ABSENT_ROOT: u64 = 13;
const CLOSING_ROOT: u64 = 14;

fn previous() -> OwnerSets {
    let families = jig_protocol_accounts::JIG_SET
        .families
        .iter()
        .map(|family| {
            if family.name != "jig-store-tasks" {
                return *family;
            }
            // In the pre-index fixture, Work covers the index's range but not the timeline range.
            let types = family
                .types
                .iter()
                .copied()
                .filter(|ty| !ty.keys.iter().any(|range| matches!(range.from, [1, 1, 33])))
                .map(|ty| {
                    if ty.variant == Some("work") {
                        jig_protocol_store::ValueType {
                            keys: &[jig_protocol_store::KeyRange { from: &[1, 1, 32], to: &[1, 1, 34] }],
                            ..ty
                        }
                    } else {
                        ty
                    }
                })
                .collect();
            jig_protocol_store::KeptFamily { types: Box::leak(types), ..*family }
        })
        .collect();
    let jig = OwnerSet { families: Box::leak(families), ..jig_protocol_accounts::JIG_SET };
    OwnerSets {
        sets: Box::leak(Box::new([
            jig_protocol_store::SKEIN_SET,
            jig_protocol_store::SMITH_SET,
            OwnerSet { jobs: &jig.jobs[..1], ..jig }, // Only escalation-deciders was declared.
        ])),
    }
}

pub(super) fn ending(task: u64) -> Wall {
    Wall::from_nanos(task * 10)
}

pub(super) fn ended(task: u64, project: u32, work: u64, named: bool) -> Box<tasks::TaskRecord> {
    let Record::Tasks(tasks::Stored::Live(mut row)) = root::live_task(task) else { panic!("task fixture") };
    row.project = project;
    row.work = work;
    row.ended_at = Some(ending(task));
    row.phase = tasks::Phase::Ended(tasks::Ending::Done(tasks::TaskResult::Report {
        raised: Box::new([]),
        words: Box::from(b"done".as_slice()),
    }));
    if work != 0 && work != task {
        row.requester = tasks::Party::Task(work);
        row.root = work;
        row.depth = 1;
    }
    if named {
        row.recipe = Some(Box::from(b"start".as_slice()));
        row.kept_recipes = Some(Box::new(tasks::WorkRecipes {
            name: Box::from(b"way".as_slice()),
            source: Box::from(b"way-file".as_slice()),
            revision: 1,
            shown: Box::from(b"A way".as_slice()),
        }));
    }
    row
}

pub(super) fn policy(project: u32, name: &str) -> Write {
    Write::Save(Record::People(people::Stored::Policy {
        project,
        name: name.into(),
        value: jig_protocol_store_kit::people_policy(),
    }))
}

fn committed_before_index() -> World {
    let mut world = World::unopened(910);
    world.owner_sets(previous());
    assert_eq!(world.open(), Some(0));
    let mut writes = vec![
        Write::Save(root::header(1)),
        Write::Wires,
        policy(OPEN, "open"),
        policy(CLOSING, "closing"),
        Write::Save(Record::People(people::Stored::Deletion {
            project: CLOSING,
            step: people::DeletionStep::Tasks,
            grace: None,
        })),
    ];
    for (task, project, work, named, stage) in [
        (LOGGED, OPEN, LOGGED, true, tasks::RetentionStage::Record),
        (SUMMARY_ONLY, OPEN, SUMMARY_ONLY, true, tasks::RetentionStage::Summary),
        (UNNAMED, OPEN, UNNAMED, false, tasks::RetentionStage::Summary),
        (FORGOTTEN, OPEN, FORGOTTEN, true, tasks::RetentionStage::Forgotten),
        (NO_WORK, OPEN, 0, false, tasks::RetentionStage::Summary),
        (DELEGATE, OPEN, LOGGED, false, tasks::RetentionStage::Summary),
        (ABSENT_ROOT, ABSENT, ABSENT_ROOT, true, tasks::RetentionStage::Summary),
        (CLOSING_ROOT, CLOSING, CLOSING_ROOT, true, tasks::RetentionStage::Summary),
    ] {
        let row = ended(task, project, work, named);
        writes.push(Write::Save(Record::Tasks(tasks::Stored::Summary(Box::new(tasks::TaskSummary::of(&row))))));
        let since = if stage == tasks::RetentionStage::Forgotten { Wall::from_nanos(1_000) } else { ending(task) };
        writes.push(Write::Save(Record::Tasks(tasks::Stored::Retention(tasks::RetentionRow {
            stage,
            since,
            number: task,
        }))));
        if stage == tasks::RetentionStage::Record {
            writes.push(Write::Save(Record::Tasks(tasks::Stored::Ended(row))));
        }
    }
    assert_eq!(world.commit(writes.into_boxed_slice()), Some(1));
    world.crash(911);
    world.owner_sets(CURRENT);
    world
}

fn check_index(world: &mut World) {
    for (project, task, present) in [
        (OPEN, LOGGED, true),
        (OPEN, SUMMARY_ONLY, true),
        (OPEN, UNNAMED, true),
        (OPEN, FORGOTTEN, false),
        (OPEN, NO_WORK, false),
        (OPEN, DELEGATE, false),
        (ABSENT, ABSENT_ROOT, false),
        (CLOSING, CLOSING_ROOT, false),
    ] {
        let value = tasks::EndedWorkByProject { project, ended_at: ending(task), task };
        let key = Key::Tasks(tasks::Key::EndedWorkByProject {
            project,
            ended_at: tasks::Newest::of(ending(task).as_nanos()),
            task,
        });
        let events = world.request(Request::Get { owner: Token::new(1), key: Get::Jig(key) });
        let [Event::Got { row, .. }] = events.as_slice() else { panic!("ended-work get: {events:?}") };
        let found = match row {
            Some(Row::Jig(row)) => Some(row),
            None => None,
            Some(Row::Application { .. }) => panic!("Jig row for task {task}: {row:?}"),
        };
        let expected = present.then_some(Record::Tasks(tasks::Stored::EndedWorkByProject(value)));
        assert_eq!(found, expected.as_ref(), "ended-work row for task {task}");
    }
}

#[test]
fn a_pre_index_store_backfills_only_open_project_roots_once() {
    let mut world = committed_before_index();
    let last = world.open().unwrap_or_else(|| panic!("backfill opens a copy: {:?}", world.refusal()));
    assert!(world.pending);
    // Both jobs walk the eight summaries and one Forgotten row, in declaration order.
    let [work, tracked] = world.ran() else { panic!("jobs ran: {:?}", world.ran()) };
    assert_eq!((work.0, work.1.as_ref(), work.2), (Owner::Jig, JOB, 9));
    assert_eq!((tracked.0, tracked.1.as_ref(), tracked.2), (Owner::Jig, "ended-tracked-by-project", 9));
    world.switch().expect("activate backfilled store");
    let contents = world.contents();
    let manifest = contents.get(b"generations/2/manifest".as_slice()).and_then(Option::as_deref).expect("manifest");
    let manifest = Manifest::decode(manifest).expect("manifest codec");
    assert_eq!(manifest.before, manifest.after, "backfill moves no owner level");
    check_index(&mut world);

    world.crash(912);
    assert_eq!(world.open(), Some(last));
    assert!(!world.pending);
    assert_eq!(world.ran(), []);
    check_index(&mut world);
}

#[test]
fn a_fresh_store_never_runs_the_ended_work_backfill() {
    let mut world = World::unopened(913);
    world.owner_sets(CURRENT);
    assert_eq!(world.open(), Some(0));
    assert!(!world.pending);
    assert_eq!(world.ran(), []);
    assert_eq!(world.commit(Box::new([Write::Save(root::header(1)), Write::Wires])), Some(1));
    world.crash(914);
    assert_eq!(world.open(), Some(1));
    assert!(!world.pending);
    assert_eq!(world.ran(), []);
}
