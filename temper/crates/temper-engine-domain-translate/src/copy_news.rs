//! Words a copy chat hears from its work (temper/docs/design/domain/copies/following.md, 2 and 3).
use crate::RedCall;
use alloc::boxed::Box;
use jig_domain_tasks as tasks;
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

fn following(tasks: &tasks::Domain, forge: &forge::Domain, task: u64) -> Option<Following> {
    let (chat, offer) = following_chat(tasks, forge, tasks.task(task)?)?;
    let subscription = forge.topic_subscriber(chat, &forge::Topic::Copy { holder: chat })?;
    Some(Following { chat, subscription: subscription.number, offer })
}

/// The chat and offer this task follows, including when only the task's ended row remains.
#[must_use]
pub fn following_chat(tasks: &tasks::Domain, forge: &forge::Domain, row: &tasks::TaskRecord) -> Option<(u64, u32)> {
    let mut number = row.number;
    let mut requester = row.requester;
    for _ in 0..row.depth {
        let tasks::Party::Task(parent) = requester else { return None };
        let chat = tasks.task(parent)?;
        if let Some(copy) = forge.copy(parent)
            && !forge::copy_closed(&chat.phase, chat.grace.is_some())
            && let Some(offer) = started_offer(copy, number)
        {
            return Some((parent, offer));
        }
        number = parent;
        requester = chat.requester;
    }
    None
}

fn started_offer(copy: &forge::CopyRecord, task: u64) -> Option<u32> {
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
pub fn landed(tasks: &tasks::Domain, forge: &forge::Domain, bound: u32, change: u64, merge: Commit) -> Option<Notice> {
    let following = following(tasks, forge, change)?;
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
pub fn red(tasks: &tasks::Domain, forge: &forge::Domain, bound: u32, goal: u64, call: &RedCall) -> Option<Notice> {
    let following = following(tasks, forge, goal)?;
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
