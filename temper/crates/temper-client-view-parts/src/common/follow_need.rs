//! The shared question of a follow's owner ask (temper/docs/design/client/forge/README.md, 4.2).
use crate::words::{Word, Words};
use alloc::boxed::Box;
use skein_lib::bytes::hex_digit;
use skein_ui::phrases::Hole;
use temper_client_domain::forge::approvals::FollowNeed;

#[must_use]
pub fn question(row: &FollowNeed, w: &Words) -> Box<[u8]> {
    let whole = commit(row);
    let short = whole.get(..12).expect("a 32-byte commit has 64 hex digits");
    w.say(Word::FollowNeedQuestion, &[Hole::Name(short.into())])
}

/// The `after` value as `temper ctl follow` takes it.
#[must_use]
pub fn commit(row: &FollowNeed) -> [u8; 64] {
    let mut digits = [0; 64];
    for (pair, byte) in digits.as_chunks_mut::<2>().0.iter_mut().zip(&row.after) {
        let [high, low] = pair;
        *high = hex_digit(byte >> 4);
        *low = hex_digit(*byte);
    }
    digits
}
