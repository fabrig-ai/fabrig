//! The ended-work job reads ordered ranges in bounded pages (jig/docs/design/protocol/store/jobs.md, 3 and 6).
use super::{page as job_page, *};
use jig_domain_core_vocabulary::{Key, Record, people, tasks};
use skein_lib::Wall;

const NAME: &str = "ended-work-by-project";
const PROJECT: u32 = 3;
const FIRST: u64 = 7;
const SKIPPED: u64 = 8;
const SECOND: u64 = 9;
const ORPHAN: u64 = 10;
const ENDED: Wall = Wall::from_nanos(70);
const FORGOTTEN: Wall = Wall::from_nanos(700);

fn summary(number: u64, work: u64) -> Record {
    let Record::Tasks(tasks::Stored::Ended(mut row)) = fixtures::ended_task(number) else { panic!("ended fixture") };
    row.project = PROJECT;
    row.root = number;
    row.work = work;
    row.ended_at = Some(ENDED);
    row.name = None;
    row.recipe = None;
    row.kept_recipes = None;
    Record::Tasks(tasks::Stored::Summary(Box::new(tasks::TaskSummary::of(&row))))
}

fn retention(stage: tasks::RetentionStage, number: u64) -> Record {
    Record::Tasks(tasks::Stored::Retention(tasks::RetentionRow { stage, since: FORGOTTEN, number }))
}

pub(super) fn commit(disk: &mut Disk, store: &mut Store, number: u64, writes: Box<[Write]>) {
    let events = disk.request(store, fixtures::commit(number, writes));
    let [Event::Committed { number: found, .. }] = events.as_ref() else { panic!("{events:?}") };
    assert_eq!(*found, number);
}

fn begin() -> (Disk, Store, Box<[Event]>) {
    let mut disk = Disk::new(&[]);
    // The decider job is already done; only the ended-work job is pending.
    let jig = OwnerSet { jobs: &crate::JIG_STORE_SET.jobs[..2], ..crate::JIG_STORE_SET };
    let mut source = jig_store(&disk, OwnerSet { jobs: &jig.jobs[..1], ..jig });
    assert_opened(&disk.open(&mut source), 0);
    let policy = Record::People(people::Stored::Policy {
        project: PROJECT,
        name: "open".into(),
        value: jig_protocol_store_kit::people_policy(),
    });
    commit(&mut disk, &mut source, 1, Box::new([fixtures::header(1), Write::Wires]));
    commit(
        &mut disk,
        &mut source,
        2,
        Box::new([
            fixtures::header(2),
            fixtures::save(policy),
            fixtures::save(summary(FIRST, FIRST)),
            fixtures::save(summary(SKIPPED, 0)),
            fixtures::save(summary(SECOND, SECOND)),
        ]),
    );
    commit(
        &mut disk,
        &mut source,
        3,
        Box::new([
            fixtures::header(3),
            fixtures::save(retention(tasks::RetentionStage::Summary, SECOND)),
            fixtures::save(retention(tasks::RetentionStage::Forgotten, FIRST)),
            fixtures::save(retention(tasks::RetentionStage::Forgotten, ORPHAN)),
        ]),
    );
    disk.crash(72);
    let mut target = jig_store(&disk, jig);
    let events = disk.open(&mut target);
    (disk, target, events)
}

fn index_key(task: u64) -> Key {
    Key::Tasks(tasks::Key::EndedWorkByProject { project: PROJECT, ended_at: tasks::Newest::of(ENDED.as_nanos()), task })
}

fn index_put(task: u64) -> JobWrite {
    let key = crate::keys::encode(&index_key(task), fixtures::KEY_LIMIT).unwrap();
    let row = tasks::EndedWorkByProject { project: PROJECT, ended_at: ENDED, task };
    let value =
        crate::codec::encode(&Record::Tasks(tasks::Stored::EndedWorkByProject(row)), &fixtures::codec_limits(), &[])
            .unwrap();
    JobWrite::Put { key, value }
}

fn assert_put(writes: &[JobWrite], task: u64) {
    let [JobWrite::Put { key, value }] = writes else { panic!("one index put: {writes:?}") };
    let JobWrite::Put { key: expected_key, value: expected_value } = index_put(task) else { panic!("fixture put") };
    assert_eq!((key, value), (&expected_key, &expected_value));
}

fn addresses(page: &JobPage) -> Vec<Key> {
    page.rows.iter().map(|row| crate::keys::decode(&row.key).unwrap()).collect()
}

#[test]
fn ended_work_resumes_after_the_consumed_key_at_both_edges() {
    let one_put = index_put(FIRST).bytes();
    for room in [crate::JobRoom { writes: 1, bytes: u64::MAX }, crate::JobRoom { writes: 3, bytes: one_put }] {
        let (mut disk, mut store, events) = begin();
        let (owner, of, job, mut page) = job_page(events);
        assert_eq!((of, job.as_ref()), (Owner::Jig, NAME));
        // Fit exactly one put, then consume the intervening summary that needs no write.
        page.room = room;
        let answer = crate::jobs::page(NAME, &page, &mut store).unwrap();
        assert_put(&answer.writes, FIRST);
        assert!(answer.counts.is_empty());
        let through = answer.through.as_deref().and_then(crate::keys::decode);
        assert_eq!(through, Some(Key::Tasks(tasks::Key::Summary(SKIPPED))));
        let events = disk.request(&mut store, Request::Job { owner, answer: Ok(answer) });
        let (_, _, _, page) = job_page(events);
        assert_eq!(
            addresses(&page),
            [
                Key::Tasks(tasks::Key::Summary(SECOND)),
                retention(tasks::RetentionStage::Forgotten, FIRST).key(),
                retention(tasks::RetentionStage::Forgotten, ORPHAN).key(),
            ]
        );
    }
}

#[test]
fn ended_work_erases_by_summary_time_after_indexing_summaries() {
    let (mut disk, mut store, events) = begin();
    let (owner, of, job, page) = job_page(events);
    assert_eq!((of, job.as_ref()), (Owner::Jig, NAME));
    assert_eq!(
        addresses(&page),
        [
            Key::Tasks(tasks::Key::Summary(FIRST)),
            Key::Tasks(tasks::Key::Summary(SKIPPED)),
            Key::Tasks(tasks::Key::Summary(SECOND)),
            retention(tasks::RetentionStage::Forgotten, FIRST).key(),
            retention(tasks::RetentionStage::Forgotten, ORPHAN).key(),
        ]
    );
    let answer = crate::jobs::page(NAME, &page, &mut store).unwrap();
    let [first, second, JobWrite::Erase { key }] = answer.writes.as_ref() else { panic!("{answer:?}") };
    assert_put(core::slice::from_ref(first), FIRST);
    assert_put(core::slice::from_ref(second), SECOND);
    assert_eq!(crate::keys::decode(key), Some(index_key(FIRST)));
    assert!(answer.through.is_none());
    let events = disk.request(&mut store, Request::Job { owner, answer: Ok(answer) });
    let (_, _, _, page) = job_page(events);
    assert!(page.end);
    assert!(page.rows.is_empty());
}
