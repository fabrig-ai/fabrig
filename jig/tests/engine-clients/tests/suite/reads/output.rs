//! Output reads against a scripted core, through native client exchanges.
use super::{Peer, core, fixtures, read_request, w};
use core::{documents, engine::party, reads};
use jig_client_protocol_wire::Record as _;
use jig_domain_core_vocabulary::{
    OutputChunk, OutputEnd, OutputEnding, OutputPart, OutputPipe, OutputProcess, OutputRun,
};
use jig_protocol_engine_clients::cursor_v2 as engine;
use skein_lib::{List, Reader, ReplyTo, Token, Wall};

const TASK: u64 = 7;
const ATTEMPT: u64 = 3;
const PROCESS: u32 = 2;
const STARTED_MS: u64 = 1_700_000_000_123;
const STARTED_NS: u64 = 1_700_000_000_123_000_000;
const ENDED_NS: u64 = 1_700_000_000_333_000_000;
const LENGTH: u64 = 4096;

fn begin(peer: &mut Peer, bearer: &[u8], read: &w::Read, expected: &reads::Read) -> (Token, ReplyTo) {
    let socket = peer.post(b"/jig/v1/read", read_request(read, w::VERSION), Some(bearer));
    let Some(party::In::Read { reader: reads::Reader::Party { reply, sign_in }, read }) = peer.take_party() else {
        panic!("the authenticated client read reaches the core");
    };
    assert_eq!(sign_in, fixtures::FIRST_SIGN_IN);
    assert_eq!(&read, expected);
    assert!(peer.answered(socket).is_none());
    (socket, reply)
}

fn answered(peer: &Peer, socket: Token) -> w::ReadAnswer {
    w::ReadAnswer::decode(&w::CEILINGS, &mut Reader::new(peer.answered(socket).expect("answered read")))
        .expect("read answer envelope")
}

fn value(peer: &Peer, socket: Token) -> w::ReadValue {
    let w::ReadAnswer::Value(answer) = answered(peer, socket) else { panic!("the read has a value") };
    assert_eq!((answer.owner, answer.version), (w::Owner::Jig, w::VERSION));
    w::ReadValue::decode(&w::CEILINGS, &mut Reader::new(&answer.record)).expect("the read value")
}

fn cursor(cursor: engine::Cursor) -> w::Cursor {
    let held = engine::Held { layout: engine::LAYOUT, form: engine::Form::Owner(engine::Owner { cursor }) };
    w::Cursor { value: held.encode(&engine::CEILINGS).expect("opaque cursor fixture") }
}

fn process() -> OutputProcess {
    OutputProcess {
        attempt: ATTEMPT,
        process: PROCESS,
        label: "hook".into(),
        started: STARTED_MS,
        length: LENGTH,
        gaps: 5,
        end: Some(OutputEnd {
            ending: OutputEnding::Exited { code: 2 },
            ended: Wall::from_nanos(ENDED_NS),
            read: LENGTH,
            dropped: 5,
        }),
    }
}

fn wire_process() -> w::OutputProcess {
    w::OutputProcess {
        attempt: ATTEMPT,
        process: PROCESS,
        label: Box::from(&b"hook"[..]),
        started: STARTED_NS,
        length: LENGTH,
        gaps: 5,
        end: Some(w::OutputEnd {
            ending: w::OutputEnding::Exited(w::OutputExited { code: 2 }),
            ended: ENDED_NS,
            read: LENGTH,
            dropped: 5,
        }),
    }
}

#[test]
fn a_processes_read_and_page_carry_the_process_and_its_continuation() {
    let mut peer = Peer::started(&fixtures::settings());
    let bearer = fixtures::signed_in(&mut peer);
    let after = cursor(engine::Cursor::Processes(engine::ProcessesCursor { task: TASK, attempt: 2, process: 1 }));
    let read = w::Read::Processes(w::ReadProcesses { task: TASK, after: Some(after) });
    let position = reads::Cursor::Processes { task: TASK, attempt: 2, process: 1 };
    let (socket, reply) =
        begin(&mut peer, &bearer, &read, &reads::Read::Processes { task: TASK, after: Some(position) });
    let after = reads::Cursor::Processes { task: TASK, attempt: ATTEMPT, process: PROCESS };
    peer.answer_read(
        reply,
        reads::Answer::Processes(Box::new(reads::ProcessPage {
            processes: List::from_boxed(Box::new([process()])),
            after: Some(after.clone()),
            gone: true,
        })),
    );
    let w::ReadValue::Processes(page) = value(&peer, socket) else { panic!("process page") };
    assert_eq!(page.processes.as_slice(), &[wire_process()]);
    assert!(page.gone);
    let following = w::Read::Processes(w::ReadProcesses { task: TASK, after: Some(page.after.expect("continuation")) });
    let (_, reply) = begin(&mut peer, &bearer, &following, &reads::Read::Processes { task: TASK, after: Some(after) });
    peer.answer_read(reply, reads::Answer::None(reads::Why::Gone));
}

fn output_cursor(at: u64) -> reads::Cursor {
    reads::Cursor::Output { task: TASK, attempt: ATTEMPT, process: PROCESS, at }
}

