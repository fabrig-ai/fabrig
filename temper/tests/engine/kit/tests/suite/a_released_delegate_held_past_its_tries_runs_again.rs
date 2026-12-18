//! A delegate held past its tries, released by the run that delegated it, runs again.
//!
//! A port of `root_routes.rs`'s `release_tool_resets_a_delegates_exhausted_tries`. The port keeps the tries'
//! reset as the delegate's new run and its end; the count of tries and the call's answer are the domain
//! world's.
use temper_engine_kit::{Act, Ask, CallAnswer, DIRECTED, Heard, Who, deploy};

/// The tries a task has before it is held; the crashes are as many, so that the released run is not one.
const TRIES: usize = 4;

#[test]
fn a_released_delegate_held_past_its_tries_runs_again() {
    let mut d = deploy();
    d.add_directed_way();
    let owner = d.work(&DIRECTED, Ask::words("Own the work"));
    let call = d.delegates(owner, "owner", &["implement"]);
    d.next(Who::Task(owner), Act::Call(vec![call]));
    d.run_until("the owner has a delegate", |d| !d.children(owner).is_empty());
    let [child] = d.children(owner)[..] else { panic!("one delegate") };
    for _ in 0..TRIES {
        d.next(Who::Task(child), Act::Crash);
    }
    d.next(Who::Task(owner), Act::Wait);
    d.run_until_quiet();
    assert!(d.task(child).hold.is_some(), "the delegate is held");
    let tried = d.runs(child);
    assert_eq!(tried, TRIES, "the delegate was tried again until its tries were spent");
    let release = d.releases(child);
    assert!(matches!(d.call_from(owner, release), CallAnswer::Revised { .. }), "the owner's release is taken");
    d.run_until_quiet();
    assert!(d.runs(child) > tried, "the released delegate ran again");
    assert!(d.task(child).done, "and its run ended it");
    assert_eq!(d.heard(owner), [Heard::Result(child)]);
}
