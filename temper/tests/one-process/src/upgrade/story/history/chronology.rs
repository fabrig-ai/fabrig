//! Check the chronological jobs against the saved generation
//! (jig/docs/design/domain/tasks/history.md, 3; temper/docs/design/domain/landing-history.md, 5.4).
use super::{Key, MapReader, Maps, Reader, keys, serving_task, tasks, wire};
use jig_domain_people::Key as PeopleKey;
use jig_protocol_store::registry_v1 as registry;
use std::collections::BTreeSet;
use wire::Record as _;

const MAKING: u64 = 1 << 63;
const SETTLEMENT: u64 = MAKING + 1;

fn key(key: &Key) -> Box<[u8]> {
    keys::encode(key, 64).expect("fixed job key")
}
fn row(reader: &mut MapReader<'_>, limits: &wire::Limits, key: &[u8]) -> wire::Value {
    wire::Row::decode(limits, &mut Reader::new(&serving_task(reader, key))).expect("converted task row").value
}

pub(super) fn timeline(
    before: &Maps,
    after: &Maps,
    source: &mut MapReader<'_>,
    target: &mut MapReader<'_>,
    limits: &wire::Limits,
) -> BTreeSet<Vec<u8>> {
    let first = Maps::read_deployment(source).expect("source header").commits;
    let job = keys::encode_own(&keys::Own::Job { owner: jig_protocol_store::Owner::Jig, name: "timeline".into() }, 64)
        .expect("Timeline job key");
    let job = registry::Job::decode(&registry::CEILINGS, &mut Reader::new(&after.store[job.as_ref()]))
        .expect("finished Timeline job");
    let mut checked = BTreeSet::new();
    for payload in after.store.keys().filter(|key| !before.store.contains_key(*key)) {
        let Some(Key::Tasks(tasks::Key::Timeline { task, number })) = keys::decode(payload) else { continue };
        let wire::Value::Timeline(fact) = row(target, limits, payload) else { panic!("Timeline payload") };
        assert_eq!((fact.event.task.task, fact.event.number), (task, number));
        let (project, also) = earlier_fact(before, source, limits, task, &fact);
        assert!(!before.store.contains_key(key(&Key::People(PeopleKey::Deletion(project))).as_ref()));
        assert!(!before.store.contains_key(key(&Key::Tasks(tasks::Key::TimelineSeal(task))).as_ref()));
        assert_eq!(fact.also.iter().map(|number| number.value).collect::<Vec<_>>(), also.as_slice());
        checked.insert(payload.clone());
        for address in std::iter::once(task).chain(also) {
            let index = key(&Key::Tasks(tasks::Key::TimelineIndex {
                address,
                at: tasks::Newest::of(fact.event.at),
                source: task,
                number,
            }));
            let wire::Value::TimelineIndex(found) = row(target, limits, &index) else { panic!("Timeline locator") };
            assert_eq!((found.address, found.at, found.source, found.number), (address, fact.event.at, task, number));
            assert!(found.commit > first && found.commit <= job.ended, "locator belongs to the job's commit prefix");
            checked.insert(index.into_vec());
        }
    }
    checked
}

