//! The focused page worlds' peer for live `TaskPage` replies (temper/docs/design/client/pages/tasks.md, 1.1).
use crate::Request;
use jig_client::{Down, Readable, UnlinkedRequest, contract as c};
use skein_lib::{List, Queue, Token};

pub(super) fn task_read(down: Down) -> Option<(Token, c::Read)> {
    if let Down::Read { read, what: Readable::Jig(what @ c::Read::Tasks { .. }) } = down {
        Some((read, what))
    } else {
        None
    }
}

pub(super) fn task_reads(out: &mut Queue<Request>) -> Box<[(Token, c::Read)]> {
    let mut reads = List::uncapped();
    while let Some(request) = out.pop() {
        if let Request::Unlinked { request: UnlinkedRequest::Down { down } } = request
            && let Some(read) = task_read(down)
        {
            reads.push(read).expect("scripted task reads fit");
        }
    }
    reads.into_boxed()
}

pub(super) fn live_read(
    reads: &[(Token, c::Read)],
    base: &c::TaskQuery,
    phase: c::PhaseClass,
    cursor: Option<&c::Cursor>,
) -> Token {
    let mut found = None;
    for (token, read) in reads {
        if let c::Read::Tasks { query, live, ended } = read
            && query.phase != Some(c::PhaseClass::Ended)
        {
            assert_eq!(query, &c::TaskQuery { phase: Some(phase), ..base.clone() });
            assert_eq!(live.as_ref(), cursor, "Jig's cursor is opaque");
            assert_eq!(ended, &None, "the ended group has its own read");
            assert!(found.replace(*token).is_none(), "one live read in flight");
        }
    }
    found.expect("the next live page")
}

pub(super) fn cursor() -> c::Cursor {
    c::Cursor::new(Box::from([0xa3, 0x00, 0x49, 0xfe, 0x0d]), 32).expect("opaque cursor fits")
}

pub(super) fn page(rows: &[c::TaskLine], live_after: Option<c::Cursor>) -> c::ReadValue {
    c::ReadValue::Tasks(Box::new(c::TaskPage {
        live: List::from_boxed(rows.into()),
        live_after,
        ended: c::EndedGroup::None,
        ended_mark: 0,
    }))
}

pub(super) fn cut(rows: &[c::TaskLine], tail: u8, ended_mark: u64) -> c::Delivery {
    c::Delivery::Tasks(Box::new(c::Tasks {
        rows: List::from_boxed(rows.into()),
        more: true,
        live_tail: Some([tail; 32]),
        ended_mark,
    }))
}
