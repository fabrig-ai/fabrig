use super::valid_card;
use crate::{Counters, settings::Budgets};

#[test]
fn stored_card_numbers_must_be_within_deployment_marks() {
    const FIRST: u64 = 1;
    const UNALLOCATED: u64 = 0;
    // Distinct marks expose any use of the task mark for a question or vice versa.
    const TASKS: u64 = 5;
    const MESSAGES: u64 = 11;

    let mut deployment = Counters::bootstrap([1; 16], Budgets::On).deployment();
    deployment.tasks = TASKS;
    deployment.messages = MESSAGES;
    let past_tasks = TASKS.checked_add(1).expect("fixture task mark has a successor");
    let past_messages = MESSAGES.checked_add(1).expect("fixture message mark has a successor");

    for (asker, question, task, expected) in [
        (FIRST, FIRST, FIRST, true),
        (TASKS, MESSAGES, TASKS, true),
        (UNALLOCATED, FIRST, FIRST, false),
        (past_tasks, FIRST, FIRST, false),
        (FIRST, UNALLOCATED, FIRST, false),
        (FIRST, past_messages, FIRST, false),
        (FIRST, FIRST, UNALLOCATED, false),
        (FIRST, FIRST, past_tasks, false),
    ] {
        assert_eq!(
            valid_card(asker, question, task, &deployment),
            expected,
            "asker {asker}, question {question}, task {task}"
        );
    }
}