fn earlier_fact(
    before: &Maps,
    source: &mut MapReader<'_>,
    limits: &wire::Limits,
    task: u64,
    fact: &wire::TimelineFact,
) -> (u32, Option<u64>) {
    let live = key(&Key::Tasks(tasks::Key::Live(task)));
    if before.store.contains_key(live.as_ref()) {
        let wire::Value::LiveHot(hot) = row(source, limits, &live) else { panic!("source live hot") };
        let wire::Value::LiveCold(cold) = row(source, limits, &key(&Key::Tasks(tasks::Key::LiveCold(task)))) else {
            panic!("source live cold")
        };
        assert!(hot.history.timeline.is_none(), "live row without published Timeline history");
        let title = cold.spec.words.split(|&byte| byte == b'\n').next().expect("title line");
        assert_eq!(fact.event.task.title.as_ref(), skein_lib::bytes::utf8_prefix(title, tasks::timeline::TITLE_BYTES));
        assert_eq!(fact.event.at, hot.history.created_at);
        making(fact, hot.run.requester, hot.history.revision == 0);
        return (hot.run.project, None);
    }
    let ended = key(&Key::Tasks(tasks::Key::Ended(task)));
    let history = keys::encode_own(&keys::Own::History { task }, 64).expect("history place key");
    assert!(
        before.store.contains_key(ended.as_ref())
            || before.store.get(history.as_ref()).is_some_and(|bytes| {
                jig_protocol_store::codec::component::HistoryLog::decode(bytes)
                    .expect("source history place")
                    .record
                    .is_some()
            }),
        "settled Timeline fact needs retained record detail"
    );
    let wire::Value::Summary(summary) = row(source, limits, &key(&Key::Tasks(tasks::Key::Summary(task)))) else {
        panic!("source summary")
    };
    assert_eq!(fact.event.task.title, summary.title);
    match (fact.event.number, &fact.event.kind) {
        (MAKING, _) => {
            assert_eq!(fact.event.at, summary.created_at);
            making(fact, summary.requester, false);
            (summary.project, None)
        }
        (SETTLEMENT, wire::TimelineKind::Ended(ended)) => {
            assert_eq!(fact.event.at, summary.ended_at);
            let expected = match summary.ending {
                wire::SummaryEnding::Done => wire::TimelineEnding::Done,
                wire::SummaryEnding::Failed => wire::TimelineEnding::Failed,
                wire::SummaryEnding::Cancelled(row) => {
                    wire::TimelineEnding::Cancelled(wire::TimelineCancelled { by: row.by })
                }
            };
            assert_eq!(ended.ending, expected);
            let parent = match (summary.requester, summary.executor) {
                (
                    wire::Party::Task(parent),
                    wire::Executor::Agent(_) | wire::Executor::Person(_) | wire::Executor::Job(_),
                ) => Some(parent.value),
                _ => None,
            };
            (summary.project, parent)
        }
        _ => panic!("unproved Timeline fact: {fact:?}"),
    }
}

fn making(fact: &wire::TimelineFact, requester: wire::Party, unchanged: bool) {
    assert_eq!(fact.event.number, MAKING);
    let wire::TimelineKind::Made(made) = &fact.event.kind else { panic!("making fact") };
    assert_eq!(
        made.requester,
        if matches!(requester, wire::Party::Person(_)) && !unchanged { None } else { Some(requester) }
    );
    assert!(made.actor.is_none() && made.source.is_none(), "earlier records cannot prove who initiated the task");
}

pub(super) fn wall(
    before: &Maps,
    after: &Maps,
    source: &mut MapReader<'_>,
    target: &mut MapReader<'_>,
) -> BTreeSet<Vec<u8>> {
    use forge::Record as _;
    use temper_engine_domain_forge::Key as ForgeKey;
    use temper_protocol_store::{keys as forge_keys, v25 as forge};
    let read = |reader: &mut MapReader<'_>, key: &[u8]| {
        let bytes = reader.serving(key).expect("converted forge history row");
        forge::Row::decode(&forge::CEILINGS, &mut Reader::new(&bytes)).expect("forge history row").value
    };
    let key = |key| {
        let relative = forge_keys::encode(&key, 64).expect("fixed history index key");
        keys::application(&relative, 65).expect("application prefix")
    };
    let mut checked = BTreeSet::new();
    for source_key in before.store.keys().filter(|key| key.starts_with(&[keys::APPLICATION, forge_keys::HISTORY_EVENT]))
    {
        let forge::Value::HistoryEvent(event) = read(source, source_key) else { panic!("source history event") };
        let forge::HistoryEvent { project, change, number, at, .. } = event;
        let event_key = key(ForgeKey::HistoryEvent { project, number });
        assert_eq!(source_key.as_slice(), event_key.as_ref());
        assert_eq!(before.store.get(event_key.as_ref()), after.store.get(event_key.as_ref()), "events stay unchanged");
        let change_key = key(ForgeKey::HistoryChange { project, change, number });
        let forge::Value::HistoryChange(mut old) = read(source, &change_key) else { panic!("source change index") };
        let forge::Value::HistoryChange(found) = read(target, &change_key) else { panic!("indexed change") };
        assert_eq!((old.project, old.change, old.number), (project, change, number));
        assert!(old.at.is_none_or(|wall| wall == at));
        old.at = Some(at);
        assert_eq!(found, old);
        if before.store.get(change_key.as_ref()) != after.store.get(change_key.as_ref()) {
            checked.insert(change_key.into_vec());
        }
        let wall_key = key(ForgeKey::HistoryWall { project, change, wall_order: !at, number });
        let forge::Value::HistoryWall(wall) = read(target, &wall_key) else { panic!("wall index") };
        assert_eq!((wall.project, wall.change, wall.number, wall.at), (project, change, number, at));
        if before.store.get(wall_key.as_ref()) != after.store.get(wall_key.as_ref()) {
            assert!(!before.store.contains_key(wall_key.as_ref()), "a kept wall index stays unchanged");
            checked.insert(wall_key.into_vec());
        }
    }
    checked
}
