//! A document survives the note row, scoped read and recall (domain/engine/briefs.md, 2).
use super::{World, action, core, note_setup, notes};
use jig_core_world::reads::{Parties, ask, latest};
use jig_domain_contract::ops;
use jig_domain_core::reads;
use skein_lib::List;

#[test]
fn a_documents_whole_body_reads_back() {
    // jig/docs/design/domain/engine/briefs.md, 2: standard's document body.
    const BODY_BYTES: usize = 65_536;
    // A box's generic document text can be smaller than a note body.
    const BOX_TEXT_BYTES: u32 = 128;
    let standard = jig_protocol_config::stock().core;
    let body = vec![b'x'; BODY_BYTES];
    let description = vec![b't'; standard.notes.description_bytes.try_into().expect("description size")];
    // Standard and a box's smaller generic text bound both carry the note whole.
    for text_bytes in [standard.documents.text_bytes, BOX_TEXT_BYTES] {
        let mut setup = note_setup(129);
        setup.limits.engine.notes.body_bytes = standard.notes.body_bytes;
        setup.limits.engine.notes.description_bytes = standard.notes.description_bytes;
        setup.limits.engine.call_answer_bytes = standard.call_answer_bytes;
        setup.limits.engine.load_bytes = standard.load_bytes;
        setup.limits.engine.documents.text_bytes = text_bytes;
        let mut world = World::new(setup);
        world.reads = Some(Parties::new(world.store.applied));
        let key = world.call_key(1);
        action(
            &mut world,
            1,
            ops::Op::Note {
                entry: notes::New {
                    name: 0,
                    scope: notes::Scope::Project { project: 1 },
                    description: description.as_slice().into(),
                    body: body.as_slice().into(),
                    references: List::with_capacity(0),
                    author: notes::Author::Task { task: key.task, attempt: key.attempt },
                },
                recalled: None,
                headline: None,
                records: Box::new([]),
            },
        );
        let core::CallPart::NoteWritten { name, revision: 1, .. } = world.answers.last().expect("written answer").2
        else {
            panic!("document write was not admitted");
        };
        ask(
            &mut world,
            1,
            reads::Read::ScopedNotes { scope: notes::Scope::Project { project: 1 }, description: None, from: None },
        );
        let reads::Answer::Page(page) = latest(&world) else { panic!("scoped notes page") };
        assert_eq!(page.rows.len(), 1, "whole note row fits the load");
        let reads::PageRow::Note(note) = page.rows.get(0).expect("whole note row") else { panic!("note document") };
        assert_eq!(note.body.bytes.len(), BODY_BYTES, "whole document body");
        assert_eq!(note.body.bytes.as_ref(), body);
        assert!(!note.body.cut);
        assert_eq!(note.description.bytes.as_ref(), description);
        assert!(!note.description.cut);
        assert!(page.next.is_none());
        world.run_read_at(
            2,
            core::reads::Standing::Itself,
            core::reads::Read::Recall { by: notes::Recall::Name { name }, page: 0 },
        );
        let core::CallPart::NoteRecalled { entries, more: false } = &world.answers.last().expect("recall answer").2
        else {
            panic!("document recall was not answered");
        };
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].body.as_ref(), body);
    }
}

#[test]
fn a_note_built_in_parts_is_recalled_and_read_whole() {
    const PART_BYTES: usize = 8192;
    let standard = jig_protocol_config::stock().core;
    let mut setup = note_setup(130);
    setup.limits.engine.call_records = 4;
    setup.limits.engine.notes.body_bytes = standard.notes.body_bytes;
    setup.limits.engine.call_answer_bytes = standard.call_answer_bytes;
    setup.limits.engine.load_bytes = standard.load_bytes;
    let mut world = World::new(setup);
    world.reads = Some(Parties::new(world.store.applied));
    let mut body = Vec::new();
    let mut name = 0;
    for revision in 1..=3 {
        let part = vec![b'a' + u8::try_from(revision).expect("three parts"); PART_BYTES];
        assert!(part.len() < usize::try_from(standard.call_answer_bytes).expect("call bound"));
        let entry = notes::New {
            name,
            scope: notes::Scope::Project { project: 1 },
            description: b"draft".as_slice().into(),
            body: part.as_slice().into(),
            references: List::with_capacity(0),
            author: notes::Author::Task { task: 0, attempt: 0 },
        };
        let call = if revision == 1 {
            ops::Op::Note { entry, recalled: None, headline: None, records: Box::new([]) }
        } else {
            ops::Op::NoteLines {
                entry,
                recalled: revision - 1,
                range: notes::LineRange { first: revision, remove: 0, join: false },
                headline: None,
                records: Box::new([]),
            }
        };
        action(&mut world, revision, call);
        if !body.is_empty() {
            body.push(b'\n');
        }
        body.extend_from_slice(&part);
        let core::CallPart::NoteWritten { name: written, revision: saved, lines, .. } =
            world.answers.last().expect("written part").2
        else {
            panic!("part was not written")
        };
        assert_eq!(saved, revision);
        assert_eq!(lines, revision);
        if revision == 1 {
            name = written;
        } else {
            assert_eq!(written, name);
        }
    }
    assert!(body.len() >= 2 * PART_BYTES);
    world.run_read_at(
        4,
        core::reads::Standing::Itself,
        core::reads::Read::Recall { by: notes::Recall::Name { name }, page: 0 },
    );
    let core::CallPart::NoteRecalled { entries, more: false } = &world.answers.last().expect("recall whole").2 else {
        panic!("recall answer")
    };
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].revision, 3);
    assert_eq!(&*entries[0].body, body);
    ask(
        &mut world,
        1,
        reads::Read::ScopedNotes { scope: notes::Scope::Project { project: 1 }, description: None, from: None },
    );
    let reads::Answer::Page(page) = latest(&world) else { panic!("scoped notes page") };
    assert_eq!(page.rows.len(), 1);
    let reads::PageRow::Note(note) = page.rows.get(0).expect("whole note") else { panic!("note row") };
    assert_eq!(note.revision, 3);
    assert_eq!(&*note.body.bytes, body);
    assert!(!note.body.cut);
    assert!(page.next.is_none());
}
