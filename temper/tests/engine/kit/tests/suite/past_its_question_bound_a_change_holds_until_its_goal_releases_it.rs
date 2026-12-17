//! Past its question bound a change holds, naming the spent questions; its goal releases it and the question
//! the change holds passes up and is answered.
//!
//! A port of `questions.rs`'s `past_its_bound_the_change_holds_naming_the_question` and
//! `released_it_passes_the_question_up`. The port drops the hold's change state and cause, the hold's reply in
//! the goal's inbox, the open question's standing and the taken count: it reads the hold as the change's page
//! shows it (its page puts "Its procedure asked for a decision:" before the account), and the second question's
//! answer as its page shows it. The goal is the kit's default goal, which
//! releases a change held for spent questions, where the original drives the release by hand.
use temper_engine_kit::{Act, Ask, GOAL, Who, deploy_with};

#[test]
fn past_its_question_bound_a_change_holds_until_its_goal_releases_it() {
    let mut d = deploy_with(|limits| limits.questions = Some(1));
    let goal = d.work(&GOAL, Ask::words("Add a file").file("added.md", "one"));
    d.next(Who::Charter("implementer"), Act::Ask("May I add the file?"));
    d.next(Who::Charter("implementer"), Act::Ask("Second question: should the scope widen?"));
    let find_hold = |d: &mut temper_engine_kit::D| {
        let change = d.children(goal).first().copied()?;
        d.task(change).hold.map(|hold| (change, hold))
    };
    let mut seen = None;
    d.run_until("the change holds", |d| {
        seen = find_hold(d);
        seen.is_some()
    });
    let (change, hold) = seen.expect("the change is held");
    let words = String::from_utf8_lossy(&hold);
    assert!(words.contains("its questions are spent: 1 of 1 taken"), "the hold's words: {words}");
    d.run_until_quiet();
    assert!(d.task(goal).done, "the goal ended done: {:?}", d.task(goal).result);
    let &[first, second] = d.asked() else { panic!("two questions asked: {:?}", d.asked()) };
    let first = d.question(first.to, first.question);
    assert_eq!(first.answer.as_deref(), Some(b"Proceed".as_slice()));
    let second = d.question(second.to, second.question);
    assert_eq!(second.words.as_ref(), b"Second question: should the scope widen?");
    assert_eq!(second.answer.as_deref(), Some(b"Proceed".as_slice()), "the change {change}'s second question");
    assert_eq!(d.file(b"main", b"added.md").as_deref(), Some(b"one".as_slice()));
}
