//! Words about retained work for Home’s status agent (temper/docs/design/domain/forge/attention.md, 3).
use jig_domain_core::{self as core, Core};
use jig_domain_tasks as tasks;
use skein_lib::{Decimal, List, Wall};
use temper_engine_domain_forge as forge;

mod milestones;

/// Assemble the status agent’s live goals, milestones, signers and findings in order.
#[must_use]
#[expect(
    clippy::too_many_arguments,
    reason = "the three already assembled sections keep their place around the work rows"
)]
pub fn words(
    core: &Core,
    forge: &forge::Domain,
    limits: &core::Limits,
    project: u32,
    since: Wall,
    facts: &[u8],
    findings: &[u8],
    signers: &[u64],
) -> List<u8> {
    let mut words = List::uncapped();
    append(&mut words, facts);
    append(&mut words, b"Live goals:\n");
    for candidate in core.tasks.view_tasks() {
        let Some(row) = core.tasks.task(candidate.number) else { continue };
        if row.project != project || row.tracked.is_none() || tasks::gathering::executor(row.executor) {
            continue;
        }
        let Ok(chip) = jig_domain_core::documents::chip_from_row(limits, row) else {
            continue;
        };
        if let Some(parent) = milestone_parent(core, row.requester)
            && let Ok(chip) = jig_domain_core::documents::chip_from_row(limits, parent)
        {
            append(&mut words, &chip.title.bytes);
            append(&mut words, " › ".as_bytes());
        }
        append(&mut words, &chip.title.bytes);
        append(&mut words, b": ");
        append(&mut words, Decimal::of(u64::from(row.ended_delegates.done)).as_bytes());
        append(&mut words, b" of ");
        let total = delegate_total(row);
        append(&mut words, Decimal::of(u64::from(total)).as_bytes());
        append(&mut words, b" parts done");
        append_open_questions(&mut words, open_to_a_person(core, row));
        append(&mut words, b"\n");
    }
    milestones::append_rows(core, forge, limits, project, since, &mut words);
    if !signers.is_empty() {
        append(&mut words, b"People who signed:\n");
        for person in signers {
            append(&mut words, b"- person ");
            append(&mut words, Decimal::of(*person).as_bytes());
            append(&mut words, b": ");
            append(&mut words, signer_name(core, project, *person));
            append(&mut words, b"\n");
        }
    }
    append(&mut words, findings);
    words
}

fn delegate_total(row: &tasks::TaskRecord) -> u32 {
    u32::try_from(row.delegates.len())
        .expect("bounded live delegates")
        .saturating_add(row.ended_delegates.done)
        .saturating_add(row.ended_delegates.failed)
}

#[must_use]
pub fn open_to_a_person(core: &Core, row: &tasks::TaskRecord) -> u32 {
    let mut count = 0_u32;
    for number in &row.delegates {
        if let Some(delegate) = core.tasks.task(*number)
            && let tasks::Executor::Person(_) = delegate.executor
        {
            count = count.checked_add(1).expect("bounded live delegates");
        }
    }
    count
}

pub fn append_open_questions(words: &mut List<u8>, count: u32) {
    if count == 0 {
        return;
    }
    append(words, b", ");
    append(words, Decimal::of(u64::from(count)).as_bytes());
    append(words, if count == 1 { b" question open to a person" } else { b" questions open to a person" });
}

fn milestone_parent(core: &Core, requester: tasks::Party) -> Option<&tasks::TaskRecord> {
    let number = match requester {
        tasks::Party::Task(number) => number,
        tasks::Party::Person(_) | tasks::Party::Deployment { .. } => return None,
    };
    let row = core.tasks.task(number)?;
    if tasks::gathering::executor(row.executor) { Some(row) } else { None }
}

fn signer_name(core: &Core, project: u32, person: u64) -> &[u8] {
    match core.people.member_name(project, person) {
        Some(name) => name,
        None => b"no longer a member",
    }
}

fn append(words: &mut List<u8>, bytes: &[u8]) {
    for &byte in bytes {
        words.push(byte).expect("status words");
    }
}
