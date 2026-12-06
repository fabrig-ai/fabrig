//! Root commits, numbered with skein-kv's (protocol/store/commits.md, 1, and protocol/store/growth.md, 1.2).
use crate::transcripts::frame;
use crate::{CommitCheck, CommitFailure, Event, Store, Write, codec, format, keys};
use alloc::boxed::Box;
use jig_domain_core_vocabulary::{CoreRecord, Record};
use skein_lib::{List, Map, Queue, Token};

pub(crate) fn submit(
    store: &mut Store,
    env: &skein_lib::Env<crate::Limits>,
    number: u64,
    ops: Box<[skein_kv::Op]>,
    above: &mut Queue<Event>,
    below: &mut crate::Below,
) {
    let ops = match prepare(store, number, ops) {
        Ok(ops) => ops,
        Err(check) => {
            store.phase = crate::Phase::Stopped;
            crate::transcripts::failed(store, Some(number), CommitFailure::Check(check), above);
            return;
        }
    };
    let kv_env = crate::directory::env(store, env, false);
    let mut events = Queue::uncapped();
    skein_kv::down(
        &mut store.stores.store,
        &kv_env,
        skein_kv::Request::Commit { owner: Token::new(number), ops },
        &mut events,
        &mut below.store,
    );
    crate::directory::events_up(store, false, &mut events, above, below);
}
fn prepare(store: &mut Store, number: u64, ops: Box<[skein_kv::Op]>) -> Result<Box<[skein_kv::Op]>, CommitCheck> {
    let ops = unique(ops, store.limits.store.ops).ok_or(CommitCheck::Capacity)?;
    let mut ops = crate::logs::timeline::route(store, number, ops)?;
    for op in &mut ops {
        if let skein_kv::Op::Put { key, value } = op {
            store.registry.write(key, value).or(Err(CommitCheck::Encoding))?;
        }
    }
    let ops = crate::logs::write::route(store, ops)?;
    let (count, bytes) = crate::logs::write::bounds(store, &ops)?;
    Ok(crate::registry::settling::ride(store, number, ops, count, bytes))
}

#[derive(Debug)]
pub(crate) enum Refusal {
    Check(CommitCheck),
    FrameTooLarge { task: u64, bytes: u32, limit: u32 },
}

