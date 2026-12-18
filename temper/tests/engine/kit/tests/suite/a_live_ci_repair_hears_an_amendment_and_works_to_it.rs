//! A change amended while its CI repair works: the running repair is told of the amendment, its task now
//! directs it to the amended words, and once it goes on it delivers and the change lands.
//!
//! A port of `delegate_amendment.rs`'s `a_live_ci_repair_hears_the_amendment_and_its_next_brief_uses_it`.
//!
//! The port drops the repair's exact spec (its opening, failure line and context), the message numbers and the
//! amendment's delivery by number to the live run: the run's words and the repair's page are what it reads. The
//! goal's run, which would amend for a goal's change, is running only while the goal waits on nothing, so the
//! person amends the change, as the page does. It leaves the repair unanswered while the amendment lands and
//! lets it go on after, in place of parking it for a next brief: a parked run with nothing to wait on is woken
//! at once, before any amendment could reach it. `an_amendment_keeps_the_repairs_question_open_until_its_answer`
//! goes with `an_amended_change_keeps_its_producers_question_open_until_answered`: a repair's question is
//! answered by its change at once, so only a producer's stays open.
use temper_engine_kit::{Act, Ask, CHANGE, D, Who, deploy};

const AMENDED: &str = "Add first.md, without its second heading";

fn read(d: &D, words: &str) -> bool {
    d.told(Who::Charter("implementer"))
        .iter()
        .any(|told| told.windows(words.len()).any(|part| part == words.as_bytes()))
}

#[test]
fn a_live_ci_repair_hears_an_amendment_and_works_to_it() {
    let mut d = deploy();
    let change = d.work(&CHANGE, Ask::words("Add first.md").file("first.md", "one"));
    d.ci_fails(change, 1);
    d.next(Who::Task(change), Act::Deliver(vec![("first.md", "one")]));
    d.next(Who::Task(change), Act::Wait);
    d.run_until_quiet();
    assert!(!read(&d, "was amended"));
    d.amend(change, AMENDED);
    d.run_until_quiet();
    assert!(read(&d, "was amended to spec revision 1"), "the running repair was told of the amendment");
    let words = d.repair_words(change).expect("the change asked for a repair");
    assert!(String::from_utf8_lossy(&words).ends_with(AMENDED), "the repair's task directs it to the amended words");
    d.resume(change);
    d.run_until_quiet();
    assert!(d.task(change).done, "the change landed: {:?}", d.task(change).result);
    assert_eq!(d.file(b"main", b"first.md").as_deref(), Some(b"one".as_slice()), "its file is in main");
}
