use super::{Readable, Reader, Readout, c, fixtures, translate, w};
use jig_client_protocol_wire::Record as _;
use skein_lib::{List, Wall};

const TASK: u64 = 7;
const ATTEMPT: u64 = 3;
const PROCESS: u32 = 2;
const STARTED: u64 = 1_700_000_000_123_000_000;

fn cursors(bytes: &[u8]) -> (w::Cursor, c::Cursor) {
    (w::Cursor { value: bytes.into() }, c::Cursor::new(bytes.into(), w::CEILINGS.cursor_value).expect("cursor fits"))
}

#[test]
fn output_reads_encode_all_start_forms_and_opaque_cursors() {
    let (wire, domain) = cursors(&[0x87, 0x00, 0xff]);
    let process_reads = [
        (
            c::Read::Processes { task: TASK, after: None },
            w::Read::Processes(w::ReadProcesses { task: TASK, after: None }),
        ),
        (
            c::Read::Processes { task: TASK, after: Some(domain.clone()) },
            w::Read::Processes(w::ReadProcesses { task: TASK, after: Some(wire.clone()) }),
        ),
    ];
    let output_reads = [
        (c::OutputFrom::Start, w::OutputFrom::Start),
        (c::OutputFrom::End, w::OutputFrom::End),
        (c::OutputFrom::After(domain.clone()), w::OutputFrom::After(wire.clone())),
        (c::OutputFrom::Before(domain), w::OutputFrom::Before(wire)),
    ]
    .map(|(from, wire)| {
        (
            c::Read::Output { task: TASK, attempt: ATTEMPT, process: PROCESS, from },
            w::Read::Output(w::ReadOutput { task: TASK, attempt: ATTEMPT, process: PROCESS, from: wire }),
        )
    });
    let limits = fixtures::limits();
    for (read, expected) in process_reads.into_iter().chain(output_reads) {
        let owned = translate::reads::owned(Readable::Jig(read), limits.wire()).expect("output read fits");
        assert_eq!(owned.owner, w::Owner::Jig);
        assert_eq!(owned.version, w::VERSION);
        assert_eq!(w::Read::decode(limits.wire(), &mut Reader::new(&owned.record)), Ok(expected));
    }
}

fn label() -> c::Text {
    c::Text::new(Box::from(&b"hook"[..]), 256).expect("bounded label")
}

fn processes() -> (w::OutputProcess, c::OutputProcess) {
    (
        w::OutputProcess {
            attempt: ATTEMPT,
            process: PROCESS,
            label: Box::from(&b"hook"[..]),
            started: STARTED,
            length: 10,
            gaps: 5,
            end: Some(w::OutputEnd {
                ending: w::OutputEnding::Signalled(w::OutputSignalled { signal: 9 }),
                ended: STARTED + 100,
                read: 10,
                dropped: 5,
            }),
        },
        c::OutputProcess {
            attempt: ATTEMPT,
            process: PROCESS,
            label: label(),
            started: Wall::from_nanos(STARTED),
            length: 10,
            gaps: 5,
            end: Some(c::OutputEnd {
                ending: c::OutputEnding::Signalled { signal: 9 },
                ended: Wall::from_nanos(STARTED + 100),
                read: 10,
                dropped: 5,
            }),
        },
    )
}

fn link_delivers(read: c::Read, wire: w::ReadValue, domain: c::ReadValue) {
    let limits = fixtures::limits();
    assert!(limits.client().rows < 3, "client presentation rows are smaller than the engine's pages");
    let mut link = fixtures::Harness::with_hello(&limits);
    let exchange = link.read(Readable::Jig(read));
    link.answer(exchange, &fixtures::jig_read_value_answer(&wire));
    assert_eq!(link.read_answered(), Some(&Readout::Jig(c::ReadResult::Value(domain))));
    assert_eq!(link.read_terminals(), 1);
}

