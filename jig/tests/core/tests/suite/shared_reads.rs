//! Party and run reads share their input and answer vocabulary (domain/operations.md, 4).

use crate::settings_support as support;
use jig_core_world::world::{Setup, World};
use jig_domain_core::engine::host::Assemble;
use jig_domain_core::{
    self as core,
    engine::{self, Peer, host},
    reads::{Answer, Read, Reader, RunReadKind, Standing, TaskTextField, Why},
};
use jig_domain_notes as notes;
use jig_domain_people as people;
use jig_test_domain as root;
use skein_lib::{Duration, Queue, ReplyTo, Token};

fn step(world: &mut World, input: core::Event) -> Queue<core::Request> {
    let cap = world.env().limits.engine.call_answer_bytes;
    step_with_answer_cap(world, input, cap)
}

fn step_with_answer_cap(world: &mut World, input: core::Event, cap: u32) -> Queue<core::Request> {
    let env = world.env();
    let mut out = Queue::uncapped();
    let limits = core::Limits { call_answer_bytes: cap, ..env.limits.engine };
    engine::step(world.domain.engine_mut(), &env.with(limits), input, &mut out);
    out
}

pub(super) fn related_text(world: &mut World, input: core::Event, expected: core::CallKey) -> (ReplyTo, Answer) {
    let mut out = step(world, input);
    let Some(core::Request::Now(Peer::Hosting(Assemble::Read {
        to,
        key,
        kind: RunReadKind::RelatedTaskText,
        answer,
        ..
    }))) = out.pop()
    else {
        panic!("immediate related task answer: {out:?}");
    };
    assert_eq!(key, expected);
    assert!(out.is_empty(), "a live read emits no write or load");
    (to, *answer)
}

#[test]
fn related_task_text_matches_on_the_hosts_port_and_from_the_root() {
    const COMPLETION: u32 = 20;
    const ROOT_REPLY: Token = Token::new(800);
    const CHANNEL: host::Channel = host::Channel(Token::new(7));
    const TOOL: &[u8] = b"read_task";
    let mut world = World::new(Setup { seed: 177, ..Setup::default() });
    world.hold_procedures = true;
    world.delegate();
    let task = world.procedure.expect("related delegate");
    let key = world.call_key(COMPLETION);
    assert_ne!(task, key.task);
    let read = Read::RelatedTaskText { task, field: TaskTextField::Specification, from: 0, room: 80 };
    let applied = world.store.applied;
    let (_, from_root) = related_text(
        &mut world,
        core::Event::Hosting(host::Hosting::Read {
            reader: Reader::Run { to: ReplyTo::new(ROOT_REPLY), key, standing: Standing::Itself },
            read: read.clone(),
        }),
        key,
    );
    let (to, from_host) = related_text(
        &mut world,
        core::Event::Host(
            CHANNEL,
            host::In::Call(Box::new(host::Call {
                run: Token::new(key.task),
                attempt: Token::new(key.attempt),
                name: b"one related task read".as_slice().into(),
                tool: TOOL.into(),
                input: Box::new([]),
                writes: false,
                deadline: Duration::from_secs(1),
                decoded: host::Decoded::Read {
                    completion: key.completion,
                    position: key.position,
                    standing: Standing::Itself,
                    read,
                },
            })),
        ),
        key,
    );
    assert_eq!(from_root, from_host);
    let Answer::RelatedTaskText(text) = from_host else { panic!("related text") };
    let text = text.expect("read direct delegate");
    assert_eq!(text.task, task);
    assert_eq!(text.words.field, TaskTextField::Specification);
    assert!(!text.words.bytes.is_empty());
    let mut out = step(
        &mut world,
        core::Event::Hosting(host::Hosting::Answered {
            to,
            answer: Some(core::SettledCall {
                serial: 0,
                tool: TOOL.into(),
                answer: core::SettledAnswer::Host { error: false, body: text.words.bytes },
            }),
        }),
    );
    assert!(matches!(
        out.pop(),
        Some(core::Request::Now(Peer::Host(CHANNEL, host::Down::Relayed { answer: Some(_), .. })))
    ));
    assert!(out.is_empty());
    assert_eq!(world.store.applied, applied);
    world.broken();
}

#[test]
fn related_task_text_has_the_same_received_questions_as_its_document() {
    use crate::wait_bounds::{ReceivedQuestions, question_document, received_questions_world};
    let ReceivedQuestions { mut world, holder: (task, attempt), .. } = received_questions_world();
    let document = question_document(&world, task, world.env().limits.engine.documents.lines);
    let key = core::CallKey { task, attempt, completion: 20, position: 0 };
    let (_, answer) = related_text(
        &mut world,
        core::Event::Hosting(host::Hosting::Read {
            reader: Reader::Run { to: ReplyTo::new(Token::new(800)), key, standing: Standing::Itself },
            read: Read::RelatedTaskText { task, field: TaskTextField::Specification, from: 0, room: 80 },
        }),
        key,
    );
    let Answer::RelatedTaskText(text) = answer else { panic!("related text") };
    let text = text.expect("read its own task");
    assert_eq!(document.received_count, 2);
    assert_eq!(text.received_count, document.received_count);
    assert_eq!(text.received.as_ref(), document.received.as_slice());
    world.broken();
}

