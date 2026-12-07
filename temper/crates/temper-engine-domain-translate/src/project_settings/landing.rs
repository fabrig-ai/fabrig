//! Cross-domain landing judgements (temper/docs/design/domain/landing-settings.md, 1.1, 1.4 and 1.5).
use alloc::boxed::Box;
use skein_lib::{Decimal, List};

/// Refuse turn-based landing when the deployment lacks the preparation job or its room.
#[must_use]
pub fn turn_refusal(
    has_prepare: bool,
    prepare_capacity: (u32, u32),
    turn_capacity: Option<&'static [u8]>,
) -> Option<Box<[u8]>> {
    if !has_prepare {
        return Some(words(&[b"by: turn needs prepare job kind 1"]));
    }
    let (spec, result) = prepare_capacity;
    for (field, has, needs) in
        [(b"tasks.spec_bytes".as_slice(), spec, 16_384), (b"tasks.result_bytes".as_slice(), result, 4_096)]
    {
        if has < needs {
            let has = Decimal::of(u64::from(has));
            let needs = Decimal::of(u64::from(needs));
            return Some(words(&[
                field,
                b": ",
                has.as_bytes(),
                b" bytes; by: turn prepare job kind 1 needs ",
                needs.as_bytes(),
            ]));
        }
    }
    if let Some(why) = turn_capacity {
        return Some(why.into());
    }
    None
}

fn words(parts: &[&[u8]]) -> Box<[u8]> {
    let mut out = List::uncapped();
    for part in parts {
        for &byte in *part {
            out.push(byte).expect("bounded landing refusal");
        }
    }
    out.into_boxed()
}
