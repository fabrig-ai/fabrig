//! An ancestor amends the live run of a task two levels below it, and the grandchild holds the new words.
//!
//! A port of `root_routes.rs`'s `an_ancestor_amends_a_live_grandchild`, with the directed way's three levels:
//! the port drops the transactions and the message the run's worker was sent.
use temper_engine_kit::{Act, Ask, CallAnswer, DIRECTED, Who, deploy};

#[test]
fn an_ancestor_amends_a_live_grandchild() {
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
    let revision = d.spec_revision(grandchild);
    let call = d.amending(grandchild, revision, "Survey the journal");
    let CallAnswer::Amended { task, revision: now, .. } = d.call_from(root, call) else { panic!("amended") };
    assert_eq!((task, now), (grandchild, revision + 1), "the root's amendment reached the grandchild");
    assert_eq!(d.spec_revision(grandchild), revision + 1);
}