#[expect(clippy::too_many_lines, reason = "one ordered translation of root writes, including atomic opening erases")]
pub(crate) fn operations(
    store: &mut Store,
    number: u64,
    writes: Box<[Write]>,
    format_due: bool,
) -> Result<crate::transcripts::Pending, Refusal> {
    if writes.len() > usize::try_from(store.limits.commits.writes).ok().ok_or(Refusal::Check(CommitCheck::Writes))? {
        return Err(Refusal::Check(CommitCheck::Writes));
    }
    // Wires can erase every opening as well as the root's writes.
    let base = most_ops(store.limits.commits.writes, store.limits.orphan_erases)
        .ok_or(Refusal::Check(CommitCheck::Capacity))?;
    let capacity = base.checked_add(store.limits.store.ops).ok_or(Refusal::Check(CommitCheck::Capacity))?;
    let mut ops = List::with_capacity(capacity);
    let mut frames = Queue::uncapped();
    let mut drops = Queue::uncapped();
    let mut history_drops = Queue::uncapped();
    let mut output = crate::output::write::Batch::new(store.limits.commits.writes);
    let mut bytes = u64::from(skein_kv::FRAME_BYTES);
    let mut deployment = None;
    let mut wires = false;
    for write in writes {
        match write {
            Write::Wires => {
                if crate::upgrade::switch::pending(store) {
                    return Err(Refusal::Check(CommitCheck::Switching));
                }
                if let Err(check) = crate::openings::clear(store, &mut ops) {
                    return Err(Refusal::Check(check));
                }
                wires = true;
                let op = match operation(store, Write::Wires) {
                    Ok(op) => op,
                    Err(check) => return Err(Refusal::Check(check)),
                };
                ops.push(op).ok().ok_or(Refusal::Check(CommitCheck::Capacity))?;
            }
            Write::DropHistory { task } => {
                let log = crate::logs::history(task).ok_or(Refusal::Check(CommitCheck::Capacity))?;
                history_drops.push(task);
                ops.push(
                    crate::logs::timeline::erase(
                        store,
                        &jig_domain_core_vocabulary::Key::Tasks(jig_domain_core_vocabulary::tasks::Key::TimelineSeal(
                            task,
                        )),
                    )
                    .or(Err(Refusal::Check(CommitCheck::Encoding)))?,
                )
                .or(Err(Refusal::Check(CommitCheck::Capacity)))?;
                ops.push(skein_kv::Op::Drop { log }).ok().ok_or(Refusal::Check(CommitCheck::Capacity))?;
                let op = match operation(store, Write::DropHistory { task }) {
                    Ok(op) => op,
                    Err(check) => return Err(Refusal::Check(check)),
                };
                ops.push(op).ok().ok_or(Refusal::Check(CommitCheck::Capacity))?;
            }
            Write::DropTranscript { task } => {
                if store.rehearsal.is_some() || crate::upgrade::switch::pending(store) {
                    return Err(Refusal::Check(CommitCheck::Switching));
                }
                if let Err(check) = output.drop_log(task) {
                    return Err(Refusal::Check(check));
                }
                if let Err(check) = crate::transcripts::drop::queue_transcript(store, task, number) {
                    return Err(Refusal::Check(check));
                }
                let op = match operation(store, Write::DropTranscript { task }) {
                    Ok(op) => op,
                    Err(check) => return Err(Refusal::Check(check)),
                };
                ops.push(op).ok().ok_or(Refusal::Check(CommitCheck::Capacity))?;
                for log in [crate::logs::turns(task), crate::logs::output(task)].into_iter().flatten() {
                    ops.push(skein_kv::Op::Drop { log }).or(Err(Refusal::Check(CommitCheck::Capacity)))?;
                }
                drops.push(task);
            }
            Write::Output { task, record } => {
                let op = match output.append(store, task, record) {
                    Ok(op) => op,
                    Err(check) => return Err(Refusal::Check(check)),
                };
                ops.push(op).or(Err(Refusal::Check(CommitCheck::Capacity)))?;
            }
            Write::Save(Record::Core(CoreRecord::Turn(turn))) => {
                if store.rehearsal.is_some() || crate::upgrade::switch::pending(store) {
                    return Err(Refusal::Check(CommitCheck::Switching));
                }
                let file = match crate::transcripts::log::file(store, turn.task) {
                    Ok(file) => file,
                    Err(check) => return Err(Refusal::Check(check)),
                };
                let body = frame::stored_body(store, &turn).ok_or(Refusal::Check(CommitCheck::Encoding))?;
                // The serving charge is on the uncompressed body and its
                // framing, even when the log's disk record is compressed.
                if frame::charged(store) {
                    let bytes = frame::wrapped_size(body.len()).ok_or(Refusal::Check(CommitCheck::Encoding))?;
                    frame_size(store, turn.task, bytes)?;
                }
                if file {
                    let encoded = frame::pack(&body).ok_or(Refusal::Check(CommitCheck::Encoding))?;
                    let bytes = u32::try_from(encoded.len()).ok().ok_or(Refusal::Check(CommitCheck::Encoding))?;
                    frame_size(store, turn.task, bytes)?;
                    let offset = match crate::transcripts::place(store, number, &turn, u64::from(bytes), &mut ops) {
                        Ok(offset) => offset,
                        Err(check) => return Err(Refusal::Check(check)),
                    };
                    frames.push(crate::transcripts::Frame { task: turn.task, offset, bytes: encoded });
                } else {
                    let frame = store.stores.store.frame(&body).or(Err(Refusal::Check(CommitCheck::Encoding)))?;
                    let bytes = u32::try_from(frame.len()).ok().ok_or(Refusal::Check(CommitCheck::Encoding))?;
                    frame_size(store, turn.task, bytes)?;
                    if let Err(check) = crate::transcripts::log::place(store, number, &turn, frame.len(), &mut ops) {
                        return Err(Refusal::Check(check));
                    }
                    let log = crate::logs::turns(turn.task).ok_or(Refusal::Check(CommitCheck::Capacity))?;
                    ops.push(skein_kv::Op::Append { log, frame }).or(Err(Refusal::Check(CommitCheck::Capacity)))?;
                }
            }
            write @ (Write::Save(
                Record::Core(
                    CoreRecord::Deployment(_)
                    | CoreRecord::Settings(_)
                    | CoreRecord::Projection(_)
                    | CoreRecord::Part(_)
                    | CoreRecord::Call(_)
                    | CoreRecord::RunProof(_)
                    | CoreRecord::Terminal(_)
                    | CoreRecord::ProposalDecision(_)
                    | CoreRecord::EscalationDecision(_),
                )
                | Record::Tasks(_)
                | Record::People(_)
                | Record::Notes(_)
                | Record::Accounts(_),
            )
            | Write::Opening(_)
            | Write::Copy { .. }
            | Write::Erase(_)
            | Write::Put { .. }
            | Write::Remove { .. }) => {
                if let Some(id) = header_id(&write) {
                    deployment = Some(id);
                }
                let op = match operation(store, write) {
                    Ok(op) => op,
                    Err(check) => return Err(Refusal::Check(check)),
                };
                ops.push(op).ok().ok_or(Refusal::Check(CommitCheck::Capacity))?;
            }
        }
    }
    if let Err(check) = output.puts(store, &mut ops) {
        return Err(Refusal::Check(check));
    }
    if format_due {
        ops.push(skein_kv::Op::Put {
            key: keys::encode_own(&keys::Own::Floor, store.limits.store.key)
                .ok_or(Refusal::Check(CommitCheck::Encoding))?,
            value: crate::rows::floor(store.build_name),
        })
        .ok()
        .ok_or(Refusal::Check(CommitCheck::Capacity))?;
        store.registry.first(&mut ops).ok_or(Refusal::Check(CommitCheck::Capacity))?;
        crate::jobs::kept::first(store, &mut ops, number).ok_or(Refusal::Check(CommitCheck::Encoding))?;
        let id = deployment.expect("the first root commit saves its deployment header");
        let mut row = format::current(store.application.version, id);
        row.levels = crate::upgrade::admission::binary(&store.owner_sets);
        ops.push(skein_kv::Op::Put {
            key: keys::encode_own(&keys::Own::Format, store.limits.store.key)
                .ok_or(Refusal::Check(CommitCheck::Encoding))?,
            value: row.encode().ok().ok_or(Refusal::Check(CommitCheck::Encoding))?,
        })
        .ok()
        .ok_or(Refusal::Check(CommitCheck::Capacity))?;
        ops.push(skein_kv::Op::Put {
            key: keys::installation(store.limits.store.key).ok_or(Refusal::Check(CommitCheck::Encoding))?,
            value: codec::accounts::Installation { id: store.installation }.encode(),
        })
        .ok()
        .ok_or(Refusal::Check(CommitCheck::Capacity))?;
    }
    if let Err(check) = crate::transcripts::drop::erases(store, &mut ops) {
        return Err(Refusal::Check(check));
    }
    let mut bounded = List::with_capacity(capacity);
    for op in unique(ops.into_boxed(), capacity).ok_or(Refusal::Check(CommitCheck::Capacity))? {
        if let Err(check) = append(&mut bounded, op, &mut bytes, store.limits.store.commit) {
            return Err(Refusal::Check(check));
        }
    }
    if let Err(check) = output.reserve(&mut store.transcripts.output, number) {
        return Err(Refusal::Check(check));
    }
    for task in &history_drops {
        if let Err(check) = crate::transcripts::drop::queue_output(store, *task, number) {
            return Err(Refusal::Check(check));
        }
    }
    store.mark.accept(wires, number);
    Ok(crate::transcripts::Pending { number, frames, ops: bounded.into_boxed(), drops })
}
fn frame_size(store: &Store, task: u64, bytes: u32) -> Result<(), Refusal> {
    let limit = store.limits.store.page.bytes;
    if bytes > limit {
        return Err(Refusal::FrameTooLarge { task, bytes, limit });
    }
    Ok(())
}

