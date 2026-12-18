//! An amended change is rebriefed: its running producer is told of a person's amendment, and a producer that
//! waits on a question reads the goal's amended words in its next brief, then the change lands what they ask.
//! A port of `producer_amendment.rs`'s `a_running_then_parked_producer_hears_and_works_to_its_amendments`.
//!
//! The port drops the spec's exact assembled words, the route variants, and the amendment's delivery to a
//! live run by message number; the person amends both (a goal's run is not running when the question waits). It parks the producer on a question (the kit's producers hold no timer to
//! wait on) where the original parks it on a timer.
use jig_domain_core::documents::PhaseLine;
use temper_engine_kit::{Act, Ask, CHANGE, D, GOAL, Who, deploy};

fn read(d: &D, words: &[u8]) -> bool {
    d.told(Who::Charter("implementer")).iter().any(|told| told.windows(words.len()).any(|part| part == words))
}

#[test]
fn a_persons_amendment_reaches_the_running_producer() {
    let mut d = deploy();
    let change = d.work(&CHANGE, Ask::words("Add one.md"));
    d.next(Who::Charter("implementer"), Act::Wait);
    d.run_until_quiet();
    assert!(!read(&d, b"was amended"));
    d.amend(change, "Add two.md instead");
    d.run_until_quiet();
    assert!(read(&d, b"was amended to spec revision 1"), "the running producer was told of the amendment");
}

#[test]
fn an_amended_change_is_rebriefed_and_lands_what_the_amendment_asks() {
    let mut d = deploy();
    let goal = d.work(&GOAL, Ask::words("Add one.md").file("one.md", "one"));
    d.next(Who::Charter("implementer"), Act::Ask("Which file?"));
    d.next(Who::Charter("implementer"), Act::Deliver(vec![("two.md", "two")]));
    d.next(Who::Charter("goal"), Act::Decide { kind: "dependency", question: "Which file?", options: &["one", "two"] });
    d.run_until_quiet();
    let [change, ..] = d.children(goal)[..] else { panic!("the goal's change") };
    assert!(!read(&d, b"Add two.md instead"));
    d.amend(change, "Add two.md instead");
    d.run_until_quiet();
    let needs = d.needs();
    let [need] = needs.as_slice() else { panic!("the card waits: {needs:?}") };
    d.answer(need, "two");
    d.run_until_quiet();
    assert!(read(&d, b"Add two.md instead"), "the producer's next brief carries the amended words");
    let view = d.task(goal);
    assert!(matches!(view.phase, PhaseLine::Ended) && view.done, "the goal ended done: {:?}", view.phase);
    assert_eq!(d.file(b"main", b"two.md").as_deref(), Some(b"two".as_slice()), "the amended change landed");
    assert_eq!(d.file(b"main", b"one.md"), None);
}
