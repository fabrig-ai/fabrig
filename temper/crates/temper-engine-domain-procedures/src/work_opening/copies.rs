//! Admit a copy-holding start before creating its task (temper/docs/design/domain/copies/README.md, 5).
use super::{Limits, Refusal, forge, tasks};
use skein_lib::List;
use temper_engine_domain_ways::work::cap_words;

pub(super) fn admit(forge: &forge::Domain, limits: &Limits, project: u32, person: u64) -> Result<(), Refusal> {
    let cap = limits.forge.live_copies_per_person;
    let mut holders = List::uncapped();
    for task in &forge.copy_holders(project, limits.forge.name_bytes) {
        if owned_by(task, person) {
            holders.push(task.task).expect("one entry per live copy holder");
        }
    }
    if holders.len() < u32::from(cap) {
        Ok(())
    } else {
        Err(Refusal::Words(cap_words(
            project,
            cap,
            &holders,
            temper_client_protocol_wire::v1::CEILINGS.work_refused_words,
        )))
    }
}

fn owned_by(task: &tasks::RunContext, person: u64) -> bool {
    match task.requester {
        tasks::Party::Person(owner) => owner == person,
        tasks::Party::Task(_) => {
            let Some(root) = task.lineage.last() else { return false };
            root.requester == tasks::Party::Person(person)
        }
        tasks::Party::Deployment { .. } => false,
    }
}
