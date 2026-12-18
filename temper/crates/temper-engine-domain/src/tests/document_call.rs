//! A document call finds the chat's document among its goal's notes and writes it by the revision it read
//! (temper/docs/design/domain/agent/ask-temper.md, 3).
use super::guides::ATTEMPT;
use super::host_ports::{PROJECT, arrival, claim_with_goal_notes, next};
use crate::{CallAnswer, DocumentAction, DocumentOutcome, DocumentRefusal, Domain, Event, Limits};
use crate::{Request, StoreInput, StoreRequest, Tool, Work};
use jig_domain_contract::ops::Op;
use jig_domain_core as core;
use jig_domain_notes as notes;
use skein_lib::{Env, List, Wall};

fn line(scope: &notes::Scope, name: u64, description: &[u8]) -> crate::Record {
    let line = notes::Line { scope: scope.clone(), name, description: description.into(), revision: 1 };
    crate::Record::Core(core::Record::Notes(notes::Record::Line(line)))
}

fn entry(scope: &notes::Scope, name: u64, description: &[u8], body: &[u8], revision: u32) -> crate::Record {
    crate::Record::Core(core::Record::Notes(notes::Record::Entry(notes::Entry {
        name,
        scope: scope.clone(),
        description: description.into(),
        body: body.into(),
        references: List::with_capacity(0),
        author: notes::Author::Party { party: 1 },
        revision,
        changed: Wall::EPOCH,
    })))
}

fn loaded(root: &mut Domain, env: &Env<Limits>, rows: Box<[crate::Record]>, more: Option<crate::Key>) {
    let request = next(root, env);
    let Request::Store(StoreRequest::Load { owner, .. }) = request else { panic!("a load: {request:?}") };
    crate::try_step(root, env, Event::Store(StoreInput::Loaded { owner, rows, next: more })).unwrap();
}

/// An append of section Two to a goal whose index first shows a working note, then `document`, read as
/// (description, body, revision): none where the goal has no document.
fn call(document: Option<(&[u8], &[u8], u32)>) -> (Domain, Env<Limits>, notes::Scope) {
    let (mut root, env, task) = claim_with_goal_notes();
    let scope = notes::Scope::Goal { project: PROJECT, goal: task };
    let tool = Tool::Document { action: DocumentAction::Append, body: b"## Two\nNew".as_slice().into() };
    crate::try_step(&mut root, &env, arrival(task, ATTEMPT, b"document", tool)).unwrap();
    let working = line(&scope, 1, b"work: settings");
    let more = crate::Key::Core(core::Key::Notes(notes::Key::Line { scope: scope.clone(), name: 1 }));
    loaded(&mut root, &env, Box::new([working]), Some(more));
    let Some((description, body, revision)) = document else {
        loaded(&mut root, &env, Box::new([]), None);
        return (root, env, scope);
    };
    loaded(&mut root, &env, Box::new([line(&scope, 2, b"Title")]), None);
    loaded(&mut root, &env, Box::new([entry(&scope, 2, description, body, revision)]), None);
    (root, env, scope)
}

#[test]
fn a_working_note_is_skipped_across_pages_and_a_persons_correction_is_what_is_written() {
    let (mut root, _env, scope) = call(Some((b"Corrected", b"# Corrected\n## One\nPerson\n", 3)));
    let Some(Work::Engine(core::Event::Hosting(core::engine::host::Hosting::Act { act, .. }))) = root.work.pop() else {
        panic!("the document's write")
    };
    let [Op::Note { entry, recalled, .. }] = act.ops.as_slice() else { panic!("one note write") };
    assert_eq!(entry.name, 2, "the working note is not the document");
    assert_eq!(entry.scope, scope);
    assert_eq!(entry.description.as_ref(), b"Corrected");
    assert_eq!(entry.body.as_ref(), b"# Corrected\n## One\nPerson\n\n## Two\nNew\n");
    assert_eq!(*recalled, Some(3), "the person's revision is the one written over");
}

#[test]
fn a_goal_with_only_working_notes_has_no_document() {
    let (mut root, env, _) = call(None);
    let Request::Worker(crate::WorkerRequest::Deliver(crate::Delivery::Host(host))) = next(&mut root, &env) else {
        panic!("the answer")
    };
    let crate::HostDelivery::Render { answer: CallAnswer::Document(documented), .. } = *host else {
        panic!("a document answer")
    };
    assert_eq!(documented.outcome, DocumentOutcome::Refused(DocumentRefusal::NoDocument));
    assert!(root.work.is_empty(), "nothing is written");
}
