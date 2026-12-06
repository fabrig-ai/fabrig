//! Preserve the timeline facts the map proves (jig/docs/design/domain/tasks/history.md, 3).
use super::{JobAnswer, JobPage, JobRefusal, JobRow, JobWrite};
use crate::{Store, codec, keys, logs};
use alloc::boxed::Box;
use jig_domain_core_vocabulary::{
    Key, Record, people,
    tasks::{
        self,
        timeline::{self, TimelineFact},
    },
};
use jig_protocol_store_tasks::tasks_v13 as wire;
use skein_lib::{List, Reader, Wall};
use wire::Record as _;

pub(super) fn page(page: &JobPage, store: &mut Store) -> Result<JobAnswer, JobRefusal> {
    let mut writes = List::with_capacity(page.room.writes);
    let mut remaining = page.room;
    let mut through = None;
    for row in &page.rows {
        if let Some(fact) = proved(store, row)? {
            let mut indices = List::uncapped();
            // Commit routing constructs these writes; charge the same fixed-width
            // locators here so the whole fact fits the job's commit room.
            logs::timeline::indexed(store, 0, &fact, true, &mut indices)
                .or(Err(refusal(&row.key, "cannot index earlier timeline")))?;
            let mut cost = super::JobRoom { writes: 0, bytes: 0 };
            for index in indices.into_boxed() {
                charge(&mut cost, &write(index, &row.key)?, &row.key)?;
            }
            let payload = logs::timeline::put(store, tasks::Stored::Timeline(Box::new(fact)))
                .or(Err(refusal(&row.key, "cannot encode earlier timeline")))?;
            let payload = write(payload, &row.key)?;
            charge(&mut cost, &payload, &row.key)?;
            if remaining.bytes < cost.bytes || remaining.writes < cost.writes {
                let Some(through) = through else {
                    return Err(refusal(&row.key, "row exceeds timeline job room"));
                };
                return Ok(JobAnswer { writes: writes.into_boxed(), through: Some(through), counts: Box::new([]) });
            }
            remaining.bytes = remaining.bytes.checked_sub(cost.bytes).expect("checked job bytes");
            remaining.writes = remaining.writes.checked_sub(cost.writes).expect("checked job writes");
            writes.push(payload).expect("checked room including indices");
        }
        through = Some(row.key.clone());
    }
    Ok(JobAnswer { writes: writes.into_boxed(), through: None, counts: Box::new([]) })
}

fn proved(store: &mut Store, row: &JobRow) -> Result<Option<TimelineFact>, JobRefusal> {
    if let Some(keys::Own::History { task }) = keys::decode_own(&row.key) {
        let history =
            codec::component::HistoryLog::decode(&row.value).or(Err(refusal(&row.key, "unreadable history place")))?;
        return if history.record.is_some() { made(store, task, &row.key) } else { Ok(None) };
    }
    match keys::decode(&row.key) {
        Some(Key::Tasks(tasks::Key::Live(task))) => live(store, row, task),
        Some(Key::Tasks(tasks::Key::Ended(task))) => made(store, task, &row.key),
        Some(key @ Key::Tasks(tasks::Key::Summary(task))) => {
            let summary = summary(store, task, &key, &row.value, &row.key)?;
            if !retained_end(store, task, &row.key)? || hidden(store, task, summary.project, &row.key)? {
                return Ok(None);
            }
            Ok(Some(timeline::earlier_ended(&summary)))
        }
        Some(Key::Tasks(_) | Key::Core(_) | Key::Notes(_) | Key::People(_) | Key::Accounts(_)) | None => {
            Err(refusal(&row.key, "not a task's map row"))
        }
    }
}

fn made(store: &mut Store, task: u64, origin: &[u8]) -> Result<Option<TimelineFact>, JobRefusal> {
    let summary_key = tasks::Key::Summary(task);
    let address = key(store, summary_key, origin)?;
    let Some(value) = read(store, &address)? else {
        return Ok(None);
    };
    let row = summary(store, task, &Key::Tasks(summary_key), &value, origin)?;
    if hidden(store, task, row.project, origin)? {
        return Ok(None);
    }
    Ok(Some(timeline::earlier_made(
        timeline::TimelineTask { task, title: row.title },
        row.created_at,
        row.requester,
        false,
    )))
}

fn summary(
    store: &Store,
    task: u64,
    key: &Key,
    value: &[u8],
    origin: &[u8],
) -> Result<Box<tasks::TaskSummary>, JobRefusal> {
    let Some(Record::Tasks(tasks::Stored::Summary(summary))) =
        codec::decode(key, value, &store.codec_limits, &store.names)
    else {
        return Err(refusal(origin, "unreadable timeline summary"));
    };
    if summary.number != task {
        return Err(refusal(origin, "timeline summary key differs"));
    }
    Ok(summary)
}

