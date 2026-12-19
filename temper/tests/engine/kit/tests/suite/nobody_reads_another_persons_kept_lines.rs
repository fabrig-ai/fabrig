//! A line kept about one person is read, corrected and deleted by that person alone.
//! Carries `configuring/remembering.rs`'s `nobody_reads_another_persons_lines`.
use temper_engine_kit::{Act, Who, Whose, deploy, remember};

#[test]
fn nobody_reads_another_persons_kept_lines() {
    let mut d = deploy();
    let owner = d.owner();
    let member = d.sign_in_person("q");
    d.next(Who::Charter("ask-temper"), Act::Call(vec![remember("I want short answers.")]));
    d.asking_chat("Explain how our work runs");
    let [line] = d.notes(owner, Whose::Person(owner)).try_into().expect("one line kept");
    assert_eq!(d.notes(member, Whose::Person(owner)), [], "the member lists none of the owner's lines");
    d.correct_note(member, &line, "Q's correction", "").expect_err("the member corrects nothing");
    d.delete_note(member, &line).expect_err("the member deletes nothing");
    assert_eq!(d.notes(owner, Whose::Person(owner)), [line], "the owner's line stands as it was");
}
