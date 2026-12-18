//! A change that started early from its dependency's head and finds it conflicts waits, with no hold and nothing
//! asked of its person; once the dependency lands, a new producer starts from main and the change lands.
//! A port of `early_start.rs`'s `an_early_start_that_conflicts_waits_for_its_dependency_to_land`.
//!
//! The port drops the goal's branch, the engine's fact naming the refused preparation and the change row's
//! `Early::Spent` record, and the producer's acknowledgement of its cancellation: the kit's worker stops the
//! early producer as the conflict is told. It keeps what a person sees: the change waits on its page with no
//! hold and no pull, Needs you stays empty, the dependency lands, and the change lands after it.
use temper_engine_kit::{Act, Ask, CHANGE, Who, deploy};

#[test]
fn an_early_start_that_conflicts_waits_for_its_dependency_to_land() {
    let mut d = deploy();
    let first = d.work(&CHANGE, Ask::words("Add A").file("a.md", "A"));
    d.next(Who::Task(first), Act::PushChecked);
    d.next(Who::Task(first), Act::Wait);
    let second = d.work(&CHANGE, Ask::words("Add B").file("b.md", "B").after(&[first]));
    d.next(Who::Task(second), Act::Conflicted);
    d.run_until_quiet();
    let waiting = d.task(second);
    assert_eq!(waiting.hold, None, "the change waits without a hold: {waiting:?}");
    assert!(!waiting.done && waiting.result.is_none());
    assert_eq!(d.task(first).hold, None);
    assert_eq!(d.needs(), [], "nothing is asked of the person");
    assert!(d.pulls().is_empty(), "no pull opens for either change yet");
    let early = d.children(second)[0];
    assert!(!d.task(early).done, "the early producer ended without its change: {:?}", d.task(early).result);
    d.go_on(first);
    d.run_until_quiet();
    assert!(d.task(first).done, "the dependency ended done: {:?}", d.task(first).result);
    assert!(d.task(second).done, "the change ended done: {:?}", d.task(second).result);
    assert_eq!(d.file(b"main", b"a.md").as_deref(), Some(b"A".as_slice()));
    assert_eq!(d.file(b"main", b"b.md").as_deref(), Some(b"B".as_slice()));
    assert!(d.children(second).len() > 1, "a new producer made the change after the dependency landed");
}
