//! Words a copy chat hears from its work.
use crate::RedCall;
use alloc::boxed::Box;
use jig_domain_core_vocabulary::tasks;
use skein_forge::api::Commit;
use skein_lib::{Decimal, List, bytes};
use temper_engine_domain_forge as forge;
use temper_engine_domain_forge_change::State;

#[derive(Debug)]
pub struct Notice {
    pub chat: u64,
    pub subscription: u64,
    pub class: forge::Class,
    pub words: Box<[u8]>,
}

struct Following {
    chat: u64,
    subscription: u64,
    offer: u32,
    class: forge::Class,
}

/// The open chat that follows work on this line.
#[must_use]
pub fn following_chat(forge: &forge::Domain, context: &tasks::RunContext) -> Option<u64> {
    let mut task = context.task;
    for parent in &context.lineage {
        if let Some(copy) = forge.copy(parent.task)
            && open(forge, parent.task)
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
            && open(forge, chat)
            && let Some(offer) = started_offer(copy, task)
        {
            return listener(forge, chat, offer, forge::Class::Kept);
        }
        task = chat;
    }
    None
}

fn open(forge: &forge::Domain, chat: u64) -> bool {
    let Some(holder) = forge.holding_task_context(chat) else { return false };
    !forge::copy_closed(&holder.phase, holder.in_grace)
}

fn listener(forge: &forge::Domain, chat: u64, offer: u32, class: forge::Class) -> Option<Following> {
    let subscription = forge.topic_subscriber(chat, &forge::Topic::Copy { holder: chat })?;
    Some(Following { chat, subscription: subscription.number, offer, class })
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
    landing_line(following, bound, forge.change(change)?, merge)
}

#[must_use]
pub fn own_change_ended(
    forge: &forge::Domain,
    bound: u32,
    chat: u64,
    change: u64,
    offer: u32,
    class: forge::Class,
    merge: Option<Commit>,
) -> Option<Notice> {
    if !open(forge, chat) {
        return None;
    }
    let following = listener(forge, chat, offer, class)?;
    let row = forge.change(change)?;
    if let Some(merge) = merge {
        return Some(single_line(landing_line(following, bound, row, merge)?));
    }
    let (ending, detail) = match row.ending.as_ref()? {
        forge::Ending::Landed => return None,
        forge::Ending::Cancelled => (b"`, was cancelled".as_slice(), b"".as_slice()),
        forge::Ending::Failed { line } => (b"`, failed: ".as_slice(), line.as_ref()),
        forge::Ending::NoChange => {
            let State::NoChange { words } = &row.change.state else { return None };
            (b"`, ended with nothing to land: ".as_slice(), words.as_ref())
        }
    };
    let task = Decimal::of(change);
    let offer = Decimal::of(u64::from(offer));
    let notice = line(
        following,
        bound,
        &[b"Your work won't land: task ", task.as_bytes(), b", `"],
        &row.title,
        (ending, detail),
        &[b" (offer ", offer.as_bytes(), b")."],
    )?;
    Some(single_line(notice))
}

// A hook's tail can contain line breaks; the same line must fit a quiet holding.
#[expect(clippy::disallowed_methods, reason = "the formatted line is UTF-8 and Unicode line breaks must be folded")]
fn single_line(mut notice: Notice) -> Notice {
    let text = bytes::utf8_replaced(&notice.words);
    let text = core::str::from_utf8(&text).expect("replaced invalid UTF-8");
    let mut plain = List::with_capacity(u32::try_from(text.len()).expect("fitted message length"));
    for character in text.chars() {
        let character =
            if character.is_control() || character == '\u{2028}' || character == '\u{2029}' { ' ' } else { character };
        let mut encoded = [0; 4];
        for &byte in character.encode_utf8(&mut encoded).as_bytes() {
            plain.push(byte).expect("replacing controls with spaces cannot lengthen the line");
        }
    }
    notice.words = plain.into_boxed();
    notice
}

fn landing_line(following: Following, bound: u32, row: &forge::ChangeRow, merge: Commit) -> Option<Notice> {
    let task = Decimal::of(row.task);
    let offer = Decimal::of(u64::from(following.offer));
    let commit = forge::commit_text(&merge);
    line(
        following,
        bound,
        &[b"Your work landed: task ", task.as_bytes(), b", `"],
        &row.title,
        (b"", b""),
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
        (b"", b""),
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

fn line(
    following: Following,
    bound: u32,
    before: &[&[u8]],
    text: &[u8],
    (between, detail): (&[u8], &[u8]),
    after: &[&[u8]],
) -> Option<Notice> {
    let before = bytes::concat(before);
    let after = bytes::concat(after);
    let room =
        skein_lib::usize_of(bound).checked_sub(before.len())?.checked_sub(between.len())?.checked_sub(after.len())?;
    let text = forge::text::fit(&bytes::utf8_replaced(text), room, b"");
    let detail = forge::text::fit(&bytes::utf8_replaced(detail), room.checked_sub(text.len())?, b"");
    Some(Notice {
        chat: following.chat,
        subscription: following.subscription,
        class: following.class,
        words: bytes::concat(&[&before, &text, between, &detail, &after]),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn endings_fold_a_hook_tail_to_one_line_for_the_quiet_holding() {
        for (tail, expected) in [
            ("hook refused\u{2028}lint output", "hook refused lint output"),
            ("hook refused\u{2029}lint output", "hook refused lint output"),
            ("hook refused\n錯誤", "hook refused 錯誤"),
            ("hook refused lint output", "hook refused lint output"),
        ] {
            let notice =
                Notice { chat: 12, subscription: 5, class: forge::Class::Wakes, words: tail.as_bytes().into() };
            assert_eq!(single_line(notice).words.as_ref(), expected.as_bytes(), "{tail:?}");
        }
    }
}
