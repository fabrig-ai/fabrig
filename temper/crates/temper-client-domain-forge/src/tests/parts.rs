//! Task and inbox row parts (temper/docs/design/client/forge/parts.md, 3 and 5).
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
    for (attention, step) in [(Some(reds()), Some(w::ChangeStep::Resolving)), (None, None)] {
        let part = w::ChangePart { attention, goal_branch_landing: None, recipe: None, step, doing: None };
        let bytes = part.encode(&w::CEILINGS).expect("change part");
        assert_eq!(parts::change(&row(Some(row_part(bytes)))), Some(part));
    }
}

#[test]
fn a_change_part_refuses_other_envelopes_and_bad_payloads() {
    let part =
        w::ChangePart { attention: Some(reds()), goal_branch_landing: None, recipe: None, step: None, doing: None };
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

fn work_record() -> w::WorkPart {
    const WAITING_DELEGATES: u32 = 3;
    w::WorkPart {
        source_chat: Some(b"Opening words".as_slice().into()),
        attention: Some(reds()),
        reds_owed: OWED,
        closing: w::GoalClosing::Closing,
        live_tasks: Some(w::MilestoneLiveGoals::Waiting),
        waiting_tasks: WAITING_DELEGATES,
    }
}

#[test]
fn a_work_part_reads_all_its_folded_facts() {
    let part = work_record();
    let bytes = part.encode(&w::CEILINGS).expect("work part");
    assert_eq!(parts::work(&row(Some(row_part(bytes)))), Some(part));
}

#[test]
fn a_work_part_refuses_other_envelopes_and_partial_values() {
    let encoded = work_record().encode(&w::CEILINGS).expect("work part");
    let (_, truncated) = encoded.split_last().expect("complete part");
    for value in [
        c::RowPart::Nothing,
        row_part(truncated.into()),
        row_part(bytes::concat(&[&encoded, &[0]])),
        c::RowPart::Value(Family { family: UNRELATED_FAMILY, version: wire::CLIENT_VERSION, bytes: encoded.clone() }),
        c::RowPart::Value(Family { family: wire::FORGE, version: UNRELATED_VERSION, bytes: encoded }),
    ] {
        assert_eq!(parts::work(&row(Some(value))), None);
    }
}

fn need_record() -> w::NeedPart {
    w::NeedPart {
        requester: Some(w::ChangeFrom { task: chat::TASK, title: b"Read the report".as_slice().into() }),
        milestone: None,
        goal: None,
        path: List::with_capacity(0),
        card: None,
    }
}

fn need_entry(parts: Box<[c::RowPart]>) -> c::InboxEntry {
    const QUESTION: u64 = 7;
    let line = chat::line();
    let object = c::InboxObject::Question { message: QUESTION };
    c::InboxEntry {
        reply: None,
        task: c::TaskLink::Live(line.chip),
        project: Some(line.project),
        object,
        activity: None,
        at: None,
        bound: None,
        unread: None,
        cursor: c::InboxCursor::Inbox { task: chat::TASK, object, at: None },
        projects: List::with_capacity(0),
        card: None,
        parts: List::from_boxed(parts),
    }
}

#[test]
fn need_reads_the_first_forge_value_at_its_version() {
    let part = need_record();
    let value = row_part(part.encode(&w::CEILINGS).expect("need part"));
    let entry = need_entry(Box::new([value, c::RowPart::Nothing]));
    assert_eq!(parts::need(&entry), Some(part));
}

#[test]
fn need_ignores_unavailable_parts_and_invalid_forge_values() {
    let valid = need_record().encode(&w::CEILINGS).expect("need part");
    let value = row_part(valid.clone());
    for parts in [
        Box::<[c::RowPart]>::from([]),
        Box::new([c::RowPart::Nothing, value]),
        Box::new([c::RowPart::Unknown]),
        Box::new([c::RowPart::NotServed(c::NotServed { owner: c::Owner::Family(wire::FORGE) })]),
        Box::new([c::RowPart::Failed(c::PartFailure::Unreadable)]),
        Box::new([row_part(Box::new([]))]),
        Box::new([row_part(bytes::concat(&[&valid, &[0]]))]),
        Box::new([c::RowPart::Value(Family {
            family: UNRELATED_FAMILY,
            version: wire::CLIENT_VERSION,
            bytes: valid.clone(),
        })]),
        Box::new([c::RowPart::Value(Family { family: wire::FORGE, version: UNRELATED_VERSION, bytes: valid })]),
    ] {
        assert_eq!(parts::need(&need_entry(parts)), None);
    }
}

#[test]
fn a_goal_part_passes_through_its_optional_attention() {
    for attention in [Some(reds()), None] {
        let part = w::GoalPart {
            report: None,
            milestone: None,
            own_branch: false,
            attention: attention.clone(),
            closing: w::GoalClosing::None,
            reds_owed: 0,
            live_tasks: None,
        };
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
        live_goals: None,
        waiting_goals: None,
    }
    .encode(&w::CEILINGS)
    .expect("milestone part")
}

#[test]
fn a_milestone_part_passes_through_its_optional_attention() {
    let client = limits().client;
    let link = jig_client_protocol_link::Limits::new(client.domain, client.exchanges).expect("link limits");
    let empty = milestone(None);
    let (legacy, _) = empty.split_last_chunk::<3>().expect("oldest format omits attention, live and waiting markers");
    for (encoded, attention) in [(milestone(Some(reds())), Some(reds())), (empty.clone(), None), (legacy.into(), None)]
    {
        let decoded = parts::milestone(&row(Some(row_part(encoded))), &link).expect("decoded milestone part");
        assert_eq!(decoded.attention, attention);
    }
}
