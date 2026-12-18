//! A task of a run, moved to its person, is funded from the person's own pool.
//! A port of `root_routes.rs`'s `a_moved_task_is_funded_anew_by_its_new_requester`. The port drops the ledger rows
//! and the task below the moved one: it keeps the task's budget as its page shows it.
use temper_engine_kit::{Act, Ask, Budgets, DIRECTED, Op, Who, deploy};

#[test]
fn a_moved_task_is_funded_anew_by_its_new_requester() {
    let mut d = deploy();
    d.add_directed_way();
    d.budgets(Budgets::On);
    let root = d.work(&DIRECTED, Ask::words("Own the work").budget(300_000));
    for _ in 0..2 {
        d.next(Who::Task(root), Act::Wait);
    }
    d.run_until_quiet();
    let call = d.delegates_spending(root, "owner", &["Own the survey"], &[150_000]);
    d.call_from(root, call);
    let [owner] = d.children(root)[..] else { panic!("one owner") };
    d.run_until_quiet();
    let (person, reason) = (d.owner(), b"Keep the survey".as_slice().into());
    d.try_act_as(person, Some(1), Op::Move { task: owner, reason }).expect("the owner takes the task");
    assert!(d.children(root).is_empty(), "the task left its requester");
    let view = d.task(owner);
    assert!(view.budget == 150_000 && view.hold.is_none(), "the moved task is funded: {view:?}");
}
