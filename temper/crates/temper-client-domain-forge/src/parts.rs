//! Task and inbox row parts (temper/docs/design/client/forge/parts.md, 3 and 5).
use alloc::boxed::Box;
use jig_client::contract::{self as c, RowPart};
use jig_client_protocol_link as link;
use jig_client_protocol_wire as jig;
pub use link::translate::decode_hold_category;
use skein_lib::{List, Reader, Wall};
use temper_client_protocol_wire::v1::Record;
use temper_client_protocol_wire::{
    self as wire,
    v1::{
        self as w, Attention, ChangePart, ChatPart, GoalPart, MilestoneLiveGoals, MilestoneTotals, NeedPart, WorkPart,
    },
};

#[must_use]
pub const fn asks(kind: u32) -> c::PartAsk {
    c::PartAsk { owner: wire::FORGE, kind, version: wire::CLIENT_VERSION }
}

// A row carries the query's order.
fn value(parts: &List<RowPart>, slot: u32) -> Option<&[u8]> {
    match parts.get(slot)? {
        RowPart::Value(family) => {
            if family.family == wire::FORGE && family.version == wire::CLIENT_VERSION {
                Some(&family.bytes)
            } else {
                None
            }
        }
        RowPart::Nothing | RowPart::Unknown | RowPart::NotServed(_) | RowPart::Failed(_) => None,
    }
}

#[must_use]
pub fn goal(line: &c::TaskLine) -> Option<GoalPart> {
    wire::decode_goal_part(value(&line.parts, 0)?, &wire::v1::CEILINGS)
}

#[must_use]
pub fn chat(line: &c::TaskLine) -> Option<ChatPart> {
    let mut reader = Reader::new(value(&line.parts, 0)?);
    let part = ChatPart::decode(&wire::v1::CEILINGS, &mut reader).ok()?;
    if reader.is_empty() { Some(part) } else { None }
}

#[must_use]
pub fn change(line: &c::TaskLine) -> Option<ChangePart> {
    change_at(line, 0)
}

#[must_use]
pub fn work(line: &c::TaskLine) -> Option<WorkPart> {
    let bytes = value(&line.parts, 0)?;
    if bytes.len() > skein_lib::usize_of(wire::WORK_PART_BYTES) {
        return None;
    }
    let mut reader = Reader::new(bytes);
    let part = WorkPart::decode(&wire::v1::CEILINGS, &mut reader).ok()?;
    if reader.is_empty() { Some(part) } else { None }
}

#[must_use]
pub fn chat_change(line: &c::TaskLine) -> Option<ChangePart> {
    change_at(line, 1)
}

/// The `ChangePart` asked for after `WorkPart` in a work-roots query.
#[must_use]
pub fn work_change(line: &c::TaskLine) -> Option<ChangePart> {
    change_at(line, 1)
}

fn change_at(line: &c::TaskLine, slot: u32) -> Option<ChangePart> {
    wire::decode_change_part(value(&line.parts, slot)?, &wire::v1::CEILINGS)
}

#[must_use]
pub fn need_asks() -> List<c::PartAsk> {
    List::from_boxed(Box::new([asks(wire::NEED_PART)]))
}

#[must_use]
pub fn need(entry: &c::InboxEntry) -> Option<NeedPart> {
    wire::decode_need_part(value(&entry.parts, 0)?, &wire::v1::CEILINGS)
}

/// Provenance for one addressed card when its Inbox row supplies no part.
#[must_use]
pub fn read_need(project: u32, task: u64) -> jig_client::Readable {
    let read = w::Read::Need(w::NeedRead { project, task });
    jig_client::Readable::Family {
        scope: c::Scope::Project(project),
        window: c::Window { rows: 0, after: None },
        record: jig_client::Family {
            family: wire::FORGE,
            version: wire::CLIENT_VERSION,
            bytes: wire::reading(&w::Reading { read }),
        },
    }
}

#[must_use]
pub fn need_answer(page: &jig_client::Readout) -> Option<NeedPart> {
    let jig_client::Readout::Family { family: wire::FORGE, record: Some(record) } = page else { return None };
    wire::decode_need_part(record, &w::CEILINGS)
}

/// A copy chat's person delegate is its card, not work to move on close
/// (temper/docs/design/domain/copies/README.md, 5).
#[must_use]
pub const fn copy_person_delegate(delegate: &c::LiveDelegate) -> bool {
    match delegate.chip.details.details.executor {
        c::Executor::Person(_) => true,
        c::Executor::Agent { .. } | c::Executor::Procedure { .. } | c::Executor::Job { .. } => false,
    }
}

#[derive(Debug)]
pub struct MilestoneRow {
    pub whole: Option<Wall>,
    pub totals: MilestoneTotals,
    pub goals: List<(c::TaskLine, Option<Box<[u8]>>)>,
    pub more: u32,
    pub attention: Option<Attention>,
    pub live_goals: Option<MilestoneLiveGoals>,
    pub waiting_goals: Option<u32>,
}

#[must_use]
pub fn milestone(line: &c::TaskLine, limits: &link::Limits) -> Option<MilestoneRow> {
    let part = wire::decode_milestone_part(value(&line.parts, 0)?, &wire::v1::CEILINGS)?;

    let mut goals = List::with_capacity(part.goals.len());
    let mut more = part.more;
    for goal in part.goals.into_boxed() {
        if let Some(line) = milestone_line(&goal.line, limits) {
            goals.push((line, goal.headline)).expect("same goal count");
        } else {
            more = more.saturating_add(1);
        }
    }
    Some(MilestoneRow {
        whole: match part.whole {
            Some(at) => Some(Wall::from_nanos(at)),
            None => None,
        },
        totals: part.totals,
        goals,
        more,
        attention: part.attention,
        live_goals: part.live_goals,
        waiting_goals: part.waiting_goals,
    })
}

fn milestone_line(bytes: &[u8], limits: &link::Limits) -> Option<c::TaskLine> {
    let mut reader = Reader::new(bytes);
    let row = jig::TaskLine::decode(limits.wire(), &mut reader).ok()?;
    if !reader.is_empty() {
        return None;
    }
    link::translate::queries::line(&row, limits).ok()
}
