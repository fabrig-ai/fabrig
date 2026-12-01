//! Signal and restart boundaries, independently decoded (temper/docs/design/protocol/service-process.md, 1).
use super::{AgentRecord, Store};
use crate::world::{Counts, Proc, Stopped, Story};
use jig_domain_core::{CoreRecord, Record};
use jig_domain_tasks::{self as tasks, TaskRecord};
use temper_engine_domain::Record as Row;

fn task(store: &Store, number: u64) -> Result<&TaskRecord, String> {
    Ok({
        store
            .rows
            .values()
            .find_map(|row| match row {
                Row::Core(Record::Tasks(tasks::Stored::Live(task))) if task.number == number => Some(task),
                _ => None,
            })
            .ok_or_else(|| String::from("stopped task remains live"))?
    })
}

fn producer(store: &Store) -> Option<u64> {
    store.rows.values().find_map(|row| match row {
        Row::Forge { row } => match row.as_ref() {
            temper_engine_domain_forge::Stored::ChangeHot(change) => change.delegate.as_ref().map(|(task, _)| *task),
            _ => None,
        },
        Row::Core(_) => None,
    })
}

fn counts(store: &Store, number: u64) -> Option<Counts> {
    store.rows.values().find_map(|row| match row {
        Row::Forge { row } => match row.as_ref() {
            temper_engine_domain_forge::Stored::ChangeHot(row)
                if row.delegate.as_ref().is_some_and(|(task, _)| *task == number) =>
            {
                let change = &row.change;
                Some(Counts {
                    repairs: change.repairs,
                    resolutions: change.resolutions,
                    updates: change.updates,
                    gate_failures: change.gate_failures.iter().map(|gate| (gate.number, gate.count)).collect(),
                })
            }
            _ => None,
        },
        Row::Core(_) => None,
    })
}

pub(super) fn ready(scenario: Story, store: &Store, other: &[Proc]) -> Result<bool, String> {
    Ok({
        let number = if matches!(scenario, Story::CodingAtStop) {
            let Some(number) = producer(store) else { return Ok(false) };
            let row = task(store, number)?;
            if row.run().expect("hosted fixture").saved.is_empty()
                || row.turn() == 0
                || !matches!(row.phase, tasks::Phase::Active(tasks::Active::Running { .. }))
            {
                return Ok(false);
            }
            let queried = other.iter().any(|proc| {
                let Proc::Peer(peer) = proc else { return false };
                peer.observations().iter().any(|seen| {
                    let skein_fake_peers::llm::Observation::Query { query, .. } = seen else { return false };
                    query
                        .messages
                        .iter()
                        .flat_map(|message| message.parts.iter())
                        .filter(|part| {
                            matches!(part,
                                skein_fake_llm_domain::api::Part::ToolCall { name, .. } if name.as_ref() == b"shell"
                            )
                        })
                        .count()
                        >= 2
                })
            });
            if !queried {
                return Ok(false);
            }
            number
        } else {
            1
        };
        for row in store.rows.values() {
            if let Row::Core(Record::Core(CoreRecord::Turn(turn))) = row
                && turn.task == number
                && turn.attempt == task(store, number)?.attempt
                && turn.turn > 0
            {
                return Ok(true);
            }
        }
        false
    })
}

pub(super) fn at_signal(scenario: Story, store: &Store) -> Result<Stopped, String> {
    Ok({
        let number = if matches!(scenario, Story::CodingAtStop) {
            producer(store).ok_or_else(|| String::from("producer"))?
        } else {
            1
        };
        let row = task(store, number)?;
        Stopped {
            task: number,
            attempt: row.attempt,
            interrupted: 0,
            tries: [row.tries(); 2],
            saved: [row.run().expect("hosted fixture").saved.clone(), row.run().expect("hosted fixture").saved.clone()],
            change: counts(store, number).map(|counts| [counts.clone(), counts]),
            next: None,
            writers: Vec::new(),
            workspace: None,
            saved_head: [None; 2],
            checkout_head: None,
            checkout_file: None,
        }
    })
}

pub(super) fn interrupted(stopped: &Stopped, store: &Store) -> Result<u32, String> {
    Ok({
        u32::try_from(store.rows.values().filter(|row| matches!(row,
        Row::Core(Record::Core(CoreRecord::Terminal(end))) if end.task == stopped.task && end.attempt == stopped.attempt && end.end == tasks::End::Recheck
    )).count()).map_err(|why| format!("interrupted terminals: {why:?}"))?
    })
}

/// Read the interrupted task after the drain and before the next start can claim it.
pub(super) fn due_after_stop(stopped: &Stopped, store: &Store) -> Result<(), String> {
    let row = task(store, stopped.task)?;
    if row.phase != tasks::Phase::Active(tasks::Active::Due)
        || row.attempt != stopped.attempt
        || row.tries() != stopped.tries[0]
        || row.run().expect("hosted fixture").retry_notice.is_some()
        || row.placed.is_some()
    {
        return Err(format!(
            "the interrupted attempt is due without spending a try, retrying or entering a hold: phase {:?}, attempt {}, tries {:?}, retry {:?}, hold {:?}",
            row.phase,
            row.attempt,
            row.tries(),
            row.run().expect("hosted fixture").retry_notice,
            row.placed
        ));
    }
    Ok(())
}

