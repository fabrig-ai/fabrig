//! Backfill the project index from summaries and Forgotten rows (jig/docs/design/protocol/store/jobs.md, 3).
use super::{JobAnswer, JobPage, JobRefusal, JobRow, JobWrite};
use crate::{Store, codec, keys};
use alloc::boxed::Box;
use jig_domain_core_vocabulary::{Key, Record, people, tasks};
use skein_lib::List;

pub(super) fn page(page: &JobPage, store: &mut Store) -> Result<JobAnswer, JobRefusal> {
    let mut writes = List::with_capacity(page.room.writes);
    let mut bytes = page.room.bytes;
    let mut through: Option<&[u8]> = None;
    for row in &page.rows {
        if let Some(write) = write(store, row)? {
            let cost = write.bytes();
            if writes.len() == page.room.writes || bytes < cost {
                let Some(through) = through else {
                    return Err(refusal(&row.key, "row exceeds the ended-work job edge"));
                };
                return Ok(JobAnswer {
                    writes: writes.into_boxed(),
                    through: Some(Box::from(through)),
                    counts: Box::new([]),
                });
            }
            bytes = bytes.checked_sub(cost).expect("checked job write cost");
            writes.push(write).expect("checked job write count");
        }
        through = Some(&row.key);
    }
    Ok(JobAnswer { writes: writes.into_boxed(), through: None, counts: Box::new([]) })
}

fn write(store: &mut Store, row: &JobRow) -> Result<Option<JobWrite>, JobRefusal> {
    match decode(store, &row.key, &row.value)? {
        Record::Tasks(tasks::Stored::Summary(summary)) => {
            if summary.work == 0 || summary.work != summary.number || !open_project(store, summary.project, &row.key)? {
                return Ok(None);
            }
            let index = index(&summary);
            let key = encoded_key(store, &Key::Tasks(index.key()), &row.key)?;
            let record = Record::Tasks(tasks::Stored::EndedWorkByProject(index));
            let Some(value) = codec::encode(&record, &store.codec_limits, &store.names) else {
                return Err(refusal(&row.key, "cannot encode ended-work index row"));
            };
            Ok(Some(JobWrite::Put { key, value }))
        }
        Record::Tasks(tasks::Stored::Retention(kept)) if kept.stage == tasks::RetentionStage::Forgotten => {
            let key = encoded_key(store, &Key::Tasks(tasks::Key::Summary(kept.number)), &row.key)?;
            let Some(summary) = read(store, &key)? else { return Ok(None) };
            let Record::Tasks(tasks::Stored::Summary(summary)) = decode(store, &summary.key, &summary.value)? else {
                return Err(refusal(&key, "not an ended task summary"));
            };
            let key = encoded_key(store, &Key::Tasks(index(&summary).key()), &row.key)?;
            Ok(Some(JobWrite::Erase { key }))
        }
        Record::Core(_) | Record::Tasks(_) | Record::People(_) | Record::Notes(_) | Record::Accounts(_) => {
            Err(refusal(&row.key, "not a summary or Forgotten row"))
        }
    }
}

fn index(summary: &tasks::TaskSummary) -> tasks::EndedWorkByProject {
    tasks::EndedWorkByProject { project: summary.project, ended_at: summary.ended_at, task: summary.number }
}

fn open_project(store: &mut Store, project: u32, at: &[u8]) -> Result<bool, JobRefusal> {
    let policy = encoded_key(store, &Key::People(people::Key::Policy(project)), at)?;
    if read(store, &policy)?.is_none() {
        return Ok(false);
    }
    let deletion = encoded_key(store, &Key::People(people::Key::Deletion(project)), at)?;
    Ok(read(store, &deletion)?.is_none())
}

fn encoded_key(store: &Store, key: &Key, at: &[u8]) -> Result<Box<[u8]>, JobRefusal> {
    match keys::encode(key, store.limits.store.key) {
        Some(key) => Ok(key),
        None => Err(refusal(at, "ended-work job key exceeds the store key bound")),
    }
}

fn read(store: &mut Store, key: &[u8]) -> Result<Option<skein_kv::Row>, JobRefusal> {
    let Ok(found) = store.job_read(skein_kv::Range::prefix(key), None, 1) else {
        return Err(refusal(key, "cannot read ended-work context row"));
    };
    match found.rows.into_iter().next() {
        Some(row) if row.key.as_ref() == key => Ok(Some(row)),
        Some(_) | None => Ok(None),
    }
}

fn decode(store: &Store, key: &[u8], value: &[u8]) -> Result<Record, JobRefusal> {
    let Some(address) = keys::decode(key) else { return Err(refusal(key, "unreadable ended-work job key")) };
    match codec::decode(&address, value, &store.codec_limits, &store.names) {
        Some(record) if record.key() == address => Ok(record),
        Some(_) | None => Err(refusal(key, "unreadable or misaddressed ended-work job row")),
    }
}

fn refusal(key: &[u8], why: &str) -> JobRefusal {
    JobRefusal { key: Some(Box::from(key)), why: Box::from(why) }
}
