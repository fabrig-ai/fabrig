//! Every declared delivery variant with its document's smallest value.
use super::TASK_ZERO_BYTES;
use crate::*;
use skein_lib::{List, Reader};

// Shortest Tasks: empty rows (4), false more (1), zero ended mark (8), and an absent live_tail tag (1).
const TASKS_ZERO_BYTES: u32 = 4 + 1 + 8 + 1;
// Task (8), absent attempt/writing/call tags (3), turn (4), and empty background list (4).
const RUN_STATE_ZERO_BYTES: u32 = 8 + 1 + 4 + 1 + 1 + 4;

macro_rules! value {
    ($rows:expr, $limits:expr, $variant:ident, $record:ident, $length:expr, $wrap:path) => {{
        let bytes = super::bytes($length);
        let record = $record::decode($limits, &mut Reader::new(&bytes)).expect("smallest existing document");
        $rows.push((stringify!($variant), DeliveryValue::$variant($wrap(record)))).expect("reserved delivery variants");
    }};
    ($rows:expr, $limits:expr, $variant:ident, $record:ident, $length:expr) => {
        value!($rows, $limits, $variant, $record, $length, core::convert::identity);
    };
}

pub fn delivery_values(limits: &Limits) -> List<(&'static str, DeliveryValue)> {
    let mut values = List::with_capacity(16);
    value!(values, limits, Project, Project, 116);
    value!(values, limits, Me, Me, super::ME_ZERO_BYTES);
    value!(values, limits, Task, Task, TASK_ZERO_BYTES, Box::new);
    value!(values, limits, Proposal, Proposal, 61);
    value!(values, limits, Tree, Tree, 17);
    value!(values, limits, Chips, Chips, 4);
    value!(values, limits, Inbox, Inbox, 36);
    value!(values, limits, Tasks, Tasks, TASKS_ZERO_BYTES);
    value!(values, limits, RunState, RunState, RUN_STATE_ZERO_BYTES);
    value!(values, limits, Deployment, Deployment, 153);
    values
}
