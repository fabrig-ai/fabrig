//! The accepted gathering's kept inputs and progress (temper/docs/design/domain/copies/offers.md, 3.3).
use alloc::boxed::Box;
use jig_domain_core as core;
use skein_lib::{Decimal, List, bytes};
use temper_engine_domain_forge_vocabulary as forge;

#[must_use]
pub fn same_request(holder: u64, start: &forge::MilestoneStart, digest: [u8; 32], call: forge::AcceptOffer) -> bool {
    digest == start.digest && call == request_for(holder, start)
}

#[must_use]
pub fn request_for(holder: u64, start: &forge::MilestoneStart) -> forge::AcceptOffer {
    let budget =
        if let Some(amount) = start.budget { forge::OpenBudget::Amount(amount) } else { forge::OpenBudget::AsAllowed };
    forge::AcceptOffer { project: start.project, task: holder, offer: start.offer, budget }
}

#[must_use]
pub fn place(start: &forge::MilestoneStart) -> u8 {
    if start.refusal.is_some() {
        return u8::MAX;
    }
    if start.awaiting_work() {
        return 0;
    }
    // The work's root occupies place zero; following a gathering are its goals and the Conclude.
    u8::try_from(start.made.len().checked_add(1).expect("bounded steps")).expect("bounded steps")
}

/// Wait for the named earlier goals and the chat's own preceding change.
#[must_use]
pub fn goal_dependencies(start: &forge::MilestoneStart, goal: &forge::OfferGoal) -> Box<[core::Dependency]> {
    let mut dependencies = List::with_capacity(17);
    for name in &goal.after {
        for (earlier, &task) in start.goals.iter().zip(&start.made) {
            if &earlier.name == name {
                dependencies.push(core::Dependency::Existing(task)).expect("bounded waits");
                break;
            }
        }
    }
    if let Some(task) = start.dependency() {
        dependencies.push(core::Dependency::Existing(task)).expect("the chat's live change");
    }
    dependencies.into_boxed()
}

#[must_use]
pub fn failure_words(start: &forge::MilestoneStart, why: &[u8]) -> Box<[u8]> {
    let number = Decimal::of(u64::from(start.offer));
    let words = if let Some(goal) = start.goals.get(start.made.len()) {
        bytes::concat(&[b"offer ", number.as_bytes(), b"'s goal `", &goal.name, b"` was refused: ", why])
    } else {
        bytes::concat(&[b"offer ", number.as_bytes(), b"'s milestone could not be concluded: ", why])
    };
    let text = bytes::utf8_replaced(&words);
    bytes::copy_of(bytes::utf8_prefix(&text, 1024))
}
