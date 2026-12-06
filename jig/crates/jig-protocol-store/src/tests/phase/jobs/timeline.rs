use super::*;
use jig_domain_core_vocabulary::{
    Record,
    engine::store::{Answer, Rows},
    reads, tasks,
};
use skein_lib::Wall;
use tasks::timeline::{TimelineEnding, TimelineKind};

#[test]
fn an_earlier_task_pages_only_the_making_and_settlement_proved_by_its_map() {
    const TASK: u64 = 7;
    const READER: u64 = 11;
    let mut disk = Disk::new(&[]);
    let jig = crate::JIG_STORE_SET;
    let mut source = jig_store(&disk, OwnerSet { jobs: &jig.jobs[..2], ..jig });
    assert_opened(&disk.open(&mut source), 0);
    let Record::Tasks(tasks::Stored::Ended(mut ended)) = fixtures::ended_task(TASK) else { panic!("ended fixture") };
    let by = tasks::Party::Person(13);
    ended.phase = tasks::Phase::Ended(tasks::Ending::Cancelled {
        by,
        at: Wall::from_nanos(42),
        reason: Box::from(&b"set aside"[..]),
        result: None,
    });
    ended.created_at = Wall::from_nanos(20);
    ended.ended_at = Some(Wall::from_nanos(50));
    ended.attempt = 2;
    ended.requester = tasks::Party::Person(READER);
    let summary = tasks::TaskSummary::of(&ended);
    let first = disk.request(&mut source, fixtures::commit(1, Box::new([fixtures::header(1), Write::Wires])));
    let [Event::Committed { number: 1, .. }] = first.as_ref() else { panic!("{first:?}") };
    let committed = disk.request(
        &mut source,
        fixtures::commit(
            2,
            Box::new([
                fixtures::header(2),
                fixtures::save(Record::Tasks(tasks::Stored::Ended(ended))),
                fixtures::save(Record::Tasks(tasks::Stored::Summary(Box::new(summary)))),
            ]),
        ),
    );
    let [Event::Committed { number: 2, .. }] = committed.as_ref() else { panic!("{committed:?}") };
    disk.crash(72);
    let mut target = jig_store(&disk, jig);
    let mut events = disk.open(&mut target);
    for end in [false, true] {
        let (owner, of, job, page) = page(events);
        assert_eq!((of, job.as_ref()), (Owner::Jig, crate::jobs::TIMELINE));
        assert_eq!(page.end, end);
        let answer = crate::jobs::page(&job, &page, &mut target).unwrap();
        assert_eq!(answer.writes.len(), if end { 0 } else { 2 });
        events = disk.request(&mut target, Request::Job { owner, answer: Ok(answer) });
    }
    assert_opened(events.get(1..).expect("job ran before open"), target.stores.store.last());
    let events = disk.request(
        &mut target,
        Request::Read {
            owner: Token::new(9),
            range: reads::Range {
                party: READER,
                scope: reads::Scope::Timeline { task: TASK },
                after: None,
                backwards: false,
                rows: 32,
                bytes: 32_768,
            },
        },
    );
    let [Event::Read { result: Answer::Rows(Rows::Timeline(rows)), .. }] = events.as_ref() else {
        panic!("{events:?}")
    };
    let page = rows.page.as_ref().unwrap();
    let [end, made] = page.events.as_slice() else { panic!("{:?}", page.events) };
    assert_eq!(end.at, Wall::from_nanos(50));
    assert_eq!(end.kind, TimelineKind::Ended { ending: TimelineEnding::Cancelled { by } });
    assert_eq!(made.at, Wall::from_nanos(20));
    assert_eq!(made.kind, TimelineKind::Made { actor: None, requester: None, source: None });
    assert!(page.next.is_none());
}
