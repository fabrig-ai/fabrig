//! The census shortens the same account that the task's held card reads
//! (temper/docs/design/domain/forge/change/repairs-releases.md, 2).
use super::{Bindings, Census, TasksView};
use crate::tests::fixtures as f;
use jig_client::contract as c;
use skein_ui::Builder;
use temper_client_domain::{Address, pages::tasks::Phase};

#[test]
fn a_forge_hold_account_keeps_its_cause_in_short_reads_and_its_details_on_the_task() {
    let rows = [
        (
            "CI's runner failed at 030303030303: job 1 of check build: set-up failed; the change wasn't judged.\nRelease to retry, or cancel it.",
            "CI's runner failed at 030303030303: job 1 of check build: set-up failed.",
            "CI's runner failed at 030303030303: job 1 of check build: set-up failed; the change wasn't judged.…",
        ),
        (
            "its red at 030303030303 stands: repair task 52 changed nothing, and the same content failed again: build; amend this change to ask a fresh repair, measure it again, or cancel it",
            "Its red at 030303030303 stands: repair task 52 changed nothing, and the same content failed again: build.",
            "its red at 030303030303 stands: repair task 52 changed nothing, and the same content failed again: build; amend this change to ask a fresh repair, measure it ag…",
        ),
        (
            "the close check refused the goal's branch at 030303030303; every failure its result names, in the check's order: test private::close_failure.\nRelease once the goal's branch or main moves, or cancel it.",
            "The close check refused the goal's branch at 030303030303.",
            "the close check refused the goal's branch at 030303030303; every failure its result names, in the check's order: test private::close_failure.…",
        ),
    ];
    let root = f::root_for(Address::Tasks { project: f::PROJECT, task: None, view: TasksView::all(), raw: false });
    let tasks = root.pages().tasks().expect("Tasks census");
    let limits = f::tree_limits();
    for (account, short, row_words) in rows {
        let mut task = f::needs::held(Some(c::HoldCategory::Procedure)).task;
        let hold = task.hold.as_mut().expect("held task account");
        hold.words = Some(f::needs::words(account));
        let phase = c::ChipPhase::Held { reason: hold.reason, revision: hold.revision };
        task.chip.details.details.hold = Some(hold.as_ref().clone());
        f::task::phase(&mut task, phase);
        let mut row = f::chats::line();
        row.chip = task.chip.clone();
        let page = c::ReadValue::Task(task.clone());
        for words in [f::browser_words(), f::words()] {
            assert_eq!(crate::shared::hold_sentence(Some(&task), &words, c::Budgets::On).as_ref(), short.as_bytes());

            let mut b = Builder::new(&limits);
            crate::cards::proposal(&mut b, &page, &words, f::domain_limits().client.domain.rows, c::Budgets::On);
            assert!(f::has_text_run(&b.finish(), account), "full diagnostic and recovery account");

            let addressed = TasksView::all();
            let census = Census { tasks, words: &words, me: None, project: f::PROJECT, addressed: &addressed };
            let mut b = Builder::new(&limits);
            let mut bindings = Bindings::new(limits.bindings);
            census.row(&mut b, &mut bindings, b"agent", &row, Phase::Stuck);
            assert!(f::has_text_run(&b.finish(), row_words), "short census row for {short}");
        }
    }
}
