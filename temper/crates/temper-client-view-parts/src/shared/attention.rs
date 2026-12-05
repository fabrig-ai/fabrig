//! What needs attention, in words (temper/docs/design/client/forge/parts.md, 5).
use crate::words::{TimeForm, Times, Word, Words};
use alloc::boxed::Box;
use jig_client::contract::Budgets;
use skein_lib::{Decimal, Wall, Writer, bytes};
use skein_ui::phrases::Hole;
use temper_client_domain::{
    forge::{change, words::ChangeWord},
    pages::attention::{Attention, Waits},
    parts::decode_hold_category,
};
use temper_client_protocol_wire::v1 as w;

/// The compact attention figure on a Home Progress piece (client/pages/home.md, 1.1).
#[must_use]
pub const fn word(attention: &Attention) -> Word {
    match attention {
        Attention::Part(w::Attention::Held(_) | w::Attention::ForgeHeld(_)) => Word::HomeHeld,
        Attention::Part(w::Attention::Failed(_)) => Word::GoalFailed,
        Attention::Part(
            w::Attention::Repairing(_)
            | w::Attention::CloseRepairing(_)
            | w::Attention::HeldRepairing(_)
            | w::Attention::ForgeHeldRepairing(_),
        ) => Word::HomeProgressRepairing,
        Attention::Waits(_) => Word::GoalWaitsYou,
        Attention::Part(w::Attention::Reds(_)) => Word::HomeProgressRedsOwed,
    }
}

/// Word a decoded attention fact and track any clock or span it draws.
/// An undecodable jig hold category has no line.
#[must_use]
pub fn reason(attention: &Attention, words: &Words, times: &mut Times, budgets: Budgets) -> Option<Box<[u8]>> {
    match attention {
        Attention::Part(part) => part_reason(part, words, times, budgets),
        Attention::Waits(waits) => Some(waits_reason(waits, words)),
    }
}

fn part_reason(attention: &w::Attention, words: &Words, times: &mut Times, budgets: Budgets) -> Option<Box<[u8]>> {
    Some(match attention {
        w::Attention::Held(value) => {
            let category = decode_hold_category(&value.hold)?;
            if crate::cards::hides_hold_reason(&category, budgets) {
                let span = times.say(words, TimeForm::Span, Wall::from_nanos(value.since));
                return Some(words.say(Word::AttentionHeldOnly, &[Hole::Name(span)]));
            }
            held(value.since, crate::cards::hold_phrase(value.task, &category, words, budgets), words, times)
        }
        w::Attention::ForgeHeld(value) => held(value.since, forge_hold_reason(&value.hold, words), words, times),
        w::Attention::HeldRepairing(value) => {
            let category = decode_hold_category(&value.hold)?;
            if crate::cards::hides_hold_reason(&category, budgets) {
                words.say(Word::HomeProgressRepairing, &[])
            } else {
                crate::cards::hold_phrase(value.task, &category, words, budgets)
            }
        }
        w::Attention::ForgeHeldRepairing(value) => forge_hold_reason(&value.hold, words),
        w::Attention::Failed(value) => match value.at {
            Some(at) => {
                let clock = times.say(words, TimeForm::Clock, Wall::from_nanos(at));
                words.say(Word::AttentionFailedAt, &[Hole::Name(clock)])
            }
            None => words.say(Word::AttentionFailed, &[]),
        },
        w::Attention::Repairing(value) => {
            let (word, holes) = change::repair(&value.why);
            // Row attention uses the updated-head words for CI as well.
            let word = if value.why == w::Reason::Ci { ChangeWord::RepairUpdatedHead } else { word };
            crate::common::change::say(words, word, &holes)
        }
        w::Attention::CloseRepairing(value) => close_reason(value, words),
        w::Attention::Reds(value) if value.owed == 1 => words.say(Word::AttentionOneRed, &[]),
        w::Attention::Reds(value) => words.say(Word::AttentionReds, &[Hole::Name(count(value.owed, words))]),
    })
}

fn forge_hold_reason(hold: &w::Hold, words: &Words) -> Box<[u8]> {
    let (word, holes) = change::hold_cause(hold);
    crate::common::change::say(words, word, &holes)
}

fn close_reason(close: &w::AttentionClose, words: &Words) -> Box<[u8]> {
    let Some(refusal) = &close.refusal else {
        return words.say(Word::AttentionCloseAgain, &[]);
    };
    if refusal.names.is_empty() && refusal.more == 0 {
        return words.say(Word::AttentionCloseRefused, &[]);
    }
    // The writer already fits the line. Guard the rendering boundary as well,
    // without cutting a name or losing count if a different layout sends more.
    let framing = words.say(Word::AttentionCloseNames, &[Hole::Name(Box::new([]))]);
    let room = 256_usize.saturating_sub(framing.len());
    let mut length = 0_usize;
    let mut kept = (0, 0, refusal.more.saturating_add(u64::from(refusal.names.len())));
    for (index, name) in refusal.names.iter().enumerate() {
        length = length.saturating_add(name.len()).saturating_add(if index == 0 { 0 } else { 2 });
        if length > room {
            break;
        }
        let count = index.saturating_add(1);
        let more =
            refusal.more.saturating_add(skein_lib::len_u64(refusal.names.as_slice().len().saturating_sub(count)));
        let tail = if more == 0 { 0 } else { b" and  more".len().saturating_add(Decimal::of(more).as_bytes().len()) };
        if length.saturating_add(tail) <= room {
            kept = (count, length.saturating_add(tail), more);
        }
    }
    let (count, length, more) = kept;
    let number = Decimal::of(more);
    let detail = if count == 0 {
        bytes::concat(&[number.as_bytes(), b" more"])
    } else {
        let mut detail = Writer::new(length);
        for (index, name) in refusal.names.iter().take(count).enumerate() {
            if index != 0 {
                detail.put(b", ").expect("fitted names");
            }
            detail.put(name).expect("fitted names");
        }
        if more != 0 {
            detail.put(b" and ").expect("fitted suffix");
            detail.put(number.as_bytes()).expect("fitted suffix");
            detail.put(b" more").expect("fitted suffix");
        }
        detail.finish()
    };
    words.say(Word::AttentionCloseNames, &[Hole::Name(detail)])
}

fn waits_reason(waits: &Waits, words: &Words) -> Box<[u8]> {
    match (waits.needs, waits.questions) {
        (1, true) => words.say(Word::AttentionWaitsOneQuestion, &[]),
        (1, false) => words.say(Word::AttentionWaitsOneNeed, &[]),
        (needs, true) => words.say(Word::AttentionWaitsQuestions, &[Hole::Name(inline_count(needs, words))]),
        (needs, false) => words.say(Word::AttentionWaitsNeeds, &[Hole::Name(inline_count(needs, words))]),
    }
}

fn inline_count(needs: u32, words: &Words) -> Box<[u8]> {
    let mut number = count(needs, words);
    number.make_ascii_lowercase();
    number
}

fn count(count: u32, words: &Words) -> Box<[u8]> {
    match crate::common::home::number_word(count) {
        Some(number) => words.say(number, &[]),
        None => Decimal::of(u64::from(count)).as_bytes().into(),
    }
}

fn held(since: u64, cause: Box<[u8]>, words: &Words, times: &mut Times) -> Box<[u8]> {
    let span = times.say(words, TimeForm::Span, Wall::from_nanos(since));
    words.say(Word::AttentionHeld, &[Hole::Name(span), Hole::Name(cause)])
}

#[cfg(test)]
mod tests;
