//! A person's answer to a task asked of them, refused for the revision it was made against.
use crate::tests::fixtures;
use jig_client::contract as c;

#[test]
fn an_answer_to_a_changed_question_is_refused_naming_where_to_read_it_again() {
    let mut root = fixtures::signed_in(fixtures::PARTY);
    let call = root.submit(&["task", "answer", "41", "--rev", "6", "1", "blue"]);
    root.serve(call, c::ReadResult::Value(c::ReadValue::PersonTask(Box::new(fixtures::person_document()))));
    assert!(root.sends.contains_key(&call), "the engine decides whether the revision is the newest");
    let refusal = c::Refusal::Moved { now: c::Revision { value: 7 }, what: c::Moved::PersonTask };
    root.answered(call, c::Answer::Refused { refusal, at: None });
    let printed = root.answer(call).expect("the engine refused");
    assert_eq!(printed.status, 2);
    assert_eq!(printed.stderr.as_ref(), b"task answer: The object changed\nread again: task show 41\n");
}
