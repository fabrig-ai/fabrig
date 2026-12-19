//! A chat's run writes a note; its person corrects it and the run, asked again, recalls the corrected note.
//!
//! Carries the intent of `root_routes.rs`'s `a_note_written_corrected_by_a_person_and_recalled_is_durable`, which
//! stays for the restart: a reasked write is answered from its settled answer and writes no second note.
use temper_engine_kit::{Act, Ask, CHAT, CallAnswer, Who, Whose, deploy, recall_note, write_note};

#[test]
fn a_note_written_corrected_by_a_person_and_recalled() {
    let mut d = deploy();
    let chat = d.work(&CHAT, Ask::words("Keep what we learn"));
    d.run_until_quiet();
    d.next(Who::Task(chat), Act::Call(vec![write_note(chat, "original", "first body")]));
    d.tell(chat, "Write it down");
    d.run_until_quiet();
    let owner = d.owner();
    let [note] = d.notes(owner, Whose::Goal(chat)).try_into().expect("one note was written");
    assert_eq!(note.body.as_ref(), b"first body");
    d.correct_note(owner, &note, "corrected", "second body").expect("the person corrects the note");
    d.next(Who::Task(chat), Act::Call(vec![recall_note(note.name)]));
    d.tell(chat, "Read it back");
    d.run_until_quiet();
    let CallAnswer::NoteRecalled { entries, more: false } = &d.called()[1].answer else { panic!("{:?}", d.called()) };
    let [recalled] = entries.as_ref() else { panic!("one note recalled: {entries:?}") };
    assert_eq!((recalled.revision, recalled.body.as_ref()), (2, b"second body".as_slice()));
}