#[test]
fn a_run_task_text_uses_the_named_room_up_to_the_engine_cap() {
    const CAP: u32 = 8;
    let mut world = World::new(Setup { seed: 177, ..Setup::default() });
    world.hold_procedures = true;
    world.delegate();
    let task = world.procedure.expect("related delegate");
    let key = world.call_key(20);
    for (room, bytes) in [(3, 3), (CAP, CAP), (CAP + 1, CAP)] {
        let mut out = step_with_answer_cap(
            &mut world,
            core::Event::Hosting(host::Hosting::Read {
                reader: Reader::Run { to: ReplyTo::new(Token::new(800)), key, standing: Standing::Itself },
                read: Read::RelatedTaskText { task, field: TaskTextField::Specification, from: 0, room },
            }),
            CAP,
        );
        let Some(core::Request::Now(Peer::Hosting(Assemble::Read {
            answer, kind: RunReadKind::RelatedTaskText, ..
        }))) = out.pop()
        else {
            panic!("task read: {out:?}");
        };
        let Answer::RelatedTaskText(text) = *answer else { panic!("task text: {answer:?}") };
        let text = text.expect("read direct delegate");
        assert_eq!(text.words.bytes.len(), usize::try_from(bytes).unwrap(), "requested room {room}");
        assert!(out.is_empty());
    }
    world.broken();
}

#[test]
fn a_run_setting_without_a_revision_reads_the_newest() {
    let (mut world, signed, _) = support::proposing_run(true);
    let set = support::run_charter(&world, b"Newest instructions");
    let setting = set.setting;
    support::changed(&support::change(&mut world, signed, 105, 1, Box::new([set])), 2);
    for (completion, revision, expected) in [(22, 1, 1), (23, 2, 2), (24, 0, 2)] {
        world.run_read_at(
            completion,
            Standing::Itself,
            Read::Setting { setting, revision, project: None, proposal: None },
        );
        let (_, _, answer) = world.settings_answers.pop().expect("run setting");
        let Answer::Setting(document) = answer else { panic!("setting at {revision}: {answer:?}") };
        assert_eq!((document.setting, document.revision), (setting, expected));
    }
    world.broken();
}

#[test]
fn a_run_and_a_party_receive_the_same_revision_answer() {
    const NUMBER: u32 = 1;
    let (mut world, signed, _) = support::proposing_run(true);
    let read = Read::Revision { number: NUMBER };
    let expected = support::read(&mut world, signed, read.clone());
    let Answer::Revision(revision) = &expected else { panic!("party revision") };
    assert!(
        matches!(revision.as_ref(), core::reads::RevisionAnswer::Revision { revision, .. } if revision.head.number == NUMBER)
    );
    let applied = world.store.applied;
    world.run_read_at(25, Standing::Itself, read);
    let (_, _, from_run) = world.settings_answers.pop().expect("run revision");
    assert_eq!(from_run, expected);
    assert_eq!(world.store.applied, applied);
    world.broken();
}

#[test]
fn a_requester_read_takes_the_loss_of_its_requesters_project_role() {
    let (mut world, signed, project) = super::person_reads::requester_world();
    let read = Read::Project { project };
    world.person_read(read.clone());
    let (_, key, first) = world.person_answers.pop().expect("visible project");
    assert!(matches!(first, Answer::Document(_)));
    world.send(jig_test_domain::test_support::drive(jig_test_domain::test_support::people_input(
        people::Event::Roles { project, holdings: Box::new([]) },
    )));
    assert_eq!(support::read(&mut world, signed, read.clone()), Answer::None(Why::Unknown));
    world.person_read(read);
    let (_, repeated, answer) = world.person_answers.pop().expect("refused project");
    assert_eq!(repeated, key);
    assert_eq!(answer, Answer::None(Why::Unknown));
    world.broken();
}

#[test]
fn recall_replays_the_record_without_loading_notes_again() {
    const COMPLETION: u32 = 31;
    const BODY: &[u8] = b"words from the note";
    let mut world = super::stories::note_world(121, jig_domain_authority::Scopes::PROJECT);
    let write = br#"{"scope":{"kind":"project","project":1},"description":"status","body":"words from the note"}"#;
    world.tool_call_at(30, b"note", write, true);
    let core::CallPart::NoteWritten { name, .. } = world.answers.last().expect("note written").2 else {
        panic!("note write: {:?}", world.answers.last());
    };
    let recall = format!(r#"{{"kind":"name","name":{name}}}"#);
    world.tool_call_at(COMPLETION, b"recall", recall.as_bytes(), true);
    let (_, key, part) = world.answers.last().expect("recorded recall");
    let core::CallPart::NoteRecalled { entries, more: false } = part else { panic!("recall: {part:?}") };
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].body.as_ref(), BODY);
    let key = *key;
    let part = part.clone();
    let stored = world.store.rows.get(&root::Key::Core(core::Key::Core(core::CoreKey::Call(key))));
    assert!(matches!(stored, Some(root::Record::Core(core::Record::Core(core::CoreRecord::Call(record))))
        if record.part == part && record.settled.is_some()));
    let retry = Token::new(900);
    let mut out = step(
        &mut world,
        core::Event::Hosting(host::Hosting::Read {
            reader: Reader::Run { to: ReplyTo::new(retry), key, standing: Standing::Itself },
            read: Read::Recall { by: notes::Recall::Name { name }, page: 0 },
        }),
    );
    let Some(core::Request::Held(Peer::Hosting(Assemble::Answer { to: echoed, key: repeated, part: replay, .. }))) =
        out.pop()
    else {
        panic!("replayed answer, not a notes load");
    };
    assert_eq!((echoed, repeated, replay), (ReplyTo::new(retry), key, part));
    assert!(out.is_empty(), "replay does not load notes or write another record");
    world.broken();
}
