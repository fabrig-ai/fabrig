//! Change row parts and their defaulted tails (temper/docs/design/client/forge/parts.md, 3).

use crate::{
    decode_change_part,
    v1::{self, Record},
};
use alloc::boxed::Box;
use skein_lib::{List, Rng, Writer};

#[test]
fn change_parts_round_trip_with_each_defaulted_tail() {
    const CASES: u32 = 256;
    let mut rng = Rng::new(0xdc4a_6210);
    let limits = &v1::CEILINGS;
    for _ in 0..CASES {
        let mut part = drawn_part(&mut rng, limits);
        let encoded = part.encode(limits).expect("encode drawn change part");
        assert_eq!(decode_change_part(&encoded, limits), Some(part.clone()));

        // The last field of each earlier layout is followed only by absent
        // option tags when the current encoder lays it out.
        part.doing = None;
        earlier(&part, 1, limits);
        part.step = None;
        earlier(&part, 2, limits);
        part.recipe = None;
        earlier(&part, 3, limits);
        part.goal_branch_landing = None;
        earlier(&part, 4, limits);
    }
}

fn earlier(part: &v1::ChangePart, omitted_tags: usize, limits: &v1::Limits) {
    let encoded = part.encode(limits).expect("encode change part without those fields");
    let end = encoded.len().checked_sub(omitted_tags).unwrap();
    let prior = encoded.get(..end).unwrap();
    assert_eq!(decode_change_part(prior, limits).as_ref(), Some(part));
}

fn drawn_part(rng: &mut Rng, limits: &v1::Limits) -> v1::ChangePart {
    v1::ChangePart {
        attention: drawn_attention(rng, limits),
        goal_branch_landing: if rng.below(2) == 1 {
            Some(v1::GoalBranchLanding { goal: rng.next_u64(), at: rng.next_u64() })
        } else {
            None
        },
        recipe: optional_text(rng, limits.change_part_recipe_some),
        step: match rng.below(5) {
            0 => Some(v1::ChangeStep::Building),
            1 => Some(v1::ChangeStep::Repairing),
            2 => Some(v1::ChangeStep::Resolving),
            3 => Some(v1::ChangeStep::Reviewing),
            _ => None,
        },
        doing: optional_text(rng, limits.change_part_doing_some),
    }
}

fn drawn_attention(rng: &mut Rng, limits: &v1::Limits) -> Option<v1::Attention> {
    use v1::Attention::{CloseRepairing, Failed, ForgeHeld, ForgeHeldRepairing, Held, HeldRepairing, Reds, Repairing};
    match rng.below(9) {
        0 => Some(Held(held(rng, limits))),
        1 => Some(HeldRepairing(held(rng, limits))),
        2 => Some(ForgeHeld(forge_held(rng, limits))),
        3 => Some(ForgeHeldRepairing(forge_held(rng, limits))),
        4 => Some(Failed(v1::AttentionFailed { at: (rng.below(2) == 1).then_some(rng.next_u64()) })),
        5 => Some(Repairing(v1::AttentionRepairing { why: drawn_reason(rng) })),
        6 => Some(Reds(v1::AttentionReds { owed: u32::try_from(rng.between(0, u64::from(u32::MAX))).unwrap() })),
        7 => Some(CloseRepairing(Box::new(v1::AttentionClose { refusal: close_refusal(rng, limits) }))),
        _ => None,
    }
}

fn drawn_reason(rng: &mut Rng) -> v1::Reason {
    match rng.below(5) {
        0 => v1::Reason::Ci,
        1 => v1::Reason::Gate(v1::GateReason { gate: rng.next_u64() }),
        2 => v1::Reason::Semantic,
        3 => v1::Reason::Review,
        _ => v1::Reason::Landing(v1::GateReason { gate: rng.next_u64() }),
    }
}

fn close_refusal(rng: &mut Rng, limits: &v1::Limits) -> Option<v1::CloseFailures> {
    if rng.below(2) == 0 {
        return None;
    }
    let count = u32::try_from(rng.between(0, u64::from(limits.close_failures_names))).unwrap();
    let mut names = List::with_capacity(count);
    for _ in 0..count {
        names.push(text(rng, limits.close_failures_names_item)).unwrap();
    }
    Some(v1::CloseFailures { names, more: rng.next_u64() })
}

fn held(rng: &mut Rng, limits: &v1::Limits) -> v1::AttentionHeld {
    v1::AttentionHeld {
        task: rng.next_u64(),
        since: rng.next_u64(),
        hold: drawn_bytes(rng, limits.attention_held_hold),
    }
}

fn forge_held(rng: &mut Rng, limits: &v1::Limits) -> v1::AttentionForgeHeld {
    use v1::Hold::{
        Authority, CloseRefused, Closed, Copy, Failed, Flake, GoalBase, Missing, Moved, NoTest, Questions, RedStands,
        Rejected, Repairs, Resolutions, Retargeted, Runner, Stalled, Updates,
    };
    const WITHOUT_AUTHORITY: &[v1::Hold] = &[
        Stalled,
        Repairs,
        Resolutions,
        Updates,
        Moved,
        Missing,
        Closed,
        Retargeted,
        Failed,
        Rejected,
        Questions,
        Flake,
        NoTest,
        Runner,
        RedStands,
        CloseRefused,
        Copy,
        GoalBase,
    ];
    let draw = usize::try_from(rng.between(0, WITHOUT_AUTHORITY.len().try_into().unwrap())).unwrap();
    let hold = match WITHOUT_AUTHORITY.get(draw) {
        Some(hold) => hold.clone(),
        None => Authority(v1::AuthorityHold { reason: drawn_bytes(rng, limits.authority_hold_reason) }),
    };
    v1::AttentionForgeHeld { since: rng.next_u64(), hold }
}

fn drawn_bytes(rng: &mut Rng, max: u32) -> Box<[u8]> {
    let len = usize::try_from(rng.between(0, u64::from(max))).unwrap();
    let mut bytes = skein_lib::bytes::zeroed(len);
    for byte in &mut bytes {
        *byte = u8::try_from(rng.between(0, u64::from(u8::MAX))).unwrap();
    }
    bytes
}

fn optional_text(rng: &mut Rng, max: u32) -> Option<Box<[u8]>> {
    if rng.below(2) == 1 { Some(text(rng, max)) } else { None }
}

fn text(rng: &mut Rng, max: u32) -> Box<[u8]> {
    let len = usize::try_from(rng.between(0, u64::from(max))).unwrap();
    let mut out = Writer::new(len);
    for _ in 0..len {
        if out.room() == 0 {
            break;
        }
        let letter = drawn_char(rng, out.room());
        out.put(letter.encode_utf8(&mut [0; 4]).as_bytes()).unwrap();
    }
    out.finish()
}

fn drawn_char(rng: &mut Rng, room: usize) -> char {
    const UTF8_MAX: usize = 4;
    let width = rng.between(1, room.min(UTF8_MAX).try_into().unwrap());
    let point = match width {
        1 => rng.between(0, 0x7f),
        2 => rng.between(0x80, 0x07ff),
        3 => rng.between(0x0800, 0xffff),
        _ => rng.between(0x1_0000, 0x10_ffff),
    };
    // Surrogates in the three-byte range are not scalar values.
    char::from_u32(u32::try_from(point).unwrap()).unwrap_or('a')
}
