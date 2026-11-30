//! What needs attention, in words (temper/docs/design/client/forge/parts.md, 5).
use crate::words::{TimeForm, Times, Word, Words};
use alloc::boxed::Box;
use skein_lib::{Decimal, Wall};
use skein_ui::phrases::Hole;
use temper_client_domain::{
    forge::{change, words::ChangeWord},
    parts::decode_hold_category,
};
use temper_client_protocol_wire::v1 as w;

/// Word a decoded attention fact and track any clock or span it draws.
/// An undecodable jig hold category has no line.
#[must_use]
pub fn reason(attention: &w::Attention, words: &Words, times: &mut Times) -> Option<Box<[u8]>> {
    Some(match attention {
        w::Attention::Held(value) => {
            let category = decode_hold_category(&value.hold)?;
            held(value.since, crate::cards::hold_phrase(value.task, &category, words), words, times)
        }
        w::Attention::ForgeHeld(value) => {
            let (word, holes) = change::hold_cause(&value.hold);
            held(value.since, crate::common::change::say(words, word, &holes), words, times)
        }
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
        w::Attention::Reds(value) if value.owed == 1 => words.say(Word::AttentionOneRed, &[]),
        w::Attention::Reds(value) => {
            let count = match crate::common::home::number_word(value.owed) {
                Some(number) => words.say(number, &[]),
                None => Decimal::of(u64::from(value.owed)).as_bytes().into(),
            };
            words.say(Word::AttentionReds, &[Hole::Name(count)])
        }
    })
}

fn held(since: u64, cause: Box<[u8]>, words: &Words, times: &mut Times) -> Box<[u8]> {
    let span = times.say(words, TimeForm::Span, Wall::from_nanos(since));
    words.say(Word::AttentionHeld, &[Hole::Name(span), Hole::Name(cause)])
}

#[cfg(test)]
mod tests;
