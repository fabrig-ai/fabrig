//! Atomic payload and wall-index updates (jig/docs/design/domain/tasks/history.md, 3).
use crate::{CommitCheck, Store, codec, keys, registry, view};
use alloc::boxed::Box;
use jig_domain_core_vocabulary::{
    Key, Record,
    tasks::{
        self,
        timeline::{TimelineFact, TimelineIndex, TimelineSeal},
    },
};
use skein_kv::Op;
use skein_lib::{List, Map, Set};

pub(crate) fn route(store: &mut Store, number: u64, input: Box<[Op]>) -> Result<Box<[Op]>, CommitCheck> {
    let mut ops = List::uncapped();
    let mut seals = Map::uncapped();
    let mut dropped = Set::with_capacity(store.limits.store.ops);
    for op in input {
        match &op {
            Op::Put { key, value } if key.starts_with(&[1, 1, 34]) => {
                let key = keys::decode(key).ok_or(CommitCheck::Encoding)?;
                let Record::Tasks(tasks::Stored::Timeline(row)) = decode(store, &key, value)? else {
                    return Err(CommitCheck::Encoding);
                };
                if previous(store, &key)?.is_some() {
                    return Err(CommitCheck::Encoding);
                }
                indexed(store, number, &row, true, &mut ops)?;
            }
            Op::Put { key, value } if key.starts_with(&[1, 1, 36]) => {
                let key = keys::decode(key).ok_or(CommitCheck::Encoding)?;
                let Record::Tasks(tasks::Stored::TimelineSeal(seal)) = decode(store, &key, value)? else {
                    return Err(CommitCheck::Encoding);
                };
                mark(&mut seals, seal.task, seal.hidden)?;
                continue;
            }
            Op::Erase { key } if key.starts_with(&[1, 1, 36]) => {
                let Some(Key::Tasks(tasks::Key::TimelineSeal(task))) = keys::decode(key) else {
                    return Err(CommitCheck::Encoding);
                };
                dropped.insert(task).or(Err(CommitCheck::Capacity))?;
            }
            Op::Erase { key } if key.starts_with(&[1, 1, 34]) => {
                let key = keys::decode(key).ok_or(CommitCheck::Encoding)?;
                if let Some(record) = previous(store, &key)? {
                    let Record::Tasks(tasks::Stored::Timeline(row)) = record else {
                        return Err(CommitCheck::Encoding);
                    };
                    indexed(store, number, &row, false, &mut ops)?;
                    for &address in &row.also {
                        mark(&mut seals, address, false)?;
                    }
                    mark(&mut seals, row.event.task.task, false)?;
                }
            }
            Op::Put { .. } | Op::Erase { .. } | Op::Append { .. } | Op::Drop { .. } => {}
        }
        ops.push(op).or(Err(CommitCheck::Capacity))?;
    }
    for (task, hidden) in &seals {
        if dropped.contains(task) {
            continue;
        }
        let key = Key::Tasks(tasks::Key::TimelineSeal(*task));
        let old = match previous(store, &key)? {
            Some(Record::Tasks(tasks::Stored::TimelineSeal(seal))) => seal.hidden,
            Some(_) => return Err(CommitCheck::Encoding),
            None if *hidden || retained(store, *task)? => false,
            None => continue,
        };
        let seal = TimelineSeal { task: *task, epoch: number, hidden: old || *hidden };
        let op = put(store, tasks::Stored::TimelineSeal(seal))?;
        ops.push(op).or(Err(CommitCheck::Capacity))?;
    }
    Ok(ops.into_boxed())
}

fn retained(store: &mut Store, task: u64) -> Result<bool, CommitCheck> {
    for key in [tasks::Key::Live(task), tasks::Key::Ended(task)] {
        let key = encoded(store, &Key::Tasks(key))?;
        if view::raw_get(store, key).or(Err(CommitCheck::Reads))?.is_some() {
            return Ok(true);
        }
    }
    let place = keys::encode_own(&keys::Own::History { task }, store.limits.store.key).ok_or(CommitCheck::Encoding)?;
    let Some(value) = view::raw_get(store, place).or(Err(CommitCheck::Reads))? else {
        return Ok(false);
    };
    let place = codec::component::HistoryLog::decode(&value).or(Err(CommitCheck::Encoding))?;
    Ok(place.record.is_some())
}

fn mark(seals: &mut Map<u64, bool>, task: u64, hidden: bool) -> Result<(), CommitCheck> {
    if let Some(old) = seals.get_mut(&task) {
        *old |= hidden;
    } else {
        seals.insert(task, hidden).or(Err(CommitCheck::Capacity))?;
    }
    Ok(())
}

pub(crate) fn indexed(
    store: &Store,
    commit: u64,
    row: &TimelineFact,
    putting: bool,
    ops: &mut List<Op>,
) -> Result<(), CommitCheck> {
    let event = &row.event;
    let source = event.task.task;
    if event.number == 0 || skein_lib::length::len_u64(row.also.len()) > u64::from(store.limits.core.tasks.depth) {
        return Err(CommitCheck::Encoding);
    }
    for address in core::iter::once(source).chain(row.also.iter().copied()) {
        let index =
            tasks::Stored::TimelineIndex(TimelineIndex { address, at: event.at, source, number: event.number, commit });
        let op = if putting { put(store, index)? } else { erase(store, &Key::Tasks(index.key()))? };
        ops.push(op).or(Err(CommitCheck::Capacity))?;
    }
    Ok(())
}

fn decode(store: &Store, key: &Key, value: &[u8]) -> Result<Record, CommitCheck> {
    let value = codec::decode(key, value, &store.codec_limits, &store.names).ok_or(CommitCheck::Encoding)?;
    if *key != value.key() {
        return Err(CommitCheck::Encoding);
    }
    Ok(value)
}

fn previous(store: &mut Store, key: &Key) -> Result<Option<Record>, CommitCheck> {
    let bytes = encoded(store, key)?;
    let Some(mut value) = view::raw_get(store, bytes.clone()).or(Err(CommitCheck::Reads))? else { return Ok(None) };
    registry::read(store, &bytes, &mut value);
    Ok(Some(decode(store, key, &value)?))
}

pub(crate) fn put(store: &Store, row: tasks::Stored) -> Result<Op, CommitCheck> {
    let record = Record::Tasks(row);
    let key = encoded(store, &record.key())?;
    let value = codec::encode(&record, &store.codec_limits, &store.names).ok_or(CommitCheck::Encoding)?;
    Ok(Op::Put { key, value })
}

pub(crate) fn erase(store: &Store, key: &Key) -> Result<Op, CommitCheck> {
    Ok(Op::Erase { key: encoded(store, key)? })
}

fn encoded(store: &Store, key: &Key) -> Result<Box<[u8]>, CommitCheck> {
    keys::encode(key, store.limits.store.key).ok_or(CommitCheck::Encoding)
}
