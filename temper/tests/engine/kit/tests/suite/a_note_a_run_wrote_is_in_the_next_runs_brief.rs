//! A chat's run writes a note; the run the chat's person wakes next is briefed with the note's line.
//!
//! Carries the intent of `root_routes.rs`'s `a_new_runs_brief_carries_the_durable_note_index`, which seeded a note
//! row and started cold: a run's note is in the brief of the next run of its goal, and the brief names the note
//! by its description alone, not by its body.
use temper_engine_kit::{Act, Ask, CHAT, Who, Whose, deploy, recall_note, write_note};

#[test]
fn a_note_a_run_wrote_is_in_the_next_runs_brief() {
    let mut d = deploy();
    let chat = d.work(&CHAT, Ask::words("Keep what we learn"));
    d.run_until_quiet();
    d.next(Who::Task(chat), Act::Call(vec![write_note(chat, "a seeded hint", "the full text")]));
    d.tell(chat, "Write it down");
    d.run_until_quiet();
    let owner = d.owner();
    let [note] = d.notes(owner, Whose::Goal(chat)).try_into().expect("one note was written");
    d.next(Who::Task(chat), Act::Call(vec![recall_note(note.name)]));
    d.tell(chat, "Go on");
    d.run_until_quiet();
    let told = d.told(Who::Task(chat));
    let says = |words: &[u8], part: &[u8]| words.windows(part.len()).any(|window| window == part);
    assert!(told.iter().any(|words| says(words, b"a seeded hint")), "the next run's brief names the note: {told:?}");
    assert!(!told.iter().any(|words| says(words, b"the full text")), "the brief carries the note's line, not its body");
}