#[test]
fn all_four_output_starts_and_their_page_keep_opaque_positions_and_binary_chunks() {
    let mut peer = Peer::started(&fixtures::settings());
    let bearer = fixtures::signed_in(&mut peer);
    let output = |from| w::Read::Output(w::ReadOutput { task: TASK, attempt: ATTEMPT, process: PROCESS, from });
    let at = |at| {
        cursor(engine::Cursor::Output(engine::OutputCursor { task: TASK, attempt: ATTEMPT, process: PROCESS, at }))
    };
    let (socket, reply) = begin(
        &mut peer,
        &bearer,
        &output(w::OutputFrom::End),
        &reads::Read::Output { task: TASK, attempt: ATTEMPT, process: PROCESS, from: reads::OutputFrom::End },
    );
    let bytes = [0xff, 0x00, b'a', b'\n'];
    let runs = [OutputRun { pipe: OutputPipe::Stdout, length: 1 }, OutputRun { pipe: OutputPipe::Stderr, length: 3 }];
    peer.answer_read(
        reply,
        reads::Answer::Output(Box::new(reads::OutputPage {
            process: process(),
            records: List::from_boxed(Box::new([
                core::OutputRecord {
                    attempt: ATTEMPT,
                    process: PROCESS,
                    at: 4092,
                    part: OutputPart::Chunk(OutputChunk { bytes: Box::new(bytes), runs: Box::new(runs) }),
                },
                core::OutputRecord {
                    attempt: ATTEMPT,
                    process: PROCESS,
                    at: LENGTH,
                    part: OutputPart::End(process().end.expect("end")),
                },
            ])),
            before: Some(output_cursor(130)),
            after: output_cursor(190),
        })),
    );
    let w::ReadValue::Output(page) = value(&peer, socket) else { panic!("output page") };
    let process = wire_process();
    assert_eq!(page.process, process);
    assert_eq!(
        page.records.as_slice(),
        &[
            w::OutputRecord {
                at: 4092,
                part: w::OutputPart::Chunk(w::OutputChunk {
                    bytes: Box::new(bytes),
                    runs: List::from_boxed(Box::new([
                        w::OutputRun { pipe: w::OutputPipe::Stdout, length: 1 },
                        w::OutputRun { pipe: w::OutputPipe::Stderr, length: 3 },
                    ])),
                }),
            },
            w::OutputRecord { at: LENGTH, part: w::OutputPart::End(process.end.expect("end")) },
        ]
    );
    assert_eq!(page.before, Some(at(130)));
    assert_eq!(page.after, at(190));
    for (wire, from) in [
        (w::OutputFrom::Start, reads::OutputFrom::Start),
        (w::OutputFrom::After(page.after), reads::OutputFrom::After(output_cursor(190))),
        (w::OutputFrom::Before(page.before.expect("backwards cursor")), reads::OutputFrom::Before(output_cursor(130))),
    ] {
        let (_, reply) = begin(
            &mut peer,
            &bearer,
            &output(wire),
            &reads::Read::Output { task: TASK, attempt: ATTEMPT, process: PROCESS, from },
        );
        peer.answer_read(reply, reads::Answer::None(reads::Why::Gone));
    }
}

#[test]
fn an_undecodable_output_cursor_is_refused_like_an_activity_cursor() {
    let mut peer = Peer::started(&fixtures::settings());
    let bearer = fixtures::signed_in(&mut peer);
    let bad = w::Cursor { value: Box::new([0xff]) };
    let reads = [
        w::Read::Activity(w::ReadActivity { task: TASK, before: Some(bad.clone()) }),
        w::Read::Processes(w::ReadProcesses { task: TASK, after: Some(bad.clone()) }),
        w::Read::Output(w::ReadOutput {
            task: TASK,
            attempt: ATTEMPT,
            process: PROCESS,
            from: w::OutputFrom::After(bad.clone()),
        }),
        w::Read::Output(w::ReadOutput {
            task: TASK,
            attempt: ATTEMPT,
            process: PROCESS,
            from: w::OutputFrom::Before(bad),
        }),
    ];
    for read in reads {
        let socket = peer.post(b"/jig/v1/read", read_request(&read, w::VERSION), Some(&bearer));
        assert!(peer.take_party().is_none(), "undecodable cursors never reach the core: {read:?}");
        assert_eq!(answered(&peer, socket), w::ReadAnswer::None(w::ReadAnswerNone { value: w::ReadNone::Unknown }));
    }
}

#[test]
fn a_task_document_keeps_the_optional_output_frontier() {
    use jig_core_kit::stories::instructions;
    let mut fixture = instructions::world(181);
    let task = fixture.assigned.as_ref().expect("assigned task").task;
    let mut task_doc = instructions::task_document(&mut fixture, task, 70_001);
    task_doc.llm = None; // This peer has no catalogue for the fixture task.
    let mut peer = Peer::signed_in(&fixtures::settings(), fixtures::FIRST_SIGN_IN);
    let stream = peer.open_stream();
    let watcher = peer.open_watch(stream, &w::Subject::Task(w::SubjectTask { task }));
    for (output, expected) in [
        (None, None),
        (
            Some(documents::OutputFrontier { attempt: 3, process: 2, length: 4096, ended: false }),
            Some(w::OutputFrontier { attempt: 3, process: 2, length: 4096, ended: false }),
        ),
    ] {
        let before = peer.events(stream).len();
        task_doc.output = output;
        peer.release_delivery(watcher, documents::Document::Task(Box::new(task_doc.clone())));
        let events = peer.events(stream);
        let [w::StreamEvent::Delivery(delivery)] = &events[before..] else {
            panic!("one more delivered task document: {events:?}");
        };
        let record = w::DeliveryValue::decode(&w::CEILINGS, &mut Reader::new(&delivery.document.record))
            .expect("delivered value");
        let w::DeliveryValue::Task(task) = record else { panic!("task document") };
        assert_eq!(task.output, expected);
    }
}
