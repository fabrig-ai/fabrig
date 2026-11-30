//! Grouped rows (temper/docs/design/client/pages/work.md, 1, Its milestones).
use crate::pages::milestones::Milestones;
use jig_client::contract as c;
use skein_lib::{List, Set};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GroupRow {
    Goal(u64),
    Milestone(u64),
}

/// Filtered goals keep their order; each group stands at its first shown goal.
#[must_use]
pub fn groups(shown: &[c::TaskLine], milestones: Option<&Milestones>, goals: &super::Goals) -> List<GroupRow> {
    let mut rows = List::uncapped();
    let mut seen = Set::with_capacity(u32::MAX);
    for line in shown {
        let mut row = GroupRow::Goal(line.chip.task);
        if let Some(milestones) = milestones
            && let Some(task) = milestones.of(line, goals)
            && milestones.milestone(task).is_some()
        {
            row = GroupRow::Milestone(task);
        }
        let task = match row {
            GroupRow::Goal(task) | GroupRow::Milestone(task) => task,
        };
        if seen.insert(task).expect("held rows fit") {
            rows.push(row).expect("held rows fit");
        }
    }
    rows
}

/// A row resolves its number without copying a held goal.
#[must_use]
#[expect(clippy::manual_find, reason = "step code uses no closures")]
pub fn goal<'a>(live: &'a [c::TaskLine], ended: &'a [c::TaskLine], task: u64) -> Option<&'a c::TaskLine> {
    for line in live.iter().chain(ended) {
        if line.chip.task == task {
            return Some(line);
        }
    }
    None
}