fn operation(store: &mut Store, write: Write) -> Result<skein_kv::Op, CommitCheck> {
    let limit = store.limits.store.key;
    match write {
        Write::Wires => Ok(skein_kv::Op::Put {
            key: keys::encode_own(&keys::Own::Wires, limit).ok_or(CommitCheck::Encoding)?,
            value: crate::rows::wires(store.wires),
        }),
        Write::Opening(opening) => {
            let key =
                keys::encode_own(&keys::Own::Opening(opening.worker.clone()), limit).ok_or(CommitCheck::Encoding)?;
            let value = crate::rows::openings::encode(opening).ok_or(CommitCheck::Encoding)?;
            store.opening_keys.insert(key.clone(), ()).or(Err(CommitCheck::Capacity))?;
            Ok(skein_kv::Op::Put { key, value })
        }
        Write::Copy { from, to } => copy(store, from, to),
        Write::Save(record) => Ok(skein_kv::Op::Put {
            key: keys::encode(&record.key(), limit).ok_or(CommitCheck::Encoding)?,
            value: codec::encode_with_specs(&record, &store.codec_limits, &store.names, store.registry.writing_specs())
                .ok_or(CommitCheck::Encoding)?,
        }),
        Write::Erase(key) => Ok(skein_kv::Op::Erase { key: keys::encode(&key, limit).ok_or(CommitCheck::Encoding)? }),
        Write::Put { key, value } => {
            Ok(skein_kv::Op::Put { key: keys::application(&key, limit).ok_or(CommitCheck::Encoding)?, value })
        }
        Write::Remove { key } => {
            Ok(skein_kv::Op::Erase { key: keys::application(&key, limit).ok_or(CommitCheck::Encoding)? })
        }
        Write::Output { .. } => unreachable!("output records are appended with their places"),
        Write::DropHistory { task } => Ok(skein_kv::Op::Erase {
            key: keys::encode_own(&keys::Own::History { task }, limit).ok_or(CommitCheck::Encoding)?,
        }),
        Write::DropTranscript { task } => {
            // A task keeps turns in its old transcript file or its turns log, never both (logs.md, 5).
            let place = if crate::transcripts::log::file(store, task)? {
                keys::Own::Transcript { task }
            } else {
                keys::Own::TurnLog { task }
            };
            Ok(skein_kv::Op::Erase { key: keys::encode_own(&place, limit).ok_or(CommitCheck::Encoding)? })
        }
    }
}

