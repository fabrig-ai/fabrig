//! Whole turns in activity JSON.
use super::{Cut, Limits, read_turns::ThinkingRoom, turn_window::Window};
use crate::jig::{
    call::{Call, number},
    render::Parts,
};
use alloc::boxed::Box;
use jig_client::contract as c;
use skein_json::writer::{Encoder, Limits as JsonLimits};

// Settle the ordinary page's rows, continuations and text cuts before
// admitting any thinking in the dedicated task activity JSON path.
pub(super) fn json_page(
    page: &c::ActivityPage,
    call: &Call,
    limits: &Limits,
    parts: &dyn Parts,
    bounds: JsonLimits,
) -> Option<Box<[u8]>> {
    let mut budget = page_budget(call, limits, Some(ThinkingRoom::empty()));
    let mut measure = Encoder::measure(&bounds);
    encode_page(page, call, limits, parts, &mut measure, &mut budget);
    let ordinary = measure.measured().ok()?;
    let spare = bounds.length.checked_sub(ordinary).expect("ordinary page fits");
    let mut size = ordinary;
    let mut thinking_room = None;
    if let Some(window) = budget.turn
        && let Some(thinking) = window.thinking()
        && thinking.seen
        && budget.room > 0
        && spare > ThinkingRoom::OVERHEAD
    {
        let room = ThinkingRoom { seen: false, text: budget.room, encoded: spare };
        let mut budget = page_budget(call, limits, Some(room));
        let mut measure = Encoder::measure(&bounds);
        encode_page(page, call, limits, parts, &mut measure, &mut budget);
        size = measure.measured().expect("thinking spends only spare encoded room");
        thinking_room = Some(room);
    }
    let mut out = Encoder::write(size, &bounds);
    encode_page(page, call, limits, parts, &mut out, &mut page_budget(call, limits, thinking_room));
    Some(out.finish())
}

fn page_budget(call: &Call, limits: &Limits, thinking: Option<ThinkingRoom>) -> Cut {
    Cut { turn: Some(page_window(call, limits, thinking)), ..Cut::limited(limits.text) }
}

pub(super) fn page_window(call: &Call, limits: &Limits, thinking: Option<ThinkingRoom>) -> Window {
    let task = number(call, 0).expect("activity task");
    Window::new(call, task, c::TurnName { attempt: 0, number: 0 }, limits.part).with_thinking(thinking)
}

pub(super) fn encode_activity(
    value: &jig_client::contract::DecodedActivityLine,
    parts: &dyn Parts,
    out: &mut Encoder,
    budget: &mut Cut,
) {
    encode_activity_owner(&value.source, value.decoded.as_ref(), parts, out, budget);
}

pub(super) fn encode_activity_line(
    value: &jig_client::contract::DecodedActivityLine,
    parts: &dyn Parts,
    out: &mut Encoder,
    budget: &mut Cut,
) {
    out.object_start();
    out.key(b"position");
    out.unsigned(value.source.position);
    out.key(b"at");
    out.unsigned(value.source.at.as_nanos());
    out.key(b"event");
    encode_activity(value, parts, out, budget);
    out.object_end();
}

pub(super) fn encode_page(
    value: &c::ActivityPage,
    call: &Call,
    limits: &Limits,
    parts: &dyn Parts,
    out: &mut Encoder,
    budget: &mut Cut,
) {
    let read_on = super::super::activity::read_on(value, call, limits.rows, parts);
    let rows = super::super::lists::activity_limit(call, limits.rows);
    out.object_start();
    out.key(b"cut");
    out.boolean(value.cut);
    out.key(b"rows");
    out.array_start();
    let first = value.rows.len().saturating_sub(rows);
    for item_1 in value.rows.as_slice().iter().skip(usize::try_from(first).expect("rows fit")) {
        encode_activity_line(item_1, parts, out, budget);
    }
    out.array_end();
    out.key(b"before");
    match &value.before {
        Some(item_2) => {
            super::encode_cursor(item_2, out, budget);
        }
        None => out.null(),
    }
    out.key(b"after");
    match &value.after {
        Some(item_3) => {
            super::encode_cursor(item_3, out, budget);
        }
        None => out.null(),
    }
    out.key(b"read_on");
    match read_on.as_deref() {
        Some(call) => out.string(call),
        None => out.null(),
    }
    out.object_end();
}

pub(super) fn encode_archived_turn(
    value: &jig_client::contract::ArchivedTurn,
    parts: &dyn Parts,
    out: &mut Encoder,
    budget: &mut Cut,
) {
    out.object_start();
    out.key(b"task");
    out.unsigned(value.task);
    out.key(b"name");
    super::encode_turn_name(&value.name, out, budget);
    out.key(b"cumulative");
    out.unsigned(value.cumulative);
    out.key(b"read");
    match &value.read {
        Some(item_1) => {
            out.unsigned(*(item_1));
        }
        None => out.null(),
    }
    out.key(b"at");
    out.unsigned(value.at.as_nanos());
    out.key(b"turn");
    if let Some(window) = &mut budget.turn {
        window.reset(value.name);
    }
    super::encode_turn_read(&value.turn, parts, out, budget);
    out.object_end();
}

fn encode_activity_owner(
    source: &jig_client::contract::ActivityLine,
    decoded: Option<&jig_client::contract::ArchivedTurn>,
    parts: &dyn Parts,
    out: &mut Encoder,
    budget: &mut Cut,
) {
    out.object_start();
    out.key(b"owner");
    out.object_start();
    out.key(b"source");
    super::encode_owner_activity_line(source, out, budget);
    out.key(b"decoded");
    match decoded {
        Some(item_1) => {
            encode_archived_turn(item_1, parts, out, budget);
        }
        None => out.null(),
    }
    out.object_end();
    out.object_end();
}
