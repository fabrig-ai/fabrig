//! A person deletes a note only from the scope it is in: from another scope it has moved from what they saw.
//!
//! Carries the scope rule of `root_routes.rs`'s `a_person_deletes_a_note_only_in_its_authorized_scope_and_after_commit`,
//! which stays for the commit barrier: the person's answer waits for the commit that removes the note.
use temper_engine_kit::{Act, Ask, CHAT, NoteScope, Who, deploy, write_note};

#[test]
fn a_person_deletes_a_note_only_in_their_scope() {
    let mut d = deploy();
    let chat = d.work(&CHAT, Ask::words("Keep what we learn"));
    d.run_until_quiet();
    d.next(Who::Task(chat), Act::Call(vec![write_note(chat, "hint", "body")]));
    d.tell(chat, "Write it down");
    d.run_until_quiet();
    let [note] = d.goal_notes(chat).try_into().expect("one note was written");
    let owner = d.owner();
    d.delete_note(owner, &note, NoteScope::Project).expect_err("a note of the goal is not the project's");
    assert_eq!(d.goal_notes(chat), std::slice::from_ref(&note), "the refusal kept the note");
    d.delete_note(owner, &note, NoteScope::Goal { goal: chat }).expect("the person deletes it from its scope");
    assert_eq!(d.goal_notes(chat).len(), 0);
    assert_eq!(d.goal_notes(chat), []);
}
