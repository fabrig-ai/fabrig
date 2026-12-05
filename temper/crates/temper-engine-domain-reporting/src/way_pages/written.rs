//! The written change shown on the ways page (temper/docs/design/domain/forge/change/written.md, 7).
use super::{forge, ways};
use jig_domain_contract::ops::RunContext;
use jig_domain_core_vocabulary::tasks;

/// The newest live written change, if there is one for this project.
#[must_use]
pub fn writing(forge: &forge::Domain, connector: u16, project: u32) -> Option<ways::WaysWriting> {
    // The forge already keeps the core's live procedure snapshots in task number order.
    let mut newest = None;
    let contexts = forge.procedure_contexts();
    for context in &contexts {
        if context.project == project
            && let Some(title) = written_title(connector, context)
        {
            newest = Some((context.task, title));
        }
    }
    let (task, title) = newest?;
    Some(ways::WaysWriting { task, title: forge::text::fit(title, 256, "…".as_bytes()) })
}

/// The title of a change procedure whose spec carries the write marker.
#[must_use]
pub fn written_title(connector: u16, context: &RunContext) -> Option<&[u8]> {
    let change = tasks::Executor::Procedure { connector, code: temper_engine_domain_translate::CHANGE_CODE };
    if context.executor != change {
        return None;
    }
    let mut written = false;
    let mut title = forge::DEFAULT_CHANGE_TITLE;
    for parameter in &context.spec.parameters {
        match parameter {
            tasks::Parameter::Bytes { name: forge::routing::WRITTEN_FILES, .. } => written = true,
            tasks::Parameter::Bytes { name: 10, value } if !value.is_empty() => title = value,
            tasks::Parameter::Bytes { .. } | tasks::Parameter::Resource { .. } | tasks::Parameter::Number { .. } => {}
        }
    }
    if written { Some(title) } else { None }
}
