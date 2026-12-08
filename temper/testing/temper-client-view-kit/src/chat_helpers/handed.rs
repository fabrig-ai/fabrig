//! Copy and activity records for browser handed-file checks.
use crate::{chat, first_run as run};
use jig_client::{Down, Family, Readable, Readout, UnlinkedRequest, Up, Watchable, contract as c};
use skein_lib::{List, Queue, Token, Wall};
use temper_client_domain::Request;
use temper_client_protocol_wire::{
    self as wire,
    v1::{self as w, Record as _},
};

pub const FIRST: u64 = 11;
pub const SECOND: u64 = 12;
pub const QUIET: u64 = 13;
pub const HTML: &[u8] = b"LOOK.HTML";
pub const PLAIN: &[u8] = b"look.html.txt";
pub const BYTES: &[u8] = b"<!doctype html>\n<p>Look!</p>\r\n";
const LAST: u64 = 7;

#[must_use]
pub fn opening(out: &Queue<Request>) -> (Token, Token, Token) {
    let (mut task, mut copy, mut activity) = (None, None, None);
    for request in out {
        let Request::Unlinked { request: UnlinkedRequest::Down { down } } = request else { continue };
        if let Down::Open { watch, subject, .. } = down {
            if let Watchable::Jig(c::Subject::Task { task: chat::TASK }) = subject {
                assert!(task.replace(*watch).is_none());
            }
            if let Watchable::Family { record, .. } = subject
                && record.family == wire::FORGE
                && let Some(w::Watching { watch: w::Watch::Copy(w::CopySubject { task: chat::TASK }) }) =
                    wire::decode_watching(&record.bytes, &w::CEILINGS)
            {
                assert!(copy.replace(*watch).is_none());
            }
        }
        if let Down::Read { read, what: Readable::Jig(c::Read::Activity { task: chat::TASK, .. }) } = down {
            assert!(activity.replace(*read).is_none());
        }
    }
    (task.expect("task watch"), copy.expect("copy watch"), activity.expect("activity read"))
}

#[must_use]
pub fn task(watch: Token) -> Up {
    let mut task = chat::messaging_task(true);
    task.activity = LAST;
    Up::Watched { watch, event: c::WatchEvent::Delivered(c::Delivery::Task(Box::new(task))) }
}

#[must_use]
pub fn activity(read: Token) -> Up {
    let first = chat::ATTEMPT;
    let second = first + 1;
    let quiet = second + 1;
    let turn = |position, attempt, blocks: &[c::Block]| {
        let mut row = run::turn(position, attempt, 1, &[run::message(c::Speaker::Assistant, blocks)], 128);
        row.source.task = chat::TASK;
        row.decoded.as_mut().expect("decoded reply").task = chat::TASK;
        row
    };
    let end = |position, attempt| {
        line(
            position,
            c::Activity::RunEnded {
                attempt,
                end: c::RunEnd::Finished,
                spent: 0,
                bound: None,
                cut: List::with_capacity(0),
            },
        )
    };
    let page = c::ActivityPage {
        rows: List::from_boxed(Box::new([
            line(
                LAST,
                c::Activity::Words {
                    message: 4,
                    by: c::Requester::Person(chat::PARTY),
                    words: run::text(b"Next request"),
                    kind: c::MessageKind::Words,
                },
            ),
            end(6, quiet),
            turn(5, quiet, &[run::call(1, b"list", b"{}", None)]),
            end(4, second),
            turn(3, second, &[c::Block::Text(run::text(b"Second reply"))]),
            end(2, first),
            turn(
                1,
                first,
                &[c::Block::Text(run::text(b"First reply begins")), c::Block::Text(run::text(b"First reply ends"))],
            ),
        ])),
        before: None,
        after: None,
        cut: false,
    };
    Up::ReadDone { read, result: Readout::Jig(c::ReadResult::Value(c::ReadValue::Activity(Box::new(page)))) }
}

fn line(position: u64, line: c::Activity) -> c::DecodedActivityLine {
    c::DecodedActivityLine {
        source: Box::new(c::ActivityLine { task: chat::TASK, position, at: Wall::EPOCH, line }),
        decoded: None,
    }
}

#[must_use]
pub fn file(number: u64, name: &[u8], run: u64, bytes: &[u8]) -> w::HandedFileLine {
    w::HandedFileLine {
        number,
        name: name.into(),
        size: u32::try_from(bytes.len()).expect("small handed fixture"),
        sha256: skein_lib::sha256::digest(bytes),
        run,
        at: 0,
    }
}

#[must_use]
pub fn copy(watch: Token, files: &[w::HandedFileLine]) -> Up {
    let copy = w::CopyAnswer {
        branch: b"copy".as_slice().into(),
        head: [1; 32],
        base: [0; 32],
        saved: None,
        conflicts: List::with_capacity(0),
        offer: None,
        change: None,
        asks: List::with_capacity(0),
        state: w::CopyState::Pairing,
        exits: List::with_capacity(0),
        offers: List::with_capacity(0),
        started: List::with_capacity(0),
        attended: false,
        repair_holding: None,
        sent_files: List::with_capacity(0),
        handed_files: List::from_boxed(files.into()),
    };
    let bytes = copy.encode(&w::CEILINGS).expect("bounded copy fixture");
    let digest = skein_lib::sha256::digest(&bytes);
    Up::FamilyDelivered { watch, record: Family { family: wire::FORGE, version: wire::CLIENT_VERSION, bytes }, digest }
}
