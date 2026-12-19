//! An asking chat reads and changes the list of the person it asks for, and no other: where another person kept a
//! line, the chat of a person who kept none reads none, and its call to change line 1 changes nothing.
//!
//! The rest of the world's `nobody_reads_another_persons_lines` (what a person reads, corrects and deletes of
//! another's lines) is carried by `nobody_reads_another_persons_kept_lines`; the words of a refused `remember` call
//! are `temper-engine-smith`'s (`remember_answers_say_what_changed_or_why_not`).
use temper_engine_kit::{Act, Role, Who, Whose, deploy, remember, remember_change};

#[test]
fn an_asking_chat_reads_and_changes_only_its_own_persons_list() {
    let mut d = deploy();
    let owner = d.owner();
    let ada = d.sign_in_person("ada");
    d.give_role(ada, Role::Owner);
    d.next(Who::Charter("ask-temper"), Act::Call(vec![remember("I want short answers.")]));
    d.asking_chat("Explain how our work runs");
    let kept = d.notes(owner, Whose::Person(owner));
    assert_eq!(kept.len(), 1, "the owner kept one line");

    d.next(Who::Charter("ask-temper"), Act::Call(vec![remember_change(1, "Ada wants long answers.")]));
    let theirs = d.asking_chat_as(ada, "Explain how our work runs");
    assert_eq!(d.preferences(theirs).as_deref(), Some("None kept.\n"), "the chat reads its own person's list");
    assert!(d.notes(ada, Whose::Person(ada)).is_empty(), "the call to change a line they never kept made none");
    assert_eq!(d.notes(owner, Whose::Person(owner)), kept, "the owner's line stands as it was");
}
