//! The Work page's history read (temper/docs/design/domain/landing-history.md, 5.4).
use alloc::boxed::Box;
use jig_client::{Family, Watchable, contract as c};
use temper_client_protocol_wire::{
    self as wire,
    v1::{self as w, Record},
};

/// Encode the ordinary history of one change, in the forge's event-number order.
#[must_use]
pub fn change_read(project: u32, task: u64, after: Option<[u8; 17]>) -> Option<Box<[u8]>> {
    let read =
        w::HistoryRead { project, of: w::HistoryOf::Change(w::HistoryTask { task }), since: None, until: None, after };
    (w::Reading { read: w::Read::History(read) }).encode(&w::CEILINGS).ok()
}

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

/// A keyed change watch supplies forge changes independently of Jig activity.
#[must_use]
pub fn change_watching(project: u32, task: u64) -> Option<Watchable> {
    let watching = w::Watching { watch: w::Watch::Change(w::ChangeSubject { task }) };
    Some(Watchable::Family {
        scope: c::Scope::Project(project),
        window: c::Window { rows: 0, after: None },
        record: Family {
            family: wire::FORGE,
            version: wire::CLIENT_VERSION,
            bytes: watching.encode(&w::CEILINGS).ok()?,
        },
    })
}

/// Decode a complete forge-family history answer, including Gone and Busy.
#[must_use]
pub fn decode(record: &[u8]) -> Option<w::HistoryReply> {
    Some(wire::decode_history_answer(record, &w::CEILINGS)?.result)
}
