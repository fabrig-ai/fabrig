//! A goal's landing amended while its CI repair works: the closer's landing has no producer, so the running repair
//! is told of the amendment, its task now directs it to the amended words, and once it goes on it delivers and the
//! goal lands.
//!
//! A port of `closer_questions.rs`'s `a_closers_landing_amends_its_live_ci_repair_without_a_producer`. The port
//! drops the brief's exact text, the message numbers, the wait for the forge's rate window and the absence of a
//! producer under the landing, and the amendment goes in as a person's, as `a_live_ci_repair_hears_an_amendment_and_works_to_it`
//! has it for a change.
use jig_domain_core::documents::PhaseLine;
use temper_engine_kit::{Act, Ask, D, GOAL, Who, deploy_closing};

const AMENDED: &str = "Add added.md, without its second heading";

/// The goal's landing, once it exists: the closer's second delegate, after the close.
fn landing_of(d: &mut D, goal: u64) -> Option<u64> {
    let [_, closer] = d.children(goal)[..] else { return None };
    let [_, landing] = d.children(closer)[..] else { return None };
    Some(landing)
}

fn read(d: &D, words: &str) -> bool {
    d.told(Who::Charter("implementer"))
        .iter()
        .any(|told| told.windows(words.len()).any(|part| part == words.as_bytes()))
}

#[test]
fn a_live_landing_repair_hears_an_amendment_and_works_to_it() {
    let mut d = deploy_closing();
    let goal = d.work(&GOAL, Ask::words("Add a file").file("added.md", "one"));
    d.run_until("the landing", |d| landing_of(d, goal).is_some());
    let landing = landing_of(&mut d, goal).expect("the goal's landing");
    d.ci_fails(landing, 1);
    d.next(Who::Task(landing), Act::Wait);
    d.push(b"main", "beside.md", "main moves");
    d.run_until_quiet();
    assert!(!read(&d, "was amended"));
    d.amend(landing, AMENDED);
    d.run_until_quiet();
    assert!(read(&d, "was amended to spec revision 1"), "the running repair was told of the amendment");
    let words = d.repair_words(landing).expect("the landing asked for a repair");
    assert!(String::from_utf8_lossy(&words).ends_with(AMENDED), "the repair's task directs it to the amended words");
    d.resume(landing);
    d.run_until_quiet();
    let view = d.task(goal);
    assert!(matches!(view.phase, PhaseLine::Ended) && view.done, "the goal ended done: {:?}", view.result);
    assert_eq!(d.file(b"main", b"added.md").as_deref(), Some(b"one".as_slice()), "its file is in main");
}
