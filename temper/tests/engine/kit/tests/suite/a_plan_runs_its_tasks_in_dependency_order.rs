//! A plan of three tasks, each waiting for the one before it, runs them one at a time and in order.
//!
//! A port of `root_routes.rs`'s `a_plan_of_spikes_a_choice_and_changes_runs_in_dependency_order`, with three
//! reports: the original keeps the verdict and change contracts and the results each task's brief carries.
use jig_domain_core::documents::PhaseLine;
use temper_engine_kit::{Act, Ask, CallAnswer, DIRECTED, Who, deploy};

#[test]
fn a_plan_runs_its_tasks_in_dependency_order() {
    let mut d = deploy();
    d.add_directing_ways();
    let owner = d.work(&DIRECTED, Ask::words("Own the work"));
    d.next(Who::Task(owner), Act::Wait);
    d.run_until_quiet();
    let call = d.delegates_in_order(owner, &[("owner", "Spike"), ("owner", "Choose"), ("owner", "Change")]);
    for _ in 0..3 {
        d.next(Who::Task(owner), Act::Wait);
    }
    let answer = d.call_from(owner, call);
    assert!(matches!(answer, CallAnswer::Delegated(_)), "{answer:?}");
    let [spike, choice, change] = d.children(owner)[..] else { panic!("three tasks") };
    assert!(matches!(d.task(spike).phase, PhaseLine::Active(_)), "the spike runs first");
    assert!(matches!(d.task(choice).phase, PhaseLine::Waiting { .. }), "the choice waits for it");
    d.report_run(spike);
    assert!(matches!(d.task(choice).phase, PhaseLine::Active(_)), "the choice runs once the spike ended");
    assert!(matches!(d.task(change).phase, PhaseLine::Waiting { .. }), "the change waits for the choice");
    d.report_run(choice);
    assert!(matches!(d.task(change).phase, PhaseLine::Active(_)), "the last runs once the others ended");
    d.report_run(change);
    assert!([spike, choice, change].iter().all(|&task| d.task(task).done));
}
