//! A question open past the change's stall holds nothing: the change waits for its answer, and the answer
//! reaches the question.
//!
//! A port of `questions.rs`'s `a_question_open_past_the_stall_holds_nothing`. The port drops the change row's
//! clock (its `since`, the stall begun again at the answer) and the queue window: it reads the change's page,
//! Needs you and the question's answer; it stops at the answer: after two stalls of fake time the kit's worker is
//! not handed the producer's next run, so the landing is not told.
use temper_engine_kit::{Act, Ask, CHANGE, NeedKind, Who, deploy};

#[test]
fn a_question_open_past_the_stall_holds_nothing() {
    let mut d = deploy();
    let change = d.work(&CHANGE, Ask::words("Add a file").file("added.md", "one"));
    d.next(Who::Charter("implementer"), Act::Ask("May I add the file?"));
    d.run_until_quiet();
    let stall = d.world().env.limits.forge.change_policy.stall;
    d.pass(stall.saturating_add(stall));
    assert_eq!(d.task(change).hold, None, "the change is not held for the time its question was open");
    let needs = d.needs();
    let [need] = needs.as_slice() else { panic!("the card is the only need: {needs:?}") };
    assert_eq!(need.kind, NeedKind::Card);
    d.answer(need, "Yes");
    d.run_until_quiet();
    assert_eq!(d.task(change).hold, None, "the change is still not held once answered");
    let asked = d.asked()[0];
    assert_eq!(d.question(asked.to, asked.question).answer.as_deref(), Some(b"Yes".as_slice()));
}
