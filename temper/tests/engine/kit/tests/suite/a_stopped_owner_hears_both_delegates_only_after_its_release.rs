//! A stopped owner hears the results of its delegates only after its release.
//!
//! A port of `root_routes/stopped_owner.rs`'s `a_stopped_owner_hears_both_delegates_only_after_release`. The
//! port gives both delegates a report; the change contract's result is the change stories'.
use temper_engine_kit::{Act, Ask, DIRECTED, Heard, Op, Who, deploy};

#[test]
fn a_stopped_owner_hears_both_delegates_only_after_its_release() {
    let mut d = deploy();
    d.add_directed_way();
    let owner = d.work(&DIRECTED, Ask::words("Own the work"));
    let call = d.delegates(owner, "owner", &["implement", "survey"]);
    d.next(Who::Task(owner), Act::Call(vec![call]));
    d.next(Who::Task(owner), Act::Wait);
    d.next(Who::Task(owner), Act::Wait);
    d.run_until_quiet();
    let [implementer, survey] = d.children(owner)[..] else { panic!("two delegates") };
    let (person, reason) = (d.owner(), b"Parking the task".as_slice().into());
    d.try_act_as(person, Some(1), Op::Stop { task: owner, reason }).expect("stopped");
    for task in [owner, implementer, survey] {
        d.worker_stops(task);
    }
    assert_eq!(d.heard(owner), [], "nothing heard while stopped");
    d.release(owner);
    d.run_until_quiet();
    assert_eq!(d.heard(owner), [Heard::Decided, Heard::Result(implementer), Heard::Result(survey)]);
}
