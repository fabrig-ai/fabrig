//! Job payloads belong to procedures, not documents (jig/docs/design/client/domain/contract/documents.md, 7).
use crate::documents::task_tree::ending;
use crate::tests::{Ending, ResultValue, Text, Wall, tasks, watch_core};

#[test]
fn job_results_in_endings_are_empty_reports() {
    let (_, limits) = watch_core();
    let job = tasks::TaskResult::Job { bytes: Box::new([0xff]) };
    let report = ResultValue::Report(Text { bytes: Box::new([]), cut: false });
    assert_eq!(ending(&limits, &tasks::Ending::Done(job.clone())), Ok(Ending::Done(report.clone())));

    let reason = b"cancelled";
    let by = tasks::Party::Person(1);
    let at = Wall::from_nanos(10);
    assert_eq!(
        ending(&limits, &tasks::Ending::Cancelled { reason: reason.as_slice().into(), result: Some(job), by, at }),
        Ok(Ending::Cancelled {
            reason: Text { bytes: reason.as_slice().into(), cut: false },
            result: Some(report),
            by,
            at
        })
    );
}
