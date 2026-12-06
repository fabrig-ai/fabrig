//! Client history records (temper/docs/design/domain/landing-history.md, 2 and 5.1).
use super::{maps, w};
use alloc::boxed::Box;
use skein_codec::Reason;
use temper_client_protocol_wire::v1::Record;
use temper_engine_domain_forge::history as d;

// Priority is a signed value carried as its unsigned bits.
#[expect(clippy::trivially_copy_pass_by_ref, reason = "the converter signature borrows the domain value")]
pub(crate) fn priority_to_record(value: &i32) -> u32 {
    u32::from_be_bytes(value.to_be_bytes())
}

pub(crate) fn history_cursor_to_domain(value: [u8; 17]) -> Result<d::Cursor, Reason> {
    d::Cursor::decode(&value).ok_or(Reason::Malformed)
}

pub(crate) fn history_cursor_to_record(value: &d::Cursor) -> [u8; 17] {
    value.encode().as_ref().try_into().expect("17-byte cursor")
}

/// The client history has no .temper/ leave tag. Name the repair without
/// claiming a gate was involved (domain/forge/temper-dir.md, 6 and 8).
pub(crate) fn history_departure_to_record(value: &d::Departure) -> w::HistoryDeparture {
    match value {
        d::Departure::Landing(leave) => match landing_leave(*leave) {
            Some(cause) => w::HistoryDeparture::Landing(w::HistoryLandingDeparture { cause }),
            None => w::HistoryDeparture::Repair,
        },
        d::Departure::Unready => w::HistoryDeparture::Unready,
        d::Departure::Conflict => w::HistoryDeparture::Conflict,
        d::Departure::Repair => w::HistoryDeparture::Repair,
        d::Departure::Ejected => w::HistoryDeparture::Ejected,
    }
}

fn landing_leave(leave: temper_engine_domain_forge::LandingLeave) -> Option<w::HistoryLeave> {
    use temper_engine_domain_forge::LandingLeave as Leave;
    Some(match leave {
        Leave::Conflict => w::HistoryLeave::Conflict,
        Leave::HeadMoved { head } => w::HistoryLeave::HeadMoved(w::HistoryCommit { commit: head }),
        Leave::Cancelled => w::HistoryLeave::Cancelled,
        Leave::Held => w::HistoryLeave::Held,
        Leave::Refused { gate } => w::HistoryLeave::Refused(w::HistoryGateRefused { gate }),
        Leave::Failed { gate, run } => w::HistoryLeave::Failed(w::HistoryGateFailed { gate, run }),
        Leave::EarlierConflict => w::HistoryLeave::EarlierConflict,
        Leave::Unit { change } => w::HistoryLeave::Unit(w::HistoryLeftChange { change }),
        Leave::Dependency { change } => w::HistoryLeave::Dependency(w::HistoryLeftChange { change }),
        Leave::Blamed { gate, run, red, green } => w::HistoryLeave::Blamed(w::HistoryBlamed { gate, run, red, green }),
        Leave::TemperDir { .. } => return None,
    })
}

pub(super) fn query(value: w::HistoryRead) -> Option<d::Query> {
    let query = maps::history_read_to_domain(value).ok()?;
    if let Some(cursor) = query.after
        && cursor.mode != query.of.mode()
    {
        return None;
    }
    Some(query)
}

pub(super) fn answer(value: d::Reply, limits: &w::Limits) -> Option<Box<[u8]>> {
    if let d::Reply::Page { events, .. } = &value
        && events.len() > skein_lib::usize_of(limits.history_page_events)
    {
        return None;
    }
    let result = maps::history_reply_to_record(&value).ok()?;
    (w::HistoryAnswer { result }).encode(limits).ok()
}
