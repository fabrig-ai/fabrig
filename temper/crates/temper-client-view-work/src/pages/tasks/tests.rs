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
        ),
        (
            "its red at 030303030303 stands: repair task 52 changed nothing, and the same content failed again: build; amend this change to ask a fresh repair, measure it again, or cancel it",
            "Its red at 030303030303 stands: repair task 52 changed nothing, and the same content failed again: build.",
        ),
        (
            "the close check refused the goal's branch at 030303030303; every failure its result names, in the check's order: test private::close_failure.\nRelease once the goal's branch or main moves, or cancel it.",
            "The close check refused the goal's branch at 030303030303.",
        ),
    ];
    let root = f::root_for(Address::Tasks { project: f::PROJECT, task: None, view: TasksView::all(), raw: false });
    let tasks = root.pages().tasks().expect("Tasks census");
    let limits = f::tree_limits();
    for (account, short) in rows {
        let mut task = f::needs::held(Some(c::HoldCategory::Procedure)).task;
        let hold = task.hold.as_mut().expect("held task account");
        hold.words = Some(f::needs::words(account));
        let phase = c::ChipPhase::Held { reason: hold.reason, revision: hold.revision };
        task.chip.details.details.hold = Some(hold.as_ref().clone());
        f::task::phase(&mut task, phase);
        let page = c::ReadValue::Task(task.clone());
        for words in [f::browser_words(), f::words()] {
            assert_eq!(crate::shared::hold_sentence(Some(&task), &words, c::Budgets::On).as_ref(), short.as_bytes());

            let mut b = Builder::new(&limits);
            crate::cards::proposal(&mut b, &page, &words, f::domain_limits().client.domain.rows, c::Budgets::On);
            assert!(f::has_text_run(&b.finish(), account), "full diagnostic and recovery account");

            let addressed = TasksView::all();
            let census = Census { tasks, words: &words, me: None, project: f::PROJECT, addressed: &addressed };
            let agent = task.chip.executor.clone();
            for executor in [agent, c::ChipExecutor::Job { kind: 4 }] {
                let mut row = f::chats::line();
                row.chip = task.chip.clone();
                row.chip.executor = executor;
                let mut b = Builder::new(&limits);
                let mut bindings = Bindings::new(limits.bindings);
                census.row(&mut b, &mut bindings, b"kind", &row, Phase::Stuck);
                let tree = b.finish();
                assert!(f::has_text_run(&tree, short), "short census row for {short}");
                assert!(!f::has_text_run(&tree, account));
            }
        }
    }
}

#[test]
fn a_placed_pause_keeps_its_owner_and_clock_in_tasks() {
    let mut task = f::needs::held(Some(c::HoldCategory::Placed { hold: 51 })).task;
    let hold = task.hold.as_mut().unwrap();
    hold.placed = Some(c::PlacedHold {
        number: 51,
        owner: c::HoldOwner::Party { person: 74 },
        mode: c::HoldMode::Stop,
        scope: c::HoldScope::Project,
        reason: b"Pause work".as_slice().into(),
        placed_at: skein_lib::Wall::from_nanos(2_520_000_000_000),
        revision: c::Revision { value: 1 },
        lifted: false,
        may_lift: false,
    });
    let phase = c::ChipPhase::Held { reason: hold.reason, revision: hold.revision };
    task.chip.details.details.hold = Some(hold.as_ref().clone());
    f::task::phase(&mut task, phase);
    let root = f::root_for(Address::Tasks { project: f::PROJECT, task: None, view: TasksView::all(), raw: false });
    let words = f::browser_words();
    let tasks = root.pages().tasks().expect("Tasks census");
    let addressed = TasksView::all();
    let census = Census { tasks, words: &words, me: None, project: f::PROJECT, addressed: &addressed };
    let why = super::facts::why(
        &census,
        &task,
        super::facts::Wait { first: None, on: &c::WaitsOn::Nothing },
        skein_lib::Wall::EPOCH,
    );
    assert_eq!(why.as_ref(), b"paused by person 74 since 00:42");
}
