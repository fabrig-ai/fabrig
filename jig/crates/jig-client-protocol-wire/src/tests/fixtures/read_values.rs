//! Every contract read variant, including a task's non-zero remaining delegation.
use super::{ME_ZERO_BYTES, TASK_ZERO_BYTES};
use crate::*;
use skein_lib::{List, Reader};

// Empty task and ending, three absent options, empty acts and empty raised text.
const RESULT_ZERO_BYTES: u32 = 19;
// Task key (9), ended value tag (1), and two absent option tags (2).
const ENDED_ZERO_BYTES: u32 = TASK_ZERO_BYTES + RESULT_ZERO_BYTES + 12;
// The empty acts byte string contributes only its four-byte length prefix.
const ESCALATION_ZERO_BYTES: u32 = TASK_ZERO_BYTES + 4;

macro_rules! value {
    ($rows:expr, $limits:expr, $variant:ident, $record:ident, $length:expr, $wrap:path) => {{
        let bytes = super::bytes($length);
        let record = $record::decode($limits, &mut Reader::new(&bytes)).expect("smallest existing document");
        $rows.push((stringify!($variant), ReadValue::$variant($wrap(record)))).expect("26 read variants");
    }};
    ($rows:expr, $limits:expr, $variant:ident, $record:ident, $length:expr) => {
        value!($rows, $limits, $variant, $record, $length, core::convert::identity);
    };
}

pub fn read_values(limits: &Limits) -> List<(&'static str, ReadValue)> {
    let mut values = List::with_capacity(26);
    value!(values, limits, Project, Project, 116);
    value!(values, limits, Ended, Ended, ENDED_ZERO_BYTES, Box::new);
    value!(values, limits, Me, Me, ME_ZERO_BYTES);
    value!(values, limits, Turn, ArchivedTurn, 42);
    values.push(("Task", ReadValue::Task(task_with_received(limits)))).expect("26 read variants");
    value!(values, limits, Proposal, Proposal, 61);
    value!(values, limits, Escalation, Escalation, ESCALATION_ZERO_BYTES);
    value!(values, limits, Question, Question, 31);
    value!(values, limits, PersonTask, PersonTask, 71);
    values.push(("Result", ReadValue::Result(empty_result(limits)))).expect("26 read variants");
    value!(values, limits, EndedPage, EndedPage, 7);
    value!(values, limits, History, HistoryPage, 7);
    value!(values, limits, Activity, ActivityPage, 7);
    value!(values, limits, Inbox, InboxPage, 8);
    value!(values, limits, Spend, SpendPage, 7);
    value!(values, limits, Notes, NotePage, 7);
    value!(values, limits, Deployment, Deployment, 153);
    values
}

pub fn empty_result(limits: &Limits) -> ResultDocument {
    ResultDocument::decode(limits, &mut Reader::new(&super::bytes(RESULT_ZERO_BYTES))).expect("empty result document")
}

fn task_with_received(limits: &Limits) -> Task {
    let mut task = super::task(limits);
    task.received = List::with_capacity(1);
    task.received
        .push(Wait {
            task: 7,
            kind: WaitKind::Question,
            object: WaitObject::Question(WaitQuestion { number: 31, answerer: u64::MAX }),
            since: 100,
            bound: WaitBound::At(WaitAtBound { at: 200, then: AtBound::PassUp }),
            hears: Some(EscalationHolder::Task(EscalationHolderTask { value: u64::MAX })),
            deferral: Some(WaitDeferral {
                until: WaitUntil::Answer(WaitUntilAnswer { question: 32 }),
                words: Box::from(b"pending review".as_slice()),
                since: 150,
            }),
        })
        .expect("one received question");
    task.received_count = 1;
    task
}
