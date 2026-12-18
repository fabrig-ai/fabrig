//! A person's answer to a change's question, given after they made the change wait for a sibling, reaches the
//! producer once the sibling has landed, and the change then lands after it.
//!
//! A port of `questions.rs`'s `an_answer_with_a_new_dependency_waits_for_it_to_land` and `goal_questions.rs`'s
//! `an_answer_that_adds_a_dependency_waits_for_it`. The port drops the held answer's stands, its notice to the
//! requester, the producer's missing resumption and the merge counts: it reads the question's page (no answer
//! until the sibling ended) and the files in main. A person's two changes take the place of the goal's, since
//! the kit's goal never amends.
use temper_engine_kit::{Act, Ask, CHANGE, NeedKind, Who, deploy};

#[test]
fn an_answer_that_adds_a_dependency_waits_for_it_to_land() {
    let mut d = deploy();
    let sibling = d.work(&CHANGE, Ask::words("Prerequisite").file("pre.md", "ready"));
    let change = d.work(&CHANGE, Ask::words("Dependent").file("dep.md", "done"));
    d.next(Who::Task(sibling), Act::Ask("Is the prerequisite wanted?"));
    d.next(Who::Task(change), Act::Ask("May I go on?"));
    d.run_until_quiet();
    let needs = d.needs();
    let card = |task: u64| {
        let heading = format!("Change {task} asks");
        let cards: Vec<_> = needs.iter().filter(|need| need.words.starts_with(heading.as_bytes())).collect();
        let [card] = cards.as_slice() else { panic!("one card for change {task}: {needs:?}") };
        (*card).clone()
    };
    let (first, second) = (card(sibling), card(change));
    assert_eq!((first.kind, second.kind), (NeedKind::Card, NeedKind::Card));
    d.depend(change, sibling);
    d.answer(&second, "Yes");
    d.run_until_quiet();
    let asked = d.asked().iter().find(|asked| asked.to == change).copied().expect("the change's question");
    assert_eq!(d.question(asked.to, asked.question).answer, None, "the answer waits for the sibling");
    assert_eq!(d.file(b"main", b"dep.md"), None);
    d.answer(&first, "Yes");
    d.run_until_quiet();
    assert_eq!(d.file(b"main", b"pre.md").as_deref(), Some(b"ready".as_slice()), "the sibling landed");
    assert_eq!(d.question(asked.to, asked.question).answer.as_deref(), Some(b"Yes".as_slice()));
    assert_eq!(d.file(b"main", b"dep.md").as_deref(), Some(b"done".as_slice()), "then the change landed");
    assert!(d.task(change).done, "the change ended done: {:?}", d.task(change).result);
}
