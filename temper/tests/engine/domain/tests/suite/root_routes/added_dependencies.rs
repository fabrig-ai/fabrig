//! Batch dependencies and kept delegates (jig/docs/design/domain/tasks/lifecycle-endings.md, 1 and jig/docs/design/domain/tasks/changes.md).
use super::*;

fn finish_report(driver: &mut Driver, run: &engine::Assignment, words: &[u8]) {
    driver.answer(
        Token::new(7),
        run.task,
        run.attempt,
        0,
        tasks::End::Finished {
            result: tasks::TaskResult::Report { raised: Box::new([]), words: words.into() },
            cancel_delegates: false,
        },
        engine::Parts::none(),
    );
    driver.settle();
}

fn assignments(driver: &Driver, task: u64) -> usize {
    driver
        .delivered
        .iter()
        .filter(|delivery| matches!(delivery, Delivery::Assigned { assignment, .. } if assignment.task == task))
        .count()
}

#[test]
fn a_kept_delegate_resumes_with_its_committed_turns_and_its_journal_whole() {
    const COMMITTED: &[u8] = b"kept report: the sibling must finish before I go on";
    let (mut configuration, bounds) = batch_settings(3, 1, 500, false, false, false);
    for config in &mut configuration {
        config.core.defaults.charters[0].policy.resume = true;
    }
    let mut driver = Driver::configured(Store::new(), configuration, &bounds);
    driver.send(hello_with(Token::new(7), 3, Duration::from_secs(1), Box::new([])));
    driver.settle();
    driver.sign_in();
    driver.settle();
    chat(&mut driver, 12);
    driver.settle();
    let parent = assigned(&driver);
    let children = call_batch(
        &mut driver,
        &parent,
        923,
        Box::new([report_delegate(b"kept delegate", Box::new([])), report_delegate(b"sibling", Box::new([]))]),
    );
    let [kept, sibling] = *children else { panic!("two delegates") };
    let first = assigned_task(&driver, kept);
    let sibling_run = assigned_task(&driver, sibling);
    let mut amendment = task_amendment(None, None, b"wait for the sibling");
    amendment.dependencies = Some(Box::new([sibling]));
    let revision = live(&driver, kept).revisions.spec;
    tool_call(
        &mut driver,
        &parent,
        924,
        engine::Tool::Amend { keep_parameters: false, target: kept, revision, amendment },
    );
    assert_eq!(live(&driver, kept).dependencies.as_ref(), [sibling]);
    let read = live(&driver, kept).inbox.last().map(|word| word.number);
    driver.send(protocol::turn(Token::new(7), kept, first.attempt, 1, 1, read, COMMITTED));
    driver.settle();
    driver.answer(
        Token::new(7),
        kept,
        first.attempt,
        1,
        tasks::End::Finished {
            result: tasks::TaskResult::Report { raised: Box::new([]), words: COMMITTED.into() },
            cancel_delegates: false,
        },
        engine::Parts::none(),
    );
    driver.settle();
    assert_eq!(live(&driver, kept).phase, tasks::Phase::Active(tasks::Active::Idle));
    assert_eq!(live(&driver, kept).waiting_on.as_ref(), [sibling]);
    assert_eq!(assignments(&driver, kept), 1);
    let attempts = |driver: &Driver| -> Vec<tasks::AttemptRow> {
        driver
            .store
            .rows
            .values()
            .filter_map(|row| match row {
                Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Attempt(row))) if row.task == kept => {
                    Some(row.clone())
                }
                _ => None,
            })
            .collect()
    };
    let before = attempts(&driver);
    assert_eq!(before.last().expect("kept attempt").end, Some(tasks::EndKind::Parked));
    finish_report(&mut driver, &sibling_run, b"sibling done");
    assert_eq!(assignments(&driver, kept), 2);
    let resumed = driver.last_assignment();
    assert_eq!(resumed.task, kept);
    assert!(resumed.attempt > first.attempt);
    assert_eq!(resumed.transcript.as_ref(), [Box::<[u8]>::from(COMMITTED)]);
    assert_eq!(
        resumed
            .messages
            .iter()
            .filter(|word| word.kind == tasks::MessageKind::Met { dependency: sibling, removed: false })
            .count(),
        1
    );
    let after = attempts(&driver);
    assert!(after.len() > before.len(), "the next claim opens another attempt row");
    assert!(after.starts_with(&before), "the kept journal remains an unchanged prefix: {before:?} -> {after:?}");
}
