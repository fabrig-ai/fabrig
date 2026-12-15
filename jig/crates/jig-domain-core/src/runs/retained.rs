//! Validation of retained task results used by core dependency and delegation routes.

use alloc::boxed::Box;
use jig_domain_tasks as tasks;
use skein_lib::{List, Token};

use crate::{Core, RetainedResult};

impl Core {
    /// Select the retained results required by one preparing run, in their task order.
    #[must_use]
    pub(crate) fn preparation_ids(&self, task: u64) -> Option<Box<[u64]>> {
        let context = self.preparation.context(task)?;
        let count = context.dependencies.len().checked_add(context.spec.inputs.len())?;
        let mut ids = List::with_capacity(u32::try_from(count).ok()?);
        for &dependency in &context.dependencies {
            ids.push(dependency).ok()?;
        }
        for &input in &context.spec.inputs {
            ids.push(input).ok()?;
        }
        Some(ids.into_boxed())
    }

    /// Admit one retained dependency result into the preparing task's context.
    #[must_use]
    pub(crate) fn dependency_result(
        &self,
        task: u64,
        wanted: u64,
        row: Box<tasks::TaskRecord>,
    ) -> Option<RetainedResult> {
        let context = self.preparation.context(task)?;
        if row.number != wanted || row.project != context.project {
            return None;
        }
        let ending = match row.phase {
            tasks::Phase::Ended(ending) => ending,
            tasks::Phase::Waiting | tasks::Phase::Active(_) | tasks::Phase::Closing(_) | tasks::Phase::Held { .. } => {
                return None;
            }
        };
        let (kind, words) = crate::routing::task::result_notice(ending);
        let words = if kind == tasks::ResultKind::Job { Box::new([]) } else { words };
        Some(RetainedResult { task: wanted, kind, words })
    }

    /// Admit one retained input as a completed child of the named delegator.
    #[must_use]
    pub(crate) fn input_stub(
        creator: u64,
        project: u32,
        wanted: u64,
        row: Box<tasks::TaskRecord>,
    ) -> Option<tasks::Stub> {
        if row.number != wanted || row.project != project || row.requester != tasks::Party::Task(creator) {
            return None;
        }
        let phase = match row.phase {
            tasks::Phase::Ended(tasks::Ending::Done(_)) => tasks::Status::Done,
            tasks::Phase::Ended(tasks::Ending::Failed { .. }) => tasks::Status::Failed,
            tasks::Phase::Ended(tasks::Ending::Cancelled { .. }) => tasks::Status::Cancelled,
            tasks::Phase::Waiting | tasks::Phase::Active(_) | tasks::Phase::Closing(_) | tasks::Phase::Held { .. } => {
                return None;
            }
        };
        Some(tasks::Stub { task: wanted, phase, result: Token::new(wanted) })
    }
}