fn header_id(write: &Write) -> Option<[u8; 16]> {
    match write {
        Write::Save(Record::Core(CoreRecord::Deployment(header))) => Some(header.id),
        Write::Save(
            Record::Core(
                CoreRecord::Settings(_)
                | CoreRecord::Projection(_)
                | CoreRecord::Part(_)
                | CoreRecord::Call(_)
                | CoreRecord::RunProof(_)
                | CoreRecord::Turn(_)
                | CoreRecord::Terminal(_)
                | CoreRecord::ProposalDecision(_)
                | CoreRecord::EscalationDecision(_),
            )
            | Record::Tasks(_)
            | Record::People(_)
            | Record::Notes(_)
            | Record::Accounts(_),
        )
        | Write::Copy { .. }
        | Write::Wires
        | Write::Opening(_)
        | Write::Erase(_)
        | Write::Put { .. }
        | Write::Remove { .. }
        | Write::DropHistory { .. }
        | Write::DropTranscript { .. }
        | Write::Output { .. } => None,
    }
}

fn append(ops: &mut List<skein_kv::Op>, op: skein_kv::Op, bytes: &mut u64, limit: u32) -> Result<(), CommitCheck> {
    let size = match &op {
        skein_kv::Op::Append { .. } => skein_kv::put_bytes(10, 8).ok_or(CommitCheck::Bytes)?,
        skein_kv::Op::Drop { .. } => skein_kv::erase_bytes(10).ok_or(CommitCheck::Bytes)?,
        skein_kv::Op::Put { key, value } => skein_kv::put_bytes(
            u32::try_from(key.len()).or(Err(CommitCheck::Bytes))?,
            u32::try_from(value.len()).ok().ok_or(CommitCheck::Bytes)?,
        )
        .ok_or(CommitCheck::Bytes)?,
        skein_kv::Op::Erase { key } => {
            skein_kv::erase_bytes(u32::try_from(key.len()).or(Err(CommitCheck::Bytes))?).ok_or(CommitCheck::Bytes)?
        }
    };
    let total = bytes.checked_add(u64::from(size)).ok_or(CommitCheck::Bytes)?;
    if total > u64::from(limit) {
        return Err(CommitCheck::Bytes);
    }
    ops.push(op).or(Err(CommitCheck::Capacity))?;
    *bytes = total;
    Ok(())
}

