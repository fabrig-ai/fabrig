//! The Work page's history read (temper/docs/design/domain/landing-history.md, 5.4).
use alloc::boxed::Box;
use temper_client_protocol_wire::{
    self as wire,
    v1::{self as w, Record},
};

/// Encode a forge-family `Reading` for one change, newest recorded wall first.
#[must_use]
pub fn change_wall_read(project: u32, task: u64, cursor: Option<[u8; 17]>) -> Option<Box<[u8]>> {
    let read = w::HistoryRead {
        project,
        of: w::HistoryOf::ChangeWall(w::HistoryTask { task }),
        since: None,
        until: None,
        after: cursor,
    };
    (w::Reading { read: w::Read::History(read) }).encode(&w::CEILINGS).ok()
}

/// Decode a complete forge-family history answer, including Gone and Busy.
#[must_use]
pub fn decode(record: &[u8]) -> Option<w::HistoryReply> {
    Some(wire::decode_history_answer(record, &w::CEILINGS)?.result)
}
