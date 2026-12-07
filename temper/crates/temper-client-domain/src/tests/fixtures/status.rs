//! Project status records used by root tests.
use super as f;
use jig_client::Family;
use temper_client_protocol_wire::{self as wire, v1 as w};
pub fn document(landed: u64, seen: u64, brief: Option<u64>) -> w::ProjectStatus {
    w::ProjectStatus {
        project: f::PROJECT,
        landed,
        main: landed,
        last_landed: Some(100),
        last_main: Some(100),
        read: None,
        read_main: 0,
        writing: false,
        recent_main: skein_lib::List::with_capacity(0),
        writing_since: None,
        brief_deferred: false,
        status_agent: false,
        brief: match brief {
            Some(landed) => Some(w::StatusBrief {
                points: skein_lib::List::from_boxed(Box::new([
                    b"A change landed.".as_slice().into(),
                    b"The change is ready.".as_slice().into(),
                ])),

                purposes: skein_lib::List::with_capacity(0),
                at: 100,
                landed,
                main: landed,
                tones: skein_lib::List::with_capacity(0),
            }),
            None => None,
        },
        previous: Some(50),
        seen,
        seen_main: seen,
        queued: 2,
        red: true,
        branch: b"main".as_slice().into(),
        unpaid: false,
    }
}
pub fn record(document: &w::ProjectStatus) -> Family {
    Family { family: wire::FORGE, version: wire::CLIENT_VERSION, bytes: wire::project_status(document) }
}