#[test]
fn the_processes_answer_keeps_the_processes_and_their_opaque_cursor() {
    let (process, expected) = processes();
    let (after, after_expected) = cursors(&[0xff, 0x15]);
    let processes = [PROCESS, PROCESS + 1, PROCESS + 2];
    link_delivers(
        c::Read::Processes { task: TASK, after: None },
        w::ReadValue::Processes(w::ProcessPage {
            processes: List::from_boxed(Box::new(
                processes.map(|number| w::OutputProcess { process: number, ..process.clone() }),
            )),
            after: Some(after),
            gone: true,
        }),
        c::ReadValue::Processes(Box::new(c::ProcessPage {
            processes: List::from_boxed(Box::new(
                processes.map(|number| c::OutputProcess { process: number, ..expected.clone() }),
            )),
            after: Some(after_expected),
            gone: true,
        })),
    );
}

#[test]
fn the_output_answer_restores_the_records_bytes_runs_and_cursors() {
    let (process, expected) = processes();
    let (after, after_expected) = cursors(&[0xff, 0x15]);
    let bytes = [0xff, 0x00, b'a', b'b', b'\n'];
    let wire = List::from_boxed(Box::new([
        w::OutputRecord {
            at: 0,
            part: w::OutputPart::Begin(w::OutputBegin { label: Box::from(&b"hook"[..]), started: STARTED }),
        },
        w::OutputRecord {
            at: 0,
            part: w::OutputPart::Chunk(w::OutputChunk {
                bytes: Box::new(bytes),
                runs: List::from_boxed(Box::new([
                    w::OutputRun { pipe: w::OutputPipe::Stderr, length: 2 },
                    w::OutputRun { pipe: w::OutputPipe::Stdout, length: 3 },
                ])),
            }),
        },
        w::OutputRecord { at: 5, part: w::OutputPart::Gap(w::OutputGap { bytes: 5 }) },
        w::OutputRecord { at: 10, part: w::OutputPart::End(process.end.clone().expect("end")) },
    ]));
    let domain = List::from_boxed(Box::new([
        c::OutputRecord {
            at: 0,
            part: c::OutputPart::Begin(c::OutputBegin { label: label(), started: Wall::from_nanos(STARTED) }),
        },
        c::OutputRecord {
            at: 0,
            part: c::OutputPart::Chunk(c::OutputChunk {
                bytes: Box::new(bytes),
                runs: List::from_boxed(Box::new([
                    c::OutputRun { pipe: c::OutputPipe::Stderr, length: 2 },
                    c::OutputRun { pipe: c::OutputPipe::Stdout, length: 3 },
                ])),
            }),
        },
        c::OutputRecord { at: 5, part: c::OutputPart::Gap(c::OutputGap { bytes: 5 }) },
        c::OutputRecord { at: 10, part: c::OutputPart::End(expected.end.expect("end")) },
    ]));
    link_delivers(
        c::Read::Output { task: TASK, attempt: ATTEMPT, process: PROCESS, from: c::OutputFrom::Start },
        w::ReadValue::Output(w::OutputPage { process, records: wire, before: None, after }),
        c::ReadValue::Output(Box::new(c::OutputPage {
            process: expected,
            records: domain,
            before: None,
            after: after_expected,
        })),
    );
}

#[test]
fn a_wire_task_restores_its_output_frontier() {
    let mut record = jig_client_test_records::task_record();
    let limits = fixtures::limits();
    for ended in [false, true] {
        record.output = Some(w::OutputFrontier { attempt: ATTEMPT, process: PROCESS, length: 4096, ended });
        let bytes = w::ReadValue::Task(record.clone()).encode(limits.receiving()).expect("task value fits");
        let c::ReadValue::Task(task) = translate::reads::value(&bytes, &limits).expect("task decodes") else {
            panic!("task value");
        };
        assert_eq!(task.output, Some(c::OutputFrontier { attempt: ATTEMPT, process: PROCESS, length: 4096, ended }));
    }
}
