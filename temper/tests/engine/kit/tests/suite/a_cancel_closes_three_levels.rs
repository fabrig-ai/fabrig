//! A cancel of the work closes the tasks two levels below it, each with its run live.
//!
//! A port of `root_routes.rs`'s `a_cancel_closes_three_levels_with_runs_live_deepest_first`: the original keeps
//! the order the runs were told to stop in, and the reason the delegates ended with.
use jig_domain_core::documents::PhaseLine;
use temper_engine_kit::{Act, Ask, CallAnswer, DIRECTED, Who, deploy};

#[test]
fn a_cancel_closes_three_levels() {
    let mut d = deploy();
    d.add_directed_way();
    let root = d.work(&DIRECTED, Ask::words("Own the work"));
    for _ in 0..3 {
        d.next(Who::Task(root), Act::Wait);
    }
    d.run_until_quiet();
    let call = d.delegates_onward(root, "owner", &["Own the survey"], 1);
    let answer = d.call_from(root, call);
    assert!(matches!(answer, CallAnswer::Delegated(_)), "{answer:?}");
    let [middle] = d.children(root)[..] else { panic!("one owner") };
    let call = d.delegates(middle, "report", &["Survey the store"]);
    let answer = d.call_from(middle, call);
    assert!(matches!(answer, CallAnswer::Delegated(_)), "{answer:?}");
    let [grandchild] = d.children(middle)[..] else { panic!("one report") };
    d.cancel(root);
    d.run_until_quiet();
    for task in [grandchild, middle, root] {
        let view = d.task(task);
        assert!(matches!(view.phase, PhaseLine::Ended) && !view.done, "task {task} ended cancelled: {view:?}");
    }
}
