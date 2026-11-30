//! A copy chat hears the work its offers started (temper/docs/design/domain/copies/following.md, 2 and 3).
use super::{Domain, Env, Limits, Up, forge, forge_route, forge_up, tasks};
use crate::RedCall;
use alloc::boxed::Box;
use skein_forge::api::Commit;
use skein_lib::{Decimal, List, bytes};

pub(super) struct Notice {
    chat: u64,
    subscription: u64,
    words: Box<[u8]>,
}

struct Following {
    chat: u64,
    subscription: u64,
    offer: u32,
}

fn following(domain: &Domain, task: u64) -> Option<Following> {
    let mut current = domain.tasks().task(task)?;
    for _ in 0..current.depth {
        let tasks::Party::Task(parent) = current.requester else { return None };
        let chat = domain.tasks().task(parent)?;
        if let Some(copy) = domain.forge.copy(parent)
            && !forge_route::copy_closed(chat)
            && let Some(offer) = started_offer(copy, current.number)
        {
            let subscription = domain.forge.topic_subscriber(parent, &forge::Topic::Copy { holder: parent })?;
            return Some(Following { chat: parent, subscription: subscription.number, offer });
        }
        current = chat;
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

pub(super) fn landed(domain: &mut Domain, env: &Env<Limits>, change: u64, merge: Commit) {
    let Some(following) = following(domain, change) else { return };
    let Some(row) = domain.forge.change(change) else { return };
    let task = Decimal::of(change);
    let offer = Decimal::of(u64::from(following.offer));
    let commit = forge::commit_text(&merge);
    let Some(notice) = line(
        following,
        env.limits.tasks.message_bytes,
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
    ) else {
        return;
    };
    keep(domain, env, notice);
}

pub(super) fn red(domain: &Domain, env: &Env<Limits>, goal: u64, call: &RedCall) -> Option<Notice> {
    let following = following(domain, goal)?;
    let task = Decimal::of(goal);
    let offer = Decimal::of(u64::from(following.offer));
    let (act, key, why, at, commit) = match call {
        RedCall::Record { key, at, why } => (b" recorded red ".as_slice(), key, why, b" at ".as_slice(), head_text(at)),
        RedCall::End { key, why } => (b" ended red ".as_slice(), key, why, b"".as_slice(), Box::default()),
        RedCall::List => return None,
    };
    line(
        following,
        env.limits.tasks.message_bytes,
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

pub(super) fn keep(domain: &mut Domain, env: &Env<Limits>, notice: Notice) {
    if let Some(up) = domain.engine.core_mut().connector_news(
        notice.chat,
        notice.subscription,
        tasks::NewsClass::Kept,
        notice.words,
        env.wall,
    ) {
        forge_up(domain, Up::Topics(up));
    }
}
