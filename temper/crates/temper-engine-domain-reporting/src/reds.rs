//! Red facts for fenced runs and bounded flake diagnostics.
use alloc::boxed::Box;
use forge::routing::branch_what;
use jig_domain_core_vocabulary::tasks;
use skein_lib::{Decimal, List};
use temper_engine_domain_boundary::wire::{self, RunRed};
use temper_engine_domain_forge as forge;

/// Read only the reds applying to this live, fenced attempt.
#[must_use]
pub fn reds_for_run(forge: &forge::Domain, bound: u32, name_bytes: u32, run: &tasks::RunContext) -> Box<[RunRed]> {
    let mut rows = List::with_capacity(bound);
    if let Some(goal) = goal_for_run(forge, name_bytes, run) {
        for (_, red) in forge.reds(goal) {
            rows.push(RunRed { key: red.key.clone(), head: red.head.clone() }).expect("bounded goal reds");
        }
    }
    rows.into_boxed()
}

/// Answer only for the attempt which still serves the worker's request.
#[must_use]
pub fn landed_answer(forge: &forge::Domain, run: &tasks::RunContext, attempt: u64, head: &[u8; 32]) -> wire::Answer {
    if serves_attempt(run, attempt) && landed_for_run(forge, run, head) {
        wire::Answer::Landed
    } else {
        wire::Answer::Unlanded
    }
}

/// Does this run still serve the named attempt?
#[must_use]
pub fn serves_attempt(run: &tasks::RunContext, asking: u64) -> bool {
    use jig_domain_contract::ops::{Active, Closing, Phase, Stage, Was};
    match &run.phase {
        Phase::Active(Active::Claimed { attempt } | Active::Running { attempt })
        | Phase::Closing(Closing { stage: Stage::Run { attempt }, .. })
        | Phase::Held {
            was:
                Was::Active(Active::Claimed { attempt } | Active::Running { attempt })
                | Was::Closing(Closing { stage: Stage::Run { attempt }, .. }),
            ..
        } => *attempt == asking,
        Phase::Waiting
        | Phase::Active(Active::Idle | Active::Due | Active::Preparing | Active::BackingOff { .. })
        | Phase::Closing(Closing {
            stage: Stage::Delegates | Stage::Effects | Stage::Releases | Stage::Settled, ..
        })
        | Phase::Held {
            was:
                Was::Waiting
                | Was::Active(Active::Idle | Active::Due | Active::Preparing | Active::BackingOff { .. })
                | Was::Closing(Closing {
                    stage: Stage::Delegates | Stage::Effects | Stage::Releases | Stage::Settled, ..
                }),
            ..
        }
        | Phase::Ended(_) => false,
    }
}

/// Read whether this run started from a dependency that has landed
/// (temper/docs/design/domain/forge/change/questions.md, 1, A running producer catches up).
#[must_use]
pub fn landed_for_run(forge: &forge::Domain, run: &tasks::RunContext, head: &[u8; 32]) -> bool {
    use temper_engine_domain_forge_change::{Early, State};
    let Some(change) = change_for_run(forge, run) else { return false };
    let started = match &change.change.early {
        Early::None => return false,
        Early::Started(started) | Early::Spent(started) => started,
    };
    for entry in started {
        if &entry.head != head {
            continue;
        }
        let Some(dependency) = forge.change(entry.task) else { continue };
        match &dependency.change.state {
            State::Landed { .. } | State::Red { .. } | State::Cleared { .. } | State::Uncleared { .. } => return true,
            State::Taking { .. }
            | State::Producing { .. }
            | State::Opening { .. }
            | State::Recreating { .. }
            | State::Reopening { .. }
            | State::Checking { .. }
            | State::Gating { .. }
            | State::Ready { .. }
            | State::Preparing { .. }
            | State::CancellingGates { .. }
            | State::Queued { .. }
            | State::First { .. }
            | State::Updating { .. }
            | State::WaitingProducer { .. }
            | State::Resolving { .. }
            | State::WaitingCopy { .. }
            | State::Repairing { .. }
            | State::Landing { .. }
            | State::NoChange { .. }
            | State::Ended
            | State::Held { .. }
            | State::Judging { .. } => {}
        }
    }
    false
}

fn goal_for_run(forge: &forge::Domain, bound: u32, run: &tasks::RunContext) -> Option<u64> {
    if forge.holds_goal_branch(run.task) {
        return Some(run.task);
    }
    let change = change_for_run(forge, run)?;
    goal_for_change(forge, bound, change)
}

#[must_use]
pub fn goal_for_change(forge: &forge::Domain, bound: u32, change: &forge::ChangeRow) -> Option<u64> {
    let name = forge::Name {
        forge: change.repository.forge,
        repository: change.repository.repository,
        what: branch_what(&change.base, bound)?,
    };
    forge.goal_branch_holder(&name)
}

#[must_use]
pub fn change_for_run<'a>(forge: &'a forge::Domain, run: &tasks::RunContext) -> Option<&'a forge::ChangeRow> {
    if let Some(change) = forge.change(run.task) {
        return Some(change);
    }
    for requester in &run.lineage {
        if let Some(change) = forge.change(requester.task) {
            return Some(change);
        }
    }
    None
}

#[must_use]
pub fn flake_body(
    repository: &forge::Repository,
    task: u64,
    attempt: u64,
    results: &wire::CheckResults,
    flake: &wire::Flake,
) -> Box<[u8]> {
    let mut body = List::uncapped();
    append(&mut body, b"A test failed in a delivery's check and passed when its process ran again, with nothing else of the check running.\nRepository: ");
    if repository.owner.is_empty() || repository.name.is_empty() {
        for words in [
            b"forge ".as_slice(),
            Decimal::of(u64::from(repository.provider.forge)).as_bytes(),
            b", repository ",
            Decimal::of(u64::from(repository.provider.repository)).as_bytes(),
        ] {
            append(&mut body, words);
        }
    } else {
        append(&mut body, &repository.owner);
        append(&mut body, b"/");
        append(&mut body, &repository.name);
    }
    for words in [
        b"\nTest: ".as_slice(),
        &flake.key,
        b"\nSeen in task ",
        Decimal::of(task).as_bytes(),
        b"'s check ",
        Decimal::of(results.check).as_bytes(),
        b" (attempt ",
        Decimal::of(attempt).as_bytes(),
        b"): tree ",
    ] {
        append(&mut body, words);
    }
    append_hex(&mut body, &results.tree);
    append(&mut body, b", base ");
    match &results.base {
        Some(base) => append_hex(&mut body, base),
        None => append(&mut body, b"none"),
    }
    append(&mut body, b".\nIts log under load:\n");
    append(&mut body, &flake.log);
    forge::findings::cut_words(body.as_slice(), 4096)
}

fn append(out: &mut List<u8>, words: &[u8]) {
    for &byte in words {
        out.push(byte).expect("bounded check words");
    }
}

fn append_hex(out: &mut List<u8>, bytes: &[u8]) {
    for &byte in bytes {
        append(out, &[skein_lib::bytes::hex_digit(byte >> 4), skein_lib::bytes::hex_digit(byte & 15)]);
    }
}

#[must_use]
pub fn character_start(words: &[u8], limit: usize) -> usize {
    let mut end = words.len().min(limit);
    while end > 0
        && match words.get(end) {
            Some(byte) => byte & 0xc0 == 0x80,
            None => false,
        }
    {
        end = end.saturating_sub(1);
    }
    end
}

#[cfg(test)]
mod tests;