fn live(store: &mut Store, row: &JobRow, task: u64) -> Result<Option<TimelineFact>, JobRefusal> {
    let limits = store.codec_limits.tasks;
    let Ok(wire::Row { value: wire::Value::LiveHot(hot), .. }) =
        wire::Row::decode(&limits, &mut Reader::new(&row.value))
    else {
        return Err(refusal(&row.key, "unreadable timeline live row"));
    };
    if hot.run.number != task {
        return Err(refusal(&row.key, "timeline live key differs"));
    }
    if hot.history.timeline.is_some() || hidden(store, task, hot.run.project, &row.key)? {
        return Ok(None);
    }
    let key = key(store, tasks::Key::LiveCold(task), &row.key)?;
    let Some(cold) = read(store, &key)? else {
        return Ok(None);
    };
    let Ok(wire::Row { value: wire::Value::LiveCold(cold), .. }) = wire::Row::decode(&limits, &mut Reader::new(&cold))
    else {
        return Err(refusal(&key, "unreadable timeline cold row"));
    };
    let requester = match hot.run.requester {
        wire::Party::Person(value) => tasks::Party::Person(value.person),
        wire::Party::Task(value) => tasks::Party::Task(value.value),
        wire::Party::Deployment(value) => tasks::Party::Deployment { project: value.project },
    };
    Ok(Some(timeline::earlier_made(
        timeline::TimelineTask::of_words(task, &cold.spec.words),
        Wall::from_nanos(hot.history.created_at),
        requester,
        hot.history.revision == 0,
    )))
}

fn retained_end(store: &mut Store, task: u64, origin: &[u8]) -> Result<bool, JobRefusal> {
    if read(store, &key(store, tasks::Key::Ended(task), origin)?)?.is_some() {
        return Ok(true);
    }
    let place = keys::encode_own(&keys::Own::History { task }, store.limits.store.key)
        .ok_or(refusal(origin, "timeline history key exceeds the store key bound"))?;
    let Some(bytes) = read(store, &place)? else {
        return Ok(false);
    };
    let place = codec::component::HistoryLog::decode(&bytes).or(Err(refusal(&place, "unreadable history place")))?;
    Ok(place.record.is_some())
}

fn hidden(store: &mut Store, task: u64, project: u32, origin: &[u8]) -> Result<bool, JobRefusal> {
    let deletion = keys::encode(&Key::People(people::Key::Deletion(project)), store.limits.store.key)
        .ok_or(refusal(origin, "timeline deletion key exceeds the store key bound"))?;
    if read(store, &deletion)?.is_some() {
        return Ok(true);
    }
    let seal = key(store, tasks::Key::TimelineSeal(task), origin)?;
    // Any existing seal means this stream predates a retry of the job. Do not
    // recreate entries that retention already fenced off.
    Ok(read(store, &seal)?.is_some())
}

fn charge(cost: &mut super::JobRoom, write: &JobWrite, origin: &[u8]) -> Result<(), JobRefusal> {
    cost.writes = cost.writes.checked_add(1).ok_or(refusal(origin, "timeline job write overflow"))?;
    cost.bytes = cost.bytes.checked_add(write.bytes()).ok_or(refusal(origin, "timeline job byte overflow"))?;
    Ok(())
}

fn write(op: skein_kv::Op, origin: &[u8]) -> Result<JobWrite, JobRefusal> {
    match op {
        skein_kv::Op::Put { key, value } => Ok(JobWrite::Put { key, value }),
        skein_kv::Op::Erase { .. } | skein_kv::Op::Append { .. } | skein_kv::Op::Drop { .. } => {
            Err(refusal(origin, "timeline job only puts facts"))
        }
    }
}

fn key(store: &Store, key: tasks::Key, origin: &[u8]) -> Result<Box<[u8]>, JobRefusal> {
    keys::encode(&Key::Tasks(key), store.limits.store.key)
        .ok_or(refusal(origin, "timeline key exceeds the store bound"))
}

fn read(store: &mut Store, key: &[u8]) -> Result<Option<Box<[u8]>>, JobRefusal> {
    let found = store
        .job_read(skein_kv::Range::prefix(key), None, 1)
        .or(Err(refusal(key, "cannot read earlier timeline context")))?;
    Ok(match found.rows.into_iter().next() {
        Some(row) if row.key.as_ref() == key => Some(row.value),
        Some(_) | None => None,
    })
}

fn refusal(key: &[u8], why: &str) -> JobRefusal {
    JobRefusal { key: Some(Box::from(key)), why: Box::from(why) }
}
