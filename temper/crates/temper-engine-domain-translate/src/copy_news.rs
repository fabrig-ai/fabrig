//! Words a copy chat hears from its work (temper/docs/design/domain/copies/following.md, 2 and 3).
use crate::RedCall;
use alloc::boxed::Box;
use jig_domain_core_vocabulary::tasks;
use skein_forge::api::Commit;
use skein_lib::{Decimal, List, bytes};
use temper_engine_domain_forge as forge;

#[derive(Debug)]
pub struct Notice {
    pub chat: u64,
    pub subscription: u64,
    pub words: Box<[u8]>,
}

struct Following {
    chat: u64,
    subscription: u64,
    offer: u32,
}

/// The open chat that follows work on this line.
#[must_use]
pub fn following_chat(forge: &forge::Domain, context: &tasks::RunContext) -> Option<u64> {
    let mut task = context.task;
    for parent in &context.lineage {
        if let Some(copy) = forge.copy(parent.task)
            && let Some(holder) = forge.holding_task_context(parent.task)
            && !forge::copy_closed(&holder.phase, holder.in_grace)
            && started_offer(copy, task).is_some()
        {
            return Some(parent.task);
        }
        task = parent.task;
    }
    None
}

fn following(forge: &forge::Domain, context: &tasks::RunContext) -> Option<Following> {
    let mut task = context.task;
    for parent in &context.lineage {
        let chat = parent.task;
        if let Some(copy) = forge.copy(chat)
            && let Some(holder) = forge.holding_task_context(chat)
            && !forge::copy_closed(&holder.phase, holder.in_grace)
            && let Some(offer) = started_offer(copy, task)
        {
            let subscription = forge.topic_subscriber(chat, &forge::Topic::Copy { holder: chat })?;
            return Some(Following { chat, subscription: subscription.number, offer });
        }
        task = chat;
    }
    None
}

#[must_use]
pub fn started_offer(copy: &forge::CopyRecord, task: u64) -> Option<u32> {
    for entry in &copy.offers {
        if entry.offer.state.started() == Some(task) {
            return Some(entry.offer.number);
        }
    }
    for entry in &copy.older_offers {
        if entry.started == Some(task) {
            return Some(entry.number);
        }
    }
    None
}

#[must_use]
pub fn landed(forge: &forge::Domain, bound: u32, change: u64, merge: Commit) -> Option<Notice> {
    let context = forge.procedure_context(change)?;
    let following = following(forge, context)?;
    let row = forge.change(change)?;
    let task = Decimal::of(change);
    let offer = Decimal::of(u64::from(following.offer));
    let commit = forge::commit_text(&merge);
    line(
        following,
        bound,
        &[b"Your work landed: task ", task.as_bytes(), b", `"],
        &row.title,
        &[
            b"`, into ",
            &row.base,
            b" at ",
            commit.get(..12).expect("commit digits"),
            b" (offer ",
            offer.as_bytes(),
            b").",
        ],
    )
}

#[must_use]
pub fn red(forge: &forge::Domain, bound: u32, goal: u64, call: &RedCall) -> Option<Notice> {
    let context = forge.holding_task_context(goal)?;
    let following = following(forge, context)?;
    let task = Decimal::of(goal);
    let offer = Decimal::of(u64::from(following.offer));
    let (act, key, why, at, commit) = match call {
        RedCall::Record { key, at, why } => (b" recorded red ".as_slice(), key, why, b" at ".as_slice(), head_text(at)),
        RedCall::End { key, why } => (b" ended red ".as_slice(), key, why, b"".as_slice(), Box::default()),
        RedCall::List => return None,
    };
    line(
        following,
        bound,
        &[b"Your work's goal ", task.as_bytes(), act, key, at, &commit, b" (offer ", offer.as_bytes(), b"): "],
        why,
        &[],
    )
}

// Unlike an adapter commit, a red's head already has its exact object width.
fn head_text(head: &[u8]) -> Box<[u8]> {
    let mut digits = List::with_capacity(64);
    for &byte in head {
        for digit in forge::hex(byte) {
            digits.push(digit).expect("admitted red head width");
        }
    }
    digits.into_boxed()
}

fn line(following: Following, bound: u32, before: &[&[u8]], text: &[u8], after: &[&[u8]]) -> Option<Notice> {
    let before = bytes::concat(before);
    let after = bytes::concat(after);
    let room = skein_lib::usize_of(bound).checked_sub(before.len())?.checked_sub(after.len())?;
    let text = forge::text::fit(&bytes::utf8_replaced(text), room, b"");
    Some(Notice {
        chat: following.chat,
        subscription: following.subscription,
        words: bytes::concat(&[&before, &text, &after]),
    })
}

