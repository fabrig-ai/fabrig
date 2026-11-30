//! Attention carried by task row parts (temper/docs/design/client/forge/parts.md, 3 and 5).
use super::fixtures::{chat, limits, row_part};
use crate::parts;
use jig_client::{Family, contract as c};
use skein_lib::{List, bytes};
use temper_client_protocol_wire::{self as wire, v1 as w, v1::Record as _};

const OWED: u32 = 2; // Two distinct reds owed by this piece.
const UNRELATED_FAMILY: u16 = wire::FORGE + 1;
const UNRELATED_VERSION: u32 = wire::CLIENT_VERSION + 1;

fn row(part: Option<c::RowPart>) -> c::TaskLine {
    let mut line = chat::line();
    if let Some(part) = part {
        line.parts = List::from_boxed(Box::new([part]));
    }
    line
}

fn reds() -> w::Attention {
    w::Attention::Reds(w::AttentionReds { owed: OWED })
}

#[test]
fn change_asks_name_the_kind_at_the_forge_version() {
    assert_eq!(
        parts::asks(wire::CHANGE_PART),
        c::PartAsk { owner: wire::FORGE, kind: wire::CHANGE_PART, version: wire::CLIENT_VERSION }
    );
}

#[test]
fn a_change_part_keeps_attention_and_explicit_absence() {
    for attention in [Some(reds()), None] {
        let part = w::ChangePart { attention };
        let bytes = part.encode(&w::CEILINGS).expect("change part");
        assert_eq!(parts::change(&row(Some(row_part(bytes)))), Some(part));
    }
}

#[test]
fn a_change_part_refuses_other_envelopes_and_bad_payloads() {
    let part = w::ChangePart { attention: Some(reds()) };
    let encoded = part.encode(&w::CEILINGS).expect("change part");
    for part in [
        None,
        Some(c::RowPart::Unknown),
        Some(c::RowPart::Failed(c::PartFailure::Unreadable)),
        Some(c::RowPart::NotServed(c::NotServed { owner: c::Owner::Family(wire::FORGE) })),
        Some(row_part(Box::new([]))),
        Some(row_part(bytes::concat(&[&encoded, &[0]]))),
        Some(c::RowPart::Value(Family {
            family: UNRELATED_FAMILY,
            version: wire::CLIENT_VERSION,
            bytes: encoded.clone(),
        })),
        Some(c::RowPart::Value(Family { family: wire::FORGE, version: UNRELATED_VERSION, bytes: encoded })),
    ] {
        assert_eq!(parts::change(&row(part)), None);
    }
}

#[test]
fn a_goal_part_passes_through_its_optional_attention() {
    for attention in [Some(reds()), None] {
        let part = w::GoalPart { report: None, milestone: None, own_branch: false, attention: attention.clone() };
        let bytes = part.encode(&w::CEILINGS).expect("goal part");
        let decoded = parts::goal(&row(Some(row_part(bytes)))).expect("decoded goal part");
        assert_eq!(decoded.attention, attention);
    }
}

fn milestone(attention: Option<w::Attention>) -> Box<[u8]> {
    w::MilestonePart {
        whole: None,
        totals: w::MilestoneTotals {
            task: chat::TASK,
            done: 0,
            failed: 0,
            closed: 0,
            live: 0,
            ended: None,
            last_landing: None,
            spent: 0,
            reds: 0,
        },
        goals: List::with_capacity(0),
        more: 0,
        attention,
    }
    .encode(&w::CEILINGS)
    .expect("milestone part")
}

#[test]
fn a_milestone_part_passes_through_its_optional_attention() {
    let client = limits().client;
    let link = jig_client_protocol_link::Limits::new(client.domain, client.exchanges).expect("link limits");
    let empty = milestone(None);
    let (_, legacy) = empty.split_last().expect("old format omits the attention marker");
    for (encoded, attention) in [(milestone(Some(reds())), Some(reds())), (empty.clone(), None), (legacy.into(), None)]
    {
        let decoded = parts::milestone(&row(Some(row_part(encoded))), &link).expect("decoded milestone part");
        assert_eq!(decoded.attention, attention);
    }
}
