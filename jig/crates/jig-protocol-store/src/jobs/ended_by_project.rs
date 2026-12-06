//! Backfill ended project indexes from summaries and Forgotten rows (jig/docs/design/protocol/store/jobs.md, 3).
use super::{JobAnswer, JobPage, JobRefusal, JobRow, JobWrite, KeyRange};
use crate::{Store, codec, keys};
use alloc::boxed::Box;
use jig_domain_core_vocabulary::{Key, Record, people, tasks};
use skein_lib::List;

// Summaries supply the index rows; visit Forgotten last to erase any that still have a summary.
pub(crate) const RANGES: &[KeyRange] =
    &[KeyRange { from: &[1, 1, 30], to: &[1, 1, 31] }, KeyRange { from: &[1, 1, 31, 3], to: &[1, 1, 31, 4] }];

#[derive(Clone, Copy)]
pub(super) enum Index {
    Work,
    Tracked,
}
impl Index {
    fn includes(self, summary: &tasks::TaskSummary) -> bool {
        match self {
            Self::Work => summary.work != 0 && summary.work == summary.number,
            Self::Tracked => summary.tracked.is_some(),
        }
    }

    fn record(self, summary: &tasks::TaskSummary) -> Record {
        let (project, ended_at, task) = (summary.project, summary.ended_at, summary.number);
        Record::Tasks(match self {
            Self::Work => tasks::Stored::EndedWorkByProject(tasks::EndedWorkByProject { project, ended_at, task }),
            Self::Tracked => {
                tasks::Stored::EndedTrackedByProject(tasks::EndedTrackedByProject { project, ended_at, task })
            }
        })
    }
}

pub(super) fn page(index: Index, page: &JobPage, store: &mut Store) -> Result<JobAnswer, JobRefusal> {
    let mut writes = List::with_capacity(page.room.writes);
    let mut bytes = page.room.bytes;
    let mut through: Option<&[u8]> = None;
    for row in &page.rows {
        if let Some(write) = write(index, store, row)? {
            let cost = write.bytes();
            if writes.len() == page.room.writes || bytes < cost {
                let Some(through) = through else {
                    return Err(refusal(&row.key, "row exceeds the ended project index job edge"));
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

fn write(index: Index, store: &mut Store, row: &JobRow) -> Result<Option<JobWrite>, JobRefusal> {
    match decode(store, &row.key, &row.value)? {
        Record::Tasks(tasks::Stored::Summary(summary)) => {
            if !index.includes(&summary) || !open_project(store, summary.project, &row.key)? {
                return Ok(None);
            }
            let record = index.record(&summary);
            let key = encoded_key(store, &record.key(), &row.key)?;
            let Some(value) = codec::encode(&record, &store.codec_limits, &store.names) else {
                return Err(refusal(&row.key, "cannot encode ended project index row"));
            };
            Ok(Some(JobWrite::Put { key, value }))
        }
        Record::Tasks(tasks::Stored::Retention(kept)) if kept.stage == tasks::RetentionStage::Forgotten => {
            let key = encoded_key(store, &Key::Tasks(tasks::Key::Summary(kept.number)), &row.key)?;
            let Some(summary) = read(store, &key)? else { return Ok(None) };
            let Record::Tasks(tasks::Stored::Summary(summary)) = decode(store, &summary.key, &summary.value)? else {
                return Err(refusal(&key, "not an ended task summary"));
            };
            let key = encoded_key(store, &index.record(&summary).key(), &row.key)?;
            Ok(Some(JobWrite::Erase { key }))
        }
        Record::Core(_) | Record::Tasks(_) | Record::People(_) | Record::Notes(_) | Record::Accounts(_) => {
            Err(refusal(&row.key, "not a summary or Forgotten row"))
        }
    }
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
        None => Err(refusal(at, "ended project index job key exceeds the store key bound")),
    }
}

fn read(store: &mut Store, key: &[u8]) -> Result<Option<skein_kv::Row>, JobRefusal> {
    let Ok(found) = store.job_read(skein_kv::Range::prefix(key), None, 1) else {
        return Err(refusal(key, "cannot read ended project index context row"));
    };
    match found.rows.into_iter().next() {
        Some(row) if row.key.as_ref() == key => Ok(Some(row)),
        Some(_) | None => Ok(None),
    }
}

fn decode(store: &Store, key: &[u8], value: &[u8]) -> Result<Record, JobRefusal> {
    let Some(address) = keys::decode(key) else { return Err(refusal(key, "unreadable ended project index job key")) };
    match codec::decode(&address, value, &store.codec_limits, &store.names) {
        Some(record) if record.key() == address => Ok(record),
        Some(_) | None => Err(refusal(key, "unreadable or misaddressed ended project index job row")),
    }
}

fn refusal(key: &[u8], why: &str) -> JobRefusal {
    JobRefusal { key: Some(Box::from(key)), why: Box::from(why) }
}
