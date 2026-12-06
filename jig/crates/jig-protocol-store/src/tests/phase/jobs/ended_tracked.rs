//! A tracked-index backfill indexes summaries, then removes forgotten tasks (jig/docs/design/protocol/store/jobs.md, 3).
use super::{ended_work::commit, page as job_page, *};
use jig_domain_core_vocabulary::{Record, people, tasks};
use skein_lib::Wall;

const NAME: &str = "ended-tracked-by-project";
const OPEN: u32 = 1;
const NO_POLICY: u32 = 2;
const CLOSING: u32 = 3;
const FIRST_TRACKED: u64 = 1;
const UNTRACKED: u64 = 2;
const SECOND_TRACKED: u64 = 3;
const WITHOUT_POLICY: u64 = 4;
const WITH_DELETION: u64 = 5;
const FORGOTTEN: u64 = 6;
const ENDED_AT: Wall = Wall::from_nanos(70);
const CASES: [(u32, u64, Option<u32>, bool); 6] = [
    (OPEN, FIRST_TRACKED, Some(2), true),
    (OPEN, UNTRACKED, None, false),
    (OPEN, SECOND_TRACKED, Some(5), true),
    (NO_POLICY, WITHOUT_POLICY, Some(5), false),
    (CLOSING, WITH_DELETION, Some(5), false),
    (OPEN, FORGOTTEN, Some(5), false),
];

fn policy(project: u32, name: &str) -> Write {
    fixtures::save(Record::People(people::Stored::Policy {
        project,
        name: name.into(),
        value: jig_protocol_store_kit::people_policy(),
    }))
}

fn summary(project: u32, task: u64, tracked: Option<u32>) -> Write {
    let Record::Tasks(tasks::Stored::Ended(mut row)) = fixtures::ended_task(task) else { panic!("ended fixture") };
    row.project = project;
    row.ended_at = Some(ENDED_AT);
    row.tracked = tracked;
    row.name = None;
    row.recipe = None;
    row.kept_recipes = None;
    fixtures::save(Record::Tasks(tasks::Stored::Summary(Box::new(tasks::TaskSummary::of(&row)))))
}

fn index(project: u32, task: u64) -> Record {
    Record::Tasks(tasks::Stored::EndedTrackedByProject(tasks::EndedTrackedByProject {
        project,
        ended_at: ENDED_AT,
        task,
    }))
}

fn check_index(disk: &mut Disk, store: &mut Store) {
    for (project, task, _, present) in CASES {
        let expected = index(project, task);
        let events = disk.request(store, Request::Get { owner: Token::new(9), key: Get::Jig(expected.key()) });
        let [Event::Got { row, .. }] = events.as_ref() else { panic!("{events:?}") };
        let found = match row {
            Some(Row::Jig(row)) => Some(row),
            None => None,
            Some(Row::Application { .. }) => panic!("Jig row for task {task}: {row:?}"),
        };
        assert_eq!(found, present.then_some(&expected), "tracked index row for task {task}");
    }
}

#[test]
fn ended_tracked_backfills_only_open_projects_and_does_not_run_again() {
    let jig = crate::JIG_STORE_SET;
    let mut disk = Disk::new(&[]);
    let mut source = jig_store(&disk, OwnerSet { jobs: &jig.jobs[..2], ..jig });
    assert_opened(&disk.open(&mut source), 0);
    commit(&mut disk, &mut source, 1, Box::new([fixtures::header(1), Write::Wires]));
    commit(
        &mut disk,
        &mut source,
        2,
        Box::new([
            fixtures::header(2),
            policy(OPEN, "open"),
            policy(CLOSING, "closing"),
            fixtures::save(Record::People(people::Stored::Deletion {
                project: CLOSING,
                step: people::DeletionStep::Tasks,
                grace: None,
            })),
            fixtures::save(Record::Tasks(tasks::Stored::Retention(tasks::RetentionRow {
                stage: tasks::RetentionStage::Forgotten,
                since: Wall::from_nanos(700),
                number: FORGOTTEN,
            }))),
        ]),
    );
    let mut writes = vec![fixtures::header(3)];
    writes.extend(CASES.map(|(project, task, tracked, _)| summary(project, task, tracked)));
    commit(&mut disk, &mut source, 3, writes.into_boxed_slice());

    disk.crash(73);
    let mut store = jig_store(&disk, jig);
    let (owner, of, job, page) = job_page(disk.open(&mut store));
    assert_eq!((of, job.as_ref()), (Owner::Jig, NAME));
    let answer = crate::jobs::page(&job, &page, &mut store).unwrap();
    let [JobWrite::Put { .. }, JobWrite::Put { .. }, JobWrite::Put { .. }, JobWrite::Erase { key }] =
        answer.writes.as_ref()
    else {
        panic!("three tracked puts followed by the forgotten erase: {answer:?}")
    };
    assert_eq!(crate::keys::decode(key), Some(index(OPEN, FORGOTTEN).key()));
    let (owner, of, job, page) = job_page(disk.request(&mut store, Request::Job { owner, answer: Ok(answer) }));
    assert_eq!((of, job.as_ref()), (Owner::Jig, NAME));
    assert!(page.end && page.rows.is_empty());
    let answer = crate::jobs::page(&job, &page, &mut store);
    let events = disk.request(&mut store, Request::Job { owner, answer });
    // One page with the six summaries and Forgotten row, then the empty end page.
    let [
        Event::Ran { of: Owner::Jig, job, rows: 7, commits: 2, counts, .. },
        Event::Opened { pending: true, last, .. },
        Event::Census { .. },
    ] = events.as_ref()
    else {
        panic!("tracked job completed: {events:?}")
    };
    assert_eq!(job.as_ref(), NAME);
    assert!(counts.is_empty());
    let switched = disk.request(&mut store, Request::Switch { owner });
    let [Event::Switched { .. }] = switched.as_ref() else { panic!("{switched:?}") };
    check_index(&mut disk, &mut store);
    let ended = done(&mut store, Owner::Jig, NAME).expect("done row");

    disk.crash(74);
    let mut reopened = jig_store(&disk, jig);
    let events = disk.open(&mut reopened);
    let [Event::Opened { pending: false, .. }, Event::Census { .. }] = events.as_ref() else { panic!("{events:?}") };
    assert_opened(&events, *last);
    assert_eq!(done(&mut reopened, Owner::Jig, NAME), Some(ended));
    check_index(&mut disk, &mut reopened);
}
