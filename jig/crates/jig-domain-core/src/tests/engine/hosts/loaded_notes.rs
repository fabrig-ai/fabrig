//! A host's loaded note is checked inline, after call take-up.

use super::{RUN, admit_staged, assigned, step};
use crate::Limits;
use crate::engine::{
    self, Class, Engine, Event, Peer, Request,
    host::{Assemble, Hosting, LoadedNote},
};
use crate::test_access;
use jig_domain_notes as notes;
use skein_lib::{Env, ReplyTo, Token};

const NOTE: u64 = 3;
const REVISION: u32 = 1;

fn recall(engine: &mut Engine, env: &Env<Limits>, attempt: Token, entry: Option<Box<notes::Entry>>) -> LoadedNote {
    let (to, key) = admit_staged(engine, env, attempt, b"settings note");
    let token = to.into_token();
    let event = Event::Hosting(Hosting::RecallLoadedNote {
        to: ReplyTo::new(token),
        task: key.task,
        attempt: key.attempt,
        name: NOTE,
        revision: REVISION,
        entry,
    });
    assert_eq!(engine::class(&event), Class::Taken);
    let mut out = step(engine, env, event);
    let Some(Request::Now(Peer::Hosting(Assemble::LoadedNote { to, recall }))) = out.pop() else {
        panic!("the checked recall replies in its own step: {out:?}");
    };
    assert_eq!(to.into_token(), token);
    assert!(out.is_empty());
    recall
}

#[test]
fn a_loaded_note_missing_from_the_store_is_reported_missing() {
    let (mut engine, env, attempt) = assigned();
    assert_eq!(recall(&mut engine, &env, attempt, None), LoadedNote::Missing);
}

#[test]
fn a_loaded_note_in_another_project_is_inaccessible() {
    let (mut engine, env, attempt) = assigned();
    let mut entry = super::super::entry(NOTE);
    let calling_project = test_access::core(&engine).tasks.task(RUN.raw()).expect("calling task").project;
    entry.scope = notes::Scope::Project { project: calling_project + 1 };
    assert!(notes::valid_entry(&entry, &env.limits.notes), "only the scope's visibility should refuse the note");
    assert_eq!(recall(&mut engine, &env, attempt, Some(Box::new(entry))), LoadedNote::Inaccessible);
}

#[test]
fn a_loaded_note_at_another_revision_reports_that_revision() {
    let (mut engine, env, attempt) = assigned();
    let mut entry = super::super::entry(NOTE);
    entry.revision = REVISION + 1;
    assert_eq!(recall(&mut engine, &env, attempt, Some(Box::new(entry))), LoadedNote::Moved { revision: REVISION + 1 });
}

#[test]
fn a_loaded_note_at_the_expected_revision_returns_the_entry() {
    let (mut engine, env, attempt) = assigned();
    let entry = Box::new(super::super::entry(NOTE));
    assert_eq!(recall(&mut engine, &env, attempt, Some(entry.clone())), LoadedNote::Entry(entry));
}
