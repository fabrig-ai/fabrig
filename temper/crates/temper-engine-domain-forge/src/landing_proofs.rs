//! Landing proof observations, written with their durable transitions
//! (temper/docs/design/domain/landing-history.md, 2.2 and 3.2–3.4).
use crate::{Domain, LandingRow, LandingRun, Limits, Operation, Request, history, runs};
use skein_forge::api;
use skein_lib::{Env, List, Queue, Wall};
use temper_engine_domain_forge_landing as policy;

fn step(row: &LandingRow, what: history::What, head: Option<api::Commit>) -> history::Step {
    history::Step {
        what,
        landing: None,
        head,
        base: round_base(row),
        operation: history::Operation::Of(row.landing.task),
        attempt: u32::from(row.landing.preparation),
        source_at: None,
        destination: None,
    }
}

fn round_base(row: &LandingRow) -> Option<api::Commit> {
    let mut base = None;
    for member in &row.landing.members {
        if member.candidate.is_some() && member.left.is_none() {
            base = member.base;
        }
    }
    if base.is_none() {
        for member in &row.landing.members {
            if member.candidate.is_some() {
                base = member.base;
            }
        }
    }
    base
}
fn members(
    d: &mut Domain,
    wall: Wall,
    row: &LandingRow,
    through: Option<u16>,
    step: history::Step,
    out: &mut Queue<Request>,
) {
    members_at(d, wall, row, through, row.landing.preparation, step, out);
}

fn members_at(
    d: &mut Domain,
    wall: Wall,
    row: &LandingRow,
    through: Option<u16>,
    round: u16,
    step: history::Step,
    out: &mut Queue<Request>,
) {
    let base = round_base(row);
    for (index, member) in row.landing.members.iter().enumerate() {
        if member.candidate.is_none() || member.base != base {
            continue;
        }
        if let Some(top) = through
            && (index > usize::from(top) || member.left.is_some())
        {
            continue;
        }
        let mut step = step.clone();
        step.landing = Some(history::InLanding { task: row.landing.task, round, unit: member.unit });
        d.write_event(wall, member.change, step, out);
    }
}

/// The entry's observation mark, not the in-memory follower, decides whether
/// either interval end is new. A completed run first seen has no invented start.
pub(crate) fn run(
    d: &mut Domain,
    env: &Env<Limits>,
    row: &mut LandingRow,
    flight: &runs::Follow,
    verdict: Option<history::GateVerdict>,
    out: &mut Queue<Request>,
) {
    let Some(run) = &flight.run else { return };
    let Some(entry) = row.run_entry(flight.entry).copied() else { return };
    let mut attempt = 1;
    for job in &run.jobs {
        attempt = attempt.max(job.attempt);
    }
    // A provider may omit jobs on a listing; the committed rerun names its attempt.
    if entry.operation == Operation::Rerun {
        for follow in row.follows() {
            if follow.entry.entry == entry.entry
                && let Some(job) = follow.reruns.last()
            {
                attempt = attempt.max(job.attempt.saturating_add(1));
            }
        }
    }
    let same = match entry.run {
        Some(mark) => mark.id == run.id && mark.attempt == attempt,
        None => false,
    };
    if same
        && let Some(mark) = entry.run
        && mark.ended
    {
        return;
    }
    let member = row.landing.members.get(usize::from(entry.member)).expect("flight member");
    let superseded = entry.preparation != Some(row.landing.preparation)
        || member.candidate != Some(flight.commit)
        || (row.landing.round.ending.is_some() && row.landing.round.ending != Some(policy::RoundEnd::Cut))
        || row.landing.phase == policy::Phase::Cancelled;
    let verdict = if superseded { Some(history::GateVerdict::Superseded) } else { verdict };
    let key = crate::landing::input_commit(&flight.inputs, b"temper_key").expect("gate key");
    let started = !same && verdict.is_none() && run.state != api::RunState::Completed;
    if started || verdict.is_some() {
        let prior;
        let context = if superseded {
            // Members retain their identities when a round drops its prefixes.
            let mut context = row.clone();
            for member in &mut context.landing.members {
                member.candidate =
                    if member.head.is_some() && member.base == entry.base { Some(flight.commit) } else { None };
            }
            prior = context;
            &prior
        } else {
            &*row
        };
        let what = match verdict {
            Some(verdict) => history::What::GateEnded { gate: entry.gate, key, verdict },
            None => history::What::Gate { gate: entry.gate, key },
        };
        let mut event = step(context, what, Some(flight.commit));
        event.base = None;
        event.operation = history::Operation::Of(run.id);
        event.attempt = attempt;
        if started {
            event.source_at = Some(Wall::from_nanos(
                env.wall
                    .as_nanos()
                    .saturating_sub(env.now.as_nanos().saturating_sub(run.created.as_nanos()))
                    .saturating_add(run.created.as_nanos().saturating_sub(env.now.as_nanos())),
            ));
        }
        members_at(d, env.wall, context, None, entry.preparation.unwrap_or(row.landing.preparation), event, out);
    }
    if started || verdict.is_some() || same {
        row.run_entry_mut(flight.entry).expect("flight entry").run =
            Some(LandingRun { id: run.id, attempt, ended: verdict.is_some(), clock: flight.clock });
    }
}

