//! Committed offers bound the run's unread inbox (domain/tasks/messages.md, 2; domain/engine/executors.md, 4).
use crate::{Core, PendingRelay, engine::hosts::HostWork};

pub(crate) fn room(core: &Core, task: u64, most: u32) -> bool {
    let Some(proof) = core.proofs.get(&task) else { return false };
    if proof.terminal.is_some() {
        return false;
    }
    proof.outstanding.len() < skein_lib::length::usize_of(most)
}

pub(crate) fn next(core: &mut Core, task: u64, most: u32) -> Option<HostWork> {
    if core.stopping() || core.relaying.contains_key(&task) || !room(core, task, most) {
        return None;
    }
    let proof = core.proofs.get(&task)?;
    let attempt = proof.attempt;
    let previous = proof.offered;
    let word = core.tasks.next_waiting(task, previous)?;
    assert!(
        core.relaying
            .insert(
                task,
                PendingRelay { previous, message: word.number, brings_news: !jig_domain_tasks::own_timer(task, &word) }
            )
            .expect("relay per live task")
            .is_none(),
        "one relay per run"
    );
    Some(HostWork::Relay { task, attempt, word })
}
