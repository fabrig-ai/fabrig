//! A question with lines and non-ASCII words reaches the person as it was asked, and their answer, lines and
//! non-ASCII words alike, reaches the asker whole.
//!
//! A port of the engine's half of the client world's `question::question_and_answer_keep_utf8_and_lines_at_the_receiving_bound`.
//! The port drops the client's text bound (a step test of `temper-client-domain` sends an answer at it) and the
//! pages that draw the lines (step tests of `temper-client-view`): it reads the card's words and the answer the
//! asker was given.
use temper_engine_kit::{Act, Ask, CHANGE, NeedKind, Who, deploy};

const QUESTION: &str = "Café <&>?\nKeep the fallback?";
const ANSWER: &str = "Oui — café.\nKeep the fallback: yes.";

#[test]
fn an_answer_keeps_its_lines_and_utf8_words_whole() {
    let mut d = deploy();
    let change = d.work(&CHANGE, Ask::words("Add a file").file("added.md", "one"));
    d.next(Who::Charter("implementer"), Act::Ask(QUESTION));
    d.run_until_quiet();
    let needs = d.needs();
    let [need] = needs.as_slice() else { panic!("one need: {needs:?}") };
    assert_eq!(need.kind, NeedKind::Card);
    let asked = d.asked()[0];
    assert_eq!(
        d.question(asked.to, asked.question).words.as_ref(),
        QUESTION.as_bytes(),
        "the question keeps its lines"
    );
    assert!(
        need.words.ends_with(QUESTION.as_bytes()),
        "the card asks it whole: {:?}",
        String::from_utf8_lossy(&need.words)
    );
    d.answer(need, ANSWER);
    d.run_until_quiet();
    assert_eq!(d.question(asked.to, asked.question).answer.as_deref(), Some(ANSWER.as_bytes()));
    assert!(d.task(change).done, "the change went on: {:?}", d.task(change).result);
}