pub(super) fn next<'a>(stopped: &Stopped, store: &'a Store) -> Option<(u64, &'a Option<smith_channel::Workspace>)> {
    store.agent_records.iter().find_map(|record| match record {
        AgentRecord::Start { task, attempt, workspace, .. } if *task == stopped.task && *attempt > stopped.attempt => {
            Some((*attempt, workspace))
        }
        _ => None,
    })
}

fn accounting(stopped: &mut Stopped, store: &Store) -> Result<(), String> {
    let row = task(store, stopped.task)?;
    stopped.tries[1] = row.tries();
    stopped.saved[1].clone_from(&row.run().expect("hosted fixture").saved);
    if let Some(counts) = stopped.change.as_mut() {
        counts[1] = self::counts(store, stopped.task).ok_or_else(|| String::from("change remains"))?;
    }

    Ok(())
}

pub(super) fn at_restart(stopped: &mut Stopped, store: &Store) -> Result<(), String> {
    accounting(stopped, store)?;
    let row = task(store, stopped.task)?;
    // A lost terminal closes a failing row before its retries can hide the cause.
    let (attempt, workspace) = next(stopped, store).ok_or_else(|| {
        format!(
            "stopped task {} attempt {}: tries.lost == {}; Recheck terminals == {}; expected lost 0 and Recheck 1",
            stopped.task, stopped.attempt, stopped.tries[1].lost, stopped.interrupted
        )
    })?;
    stopped.next = Some(attempt);
    stopped.workspace.clone_from(workspace);
    // Check every held write resource, including a missing slot, against the new claim.
    for holding in &row.holdings {
        if let tasks::Holding::Write { resource, .. } = holding {
            let slot = store
                .rows
                .values()
                .find_map(|row| match row {
                    Row::Core(Record::Tasks(tasks::Stored::Writer(slot))) if &slot.resource == resource => Some(slot),
                    _ => None,
                })
                .ok_or_else(|| String::from("new claim owns each required writer slot"))?;
            match (&(slot.writer), &(tasks::Writer::Run { task: stopped.task, attempt })) {
                (left, right) if left != right => {
                    let finding = String::from("assertion `left == right` failed");
                    return Err(format!("{finding}\n left: {left:?}\nright: {right:?}"));
                }
                _ => {}
            }
        }
    }
    stopped.writers = store
        .rows
        .values()
        .filter_map(|row| match row {
            Row::Core(Record::Tasks(tasks::Stored::Writer(slot))) => match slot.writer {
                tasks::Writer::Run { task, attempt } if task == stopped.task => Some((attempt, slot.lost)),
                _ => None,
            },
            _ => None,
        })
        .collect();

    Ok(())
}

/// Read the prepared checkout before the restarted agent can change its tree.
pub(super) fn checkout(stopped: &mut Stopped, disk: &mut skein_fake_machine::Machine) -> Result<(), String> {
    let Some(workspace) = &stopped.workspace else { return Ok(()) };
    let directory = workspace.directories.as_slice().first().ok_or_else(|| String::from("prepared repository"))?;
    let at = directory.path.strip_prefix(b"/worker/").ok_or_else(|| String::from("checkout below worker root"))?;
    let root = disk.reopen_root(1);
    let metadata =
        [b"gitdirs/".as_slice(), at.strip_prefix(b"workspaces/").ok_or_else(|| String::from("workspace path"))?]
            .concat();
    let mut read = |path: &[u8]| {
        let file = disk
            .open(root, path, skein_fake_machine::How::ReadNoFollow)
            .map_err(|why| format!("checkout file: {why:?}"))?;
        let bytes = disk.read(file, 0, 4096).map_err(|why| format!("checkout bytes: {why:?}"))?;
        disk.close(file);
        Ok::<_, String>(bytes)
    };
    stopped.checkout_head = Some(u64::from_le_bytes(
        read(&[metadata.as_slice(), b"/temper-head"].concat())?
            .try_into()
            .map_err(|why| format!("counted git head: {why:?}"))?,
    ));
    stopped.checkout_file = Some(read(&[at, b"/conflict.txt"].concat())?);
    disk.close(root);

    Ok(())
}

/// Keep accounting through the restart's final drain as well as its Start boundary.
pub(super) fn after_drain(stopped: &mut Stopped, store: &Store) -> Result<(), String> {
    accounting(stopped, store)?;
    if store.rows.values().any(|row| {
        matches!(row,
            Row::Core(Record::Tasks(tasks::Stored::Writer(slot)))
                if slot.writer == tasks::Writer::Run { task: stopped.task, attempt: stopped.attempt }
        )
    }) {
        return Err(String::from("no writer slot retains the stopped attempt"));
    }

    Ok(())
}