/// Last writes replace their first slot; encoded keys are the map's identity.
fn unique(ops: Box<[skein_kv::Op]>, capacity: u32) -> Option<Box<[skein_kv::Op]>> {
    let mut positions = Map::with_capacity(capacity);
    let mut kept = List::with_capacity(capacity);
    for op in ops {
        if let skein_kv::Op::Append { .. } = &op {
            kept.push(op).ok()?;
            continue;
        }
        let key = operation_key(&op);
        if let Some(position) = positions.get(&key).copied() {
            *kept.get_mut(position).expect("each indexed operation has its first slot") = op;
        } else {
            positions.insert(key, kept.len()).ok()?;
            kept.push(op).ok()?;
        }
    }
    Some(kept.into_boxed())
}

fn operation_key(op: &skein_kv::Op) -> Box<[u8]> {
    match op {
        skein_kv::Op::Drop { log } => crate::logs::extent_key(*log),
        skein_kv::Op::Put { key, .. } | skein_kv::Op::Erase { key } => skein_lib::bytes::copy_of(key),
        skein_kv::Op::Append { .. } => unreachable!("appends retain every frame without a map key"),
    }
}

/// A commit's most operations: an append and two places per turn, an
/// append and one place per output record, or a place erase and two log
/// drops per transcript drop; the first commit's
/// own rows (Format, Floor and the installation's identifier); and the
/// orphans' erases it carries.
pub(crate) fn most_ops(writes: u32, orphan_erases: u32) -> Option<u32> {
    writes.checked_mul(3)?.checked_add(3)?.checked_add(orphan_erases)
}

fn copy(
    store: &mut Store,
    from: jig_domain_core_vocabulary::Key,
    to: jig_domain_core_vocabulary::Key,
) -> Result<skein_kv::Op, CommitCheck> {
    let from = keys::encode(&from, store.limits.store.key).ok_or(CommitCheck::Encoding)?;
    let value = crate::open::get(store, Token::new(0), from).or(Err(CommitCheck::Copy))?.ok_or(CommitCheck::Copy)?;
    Ok(skein_kv::Op::Put { key: keys::encode(&to, store.limits.store.key).ok_or(CommitCheck::Encoding)?, value })
}
