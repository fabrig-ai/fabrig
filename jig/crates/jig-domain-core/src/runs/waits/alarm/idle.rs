//! Bounds declared on write holdings (jig/docs/design/domain/tasks/holds.md, 5).

use alloc::boxed::Box;
use jig_domain_tasks::{self as tasks, Active, Hold, HoldSource, Holding, Phase, TaskRecord};
use skein_lib::{Wall, bytes};

/// The first expired-or-future holding bound for this idle span.
/// Equal bounds follow holdings order.
pub(super) fn first(row: &TaskRecord) -> Option<(Wall, Wall, u16, &[u8])> {
    if row.phase != Phase::Active(Active::Idle)
        || !row.holds_taken
        || row.placed.is_some()
        || row.open_attempt().is_some()
        || !row.inbox.is_empty()
        || !row.unrecorded().is_empty()
    {
        return None;
    }
    let since = row.phase_since.max(row.last_activity);
    let mut first: Option<(Wall, Wall, u16, &[u8])> = None;
    for holding in &row.holdings {
        if let Holding::Write { resource, idle_bound: Some(bound), .. } = holding {
            let at = Wall::from_nanos(since.as_nanos().saturating_add(bound.span.as_nanos()));
            if let Some((earliest, ..)) = first
                && at >= earliest
            {
                continue;
            }
            first = Some((at, since, resource.connector, bound.words.as_ref()));
        }
    }
    first
}

pub(super) fn hold(task: u64, since: Wall, connector: u16, words: &[u8]) -> tasks::Event {
    let second = since.utc_second();
    let words = bytes::concat(&[b"Idle since ", second.get(..16).expect("UTC time to the minute"), b"Z: ", words]);
    let source = Box::new(HoldSource::Account { connector, entry: None, words });
    tasks::Event::HoldFrom { task, why: Hold::Waited, source }
}