/// A saved search-bound transition also starts the next probe, if any.
pub(crate) fn search(d: &mut Domain, wall: Wall, old: &LandingRow, row: &LandingRow, out: &mut Queue<Request>) {
    if old.landing.preparation != row.landing.preparation || old.landing.round.search == row.landing.round.search {
        return;
    }
    let Some(search) = &row.landing.round.search else { return };
    if let Some(previous) = &old.landing.round.search {
        if let Some(probe) = policy::probe(&old.landing) {
            let prefix = old.landing.members.get(usize::from(probe)).expect("probe").candidate;
            let event = step(old, history::What::ProbeEnded { green: search.green != previous.green }, prefix);
            let event = history::Step {
                base: None,
                operation: history::Operation::Of(u64::from(old.landing.preparation)),
                attempt: 0,
                ..event
            };
            members(d, wall, old, None, event, out);
        }
    } else {
        let head =
            row.landing.members.get(usize::from(search.red.checked_sub(1).expect("red"))).expect("red").candidate;
        members(d, wall, row, None, step(row, history::What::Search, head), out);
    }
    if let Some(probe) = policy::probe(&row.landing) {
        let head = row.landing.members.get(usize::from(probe)).expect("probe").candidate;
        let event = history::Step {
            base: None,
            operation: history::Operation::Of(u64::from(row.landing.preparation)),
            attempt: 0,
            ..step(row, history::What::Probe, head)
        };
        members(d, wall, row, None, event, out);
    } else {
        let red = row.landing.members.get(usize::from(search.red.checked_sub(1).expect("red"))).expect("red");
        let green = match search.green.checked_sub(1) {
            Some(index) => row.landing.members.get(usize::from(index)).expect("green").candidate,
            None => None,
        };
        let what = history::What::Searched { green, red: red.candidate.expect("red prefix"), blamed: red.unit };
        members(d, wall, row, None, step(row, what, None), out);
    }
}

pub(crate) fn proved(d: &mut Domain, wall: Wall, old: &LandingRow, row: &LandingRow, out: &mut Queue<Request>) {
    if !matches_proving(&old.landing.phase) {
        return;
    }
    let Some(top) = crate::landing::round_top(row) else { return };
    let member = row.landing.members.get(usize::from(top)).expect("proved top");
    let mut proofs = List::with_capacity(u32::try_from(member.gates.len()).expect("gates"));
    for (number, gate) in member.gates.iter().enumerate() {
        if let policy::Proof::Passed { key } = gate.proof {
            let repository =
                api::Repository { forge: member.repository.forge, repository: member.repository.repository };
            let configured = d.train_gate(row, repository, number).expect("configured gate");
            let receipt_key = crate::ReceiptKey {
                project: row.landing.project,
                repository,
                check: crate::Check::Gate(configured.name.clone()),
                key,
            };
            let received = match d.receipt(&receipt_key) {
                Some(receipt) => Some(receipt.run.id),
                None => None,
            };
            let number = u16::try_from(number).expect("gate");
            let mut run = None;
            for follow in row.follows() {
                run = proved_run(follow.entry, row.landing.preparation, top, number, received).or(run);
            }
            for entry in &row.entries {
                run = proved_run(*entry, row.landing.preparation, top, number, received).or(run);
            }
            proofs.push(history::Proof { gate: number, run }).expect("gates");
        }
    }
    let event = step(row, history::What::Proved { proofs: proofs.into_boxed() }, member.candidate);
    members(d, wall, row, Some(top), event, out);
}
fn proved_run(
    entry: crate::LandingEntry,
    preparation: u16,
    member: u16,
    gate: u16,
    received: Option<u64>,
) -> Option<u64> {
    if entry.preparation == Some(preparation)
        && entry.member == member
        && entry.gate == gate
        && let Some(mark) = entry.run
        && mark.ended
        && Some(mark.id) == received
    {
        Some(mark.id)
    } else {
        None
    }
}
fn matches_proving(phase: &policy::Phase) -> bool {
    match phase {
        policy::Phase::Proving => true,
        policy::Phase::Waiting
        | policy::Phase::Preparing
        | policy::Phase::Proved { .. }
        | policy::Phase::Turn { .. }
        | policy::Phase::Landed
        | policy::Phase::Held { .. }
        | policy::Phase::Cancelled => false,
    }
}

/// Successful outbox settlement removes the merge/record entry in this decision.
pub(crate) fn made(d: &mut Domain, wall: Wall, row: &LandingRow, entry: crate::LandingEntry, out: &mut Queue<Request>) {
    let member = row.landing.members.get(usize::from(entry.member)).expect("merge member");
    if entry.operation == Operation::Merge {
        let mut count = 0_u16;
        for member in row.landing.members.iter().take(usize::from(entry.member).saturating_add(1)) {
            if member.left.is_none() && member.landed.is_none() && member.candidate.is_some() {
                count = count.checked_add(1).expect("members");
            }
        }
        let event = step(row, history::What::Turn { members: count }, member.candidate);
        members(d, wall, row, Some(entry.member), event, out);
    } else if entry.operation == Operation::Record {
        let mut event = step(row, history::What::Recorded { state: history::RecordedState::Merged }, member.landed);
        event.base = None;
        event.operation = history::Operation::Of(member.pull.expect("recorded member pull"));
        event.attempt = 0;
        event.landing =
            Some(history::InLanding { task: row.landing.task, round: row.landing.preparation, unit: member.unit });
        d.write_event(wall, member.change, event, out);
    }
}
