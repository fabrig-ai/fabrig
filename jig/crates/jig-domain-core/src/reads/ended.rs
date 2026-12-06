//! The single index serving a task query's ended group (protocol/store/loads.md, 3).

use crate::{
    Core, Limits,
    documents::{
        self, Missing, TaskQuery,
        task_query::{EndedKeys, matches_root},
    },
    reads::{PageRow, Row, vocabulary::row_owner},
};
use alloc::boxed::Box;
pub use jig_domain_core_vocabulary::reads::ended::*;
/// Apply keys beyond the prefix to the joined ended owner.
pub(super) fn line(
    core: &Core,
    limits: &Limits,
    party: u64,
    query: &TaskQuery,
    row: &Row,
) -> Result<Option<PageRow>, Missing> {
    let Some(owner) = row_owner(row) else {
        return summary_line(core, limits, party, query, row);
    };
    let Some(keys) = EndedKeys::record(owner) else { return Ok(None) };
    if !keys.keeps(query) || !matches_root(query, row.ancestors.last().copied().unwrap_or(owner.number)) {
        return Ok(None);
    }
    let line = documents::task_line(core, limits, party, owner, row.ended_read)?;
    Ok(Some(PageRow::Line(Box::new(line))))
}

/// Summary-only rows keep query keys, but join no ancestry or conversation
/// (protocol/store/retention.md, 7).
fn summary_line(
    core: &Core,
    limits: &Limits,
    party: u64,
    query: &TaskQuery,
    row: &Row,
) -> Result<Option<PageRow>, Missing> {
    let Some(summary) = &row.summary else { return Ok(None) };
    if !EndedKeys::summary(summary).keeps(query) || !matches_root(query, summary.root) {
        return Ok(None);
    }
    let line = documents::task_line_from_summary(core, limits, party, summary)?;
    Ok(Some(PageRow::Line(Box::new(line))))
}
