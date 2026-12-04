//! Following committed process output (jig/docs/design/client/domain/contract/output.md, 4–5).
use jig_client::{Asker, Handle, Latest, Link, Readable, Readout, State, Watchable, contract as c};
use jig_client_protocol_world::{
    client::{Job, Story},
    fixtures,
};
use jig_domain_link as link;
use skein_lib::{Duration, List, Wall};

const WATCH: Handle = Handle { asker: Asker::JIG, number: 61 };
const PROCESSES: u64 = 62;
const FIRST_PAGE: u64 = 63;
const PROCESS: u32 = 1;
const LABEL: &[u8] = b"hook `close`";
const STARTED: Wall = Wall::from_nanos(1_000_001_000_000);
const ENDED: Wall = Wall::from_nanos(1_000_002_000_000);
const WAIT: Duration = Duration::from_secs(1);
const FIRST_LENGTH: u64 = 5;
const THIRD_LENGTH: u64 = 8;
const LOST: u64 = 7;

type Record = (link::Output, c::OutputRecord);

fn record(number: u32, at: u64, sent: link::OutputPart, read: c::OutputPart) -> Record {
    (link::Output { number, process: PROCESS, at, part: sent }, c::OutputRecord { at, part: read })
}

fn chunk(number: u32, at: u64, bytes: &[u8], stdout: u32, stderr: u32) -> Record {
    record(
        number,
        at,
        link::OutputPart::Chunk(link::OutputChunk {
            bytes: bytes.into(),
            runs: Box::new([
                link::OutputRun { pipe: link::OutputPipe::Stdout, length: stdout },
                link::OutputRun { pipe: link::OutputPipe::Stderr, length: stderr },
            ]),
        }),
        c::OutputPart::Chunk(c::OutputChunk {
            bytes: bytes.into(),
            runs: List::from_boxed(Box::new([
                c::OutputRun { pipe: c::OutputPipe::Stdout, length: stdout },
                c::OutputRun { pipe: c::OutputPipe::Stderr, length: stderr },
            ])),
        }),
    )
}

fn prefix() -> [Record; 3] {
    [
        record(
            1,
            0,
            link::OutputPart::Begin(link::OutputBegin { label: LABEL.into(), started: STARTED }),
            c::OutputPart::Begin(c::OutputBegin {
                label: c::Text::new(LABEL.into(), 256).expect("bounded label"),
                started: STARTED,
            }),
        ),
        chunk(2, 0, b"a\xff!", 1, 2),
        chunk(3, 3, b"b?", 1, 1),
    ]
}

fn end(number: u32, at: u64, dropped: u64) -> Record {
    record(
        number,
        at,
        link::OutputPart::End(link::OutputEnd {
            ending: link::OutputEnding::Exited { code: 0 },
            ended: ENDED,
            read: at,
            dropped,
        }),
        c::OutputPart::End(c::OutputEnd {
            ending: c::OutputEnding::Exited { code: 0 },
            ended: ENDED,
            read: at,
            dropped,
        }),
    )
}

fn read(story: &mut Story, number: u64, read: c::Read) -> c::ReadResult {
    let handle = Handle { asker: Asker::JIG, number };
    story.read(handle, Readable::Jig(read));
    assert!(story.run_until(|s| !s.pages(handle).is_empty(), WAIT), "read {number} did not answer");
    let answers: [Readout; 1] = story.pages(handle).try_into().expect("one read terminal");
    let [Readout::Jig(result)] = answers else { panic!("expected a jig read result") };
    result
}

fn listed(story: &mut Story, job: Job) -> c::ProcessPage {
    let result = read(story, PROCESSES, c::Read::Processes { task: job.task, after: None });
    let c::ReadResult::Value(c::ReadValue::Processes(page)) = result else { panic!("processes: {result:?}") };
    let [place] = page.processes.as_slice() else { panic!("one process: {page:?}") };
    assert_eq!((place.attempt, place.process), (job.attempt, PROCESS));
    assert_eq!(place.label.bytes(), LABEL);
    assert!(page.after.is_none());
    *page
}

fn output(job: Job, from: c::OutputFrom) -> c::Read {
    c::Read::Output { task: job.task, attempt: job.attempt, process: PROCESS, from }
}

fn page(story: &mut Story, job: Job, number: u64, from: c::OutputFrom) -> Box<c::OutputPage> {
    let result = read(story, number, output(job, from));
    let c::ReadResult::Value(c::ReadValue::Output(page)) = result else { panic!("output read {number}: {result:?}") };
    page
}

fn task_document(story: &Story) -> Option<&c::Task> {
    let document = story.client.document(WATCH)?;
    if document.state != State::Live {
        return None;
    }
    let Some(Latest::Jig(c::Delivery::Task(task))) = document.latest else { return None };
    Some(task)
}

fn frontier(job: Job, length: u64, ended: bool) -> c::OutputFrontier {
    c::OutputFrontier { attempt: job.attempt, process: PROCESS, length, ended }
}

fn opened_mid_process() -> (Story, Job, Box<c::OutputPage>, Vec<c::OutputRecord>) {
    let (mut story, job) = Story::live_job(fixtures::SEED);
    let mut expected = Vec::new();
    for (sent, record) in prefix() {
        story.keep_job_output(job, sent);
        expected.push(record);
    }

    story.watch(WATCH, Watchable::Jig(c::Subject::Task { task: job.task }));
    assert!(story.run_until(|s| task_document(s).is_some(), WAIT), "first task document");
    assert_eq!(task_document(&story).expect("live task").output, Some(frontier(job, FIRST_LENGTH, false)));
    let processes = listed(&mut story, job);
    assert!(!processes.gone);
    let first = page(&mut story, job, FIRST_PAGE, c::OutputFrom::Start);
    assert!(first.before.is_none());
    assert_eq!(first.records.as_slice(), expected);
    assert_eq!(processes.processes.as_slice(), std::slice::from_ref(&first.process));
    (story, job, first, expected)
}

#[test]
fn a_watcher_opens_mid_process_and_follows_to_the_end() {
    let (mut story, job, first, mut expected) = opened_mid_process();
    let mut received = first.records.as_slice().to_vec();
    let mut after = first.after;
    let length = THIRD_LENGTH + LOST;
    let later = [
        (chunk(4, FIRST_LENGTH, b"cd#", 2, 1), THIRD_LENGTH, false),
        (
            record(
                5,
                THIRD_LENGTH,
                link::OutputPart::Gap(link::OutputGap { bytes: LOST }),
                c::OutputPart::Gap(c::OutputGap { bytes: LOST }),
            ),
            length,
            false,
        ),
        (end(6, length, LOST), length, true),
    ];
    for (index, ((sent, record), length, ended)) in (FIRST_PAGE + 1..).zip(later) {
        story.keep_job_output(job, sent);
        let update = frontier(job, length, ended);
        assert!(
            story.run_until(|s| task_document(s).and_then(|task| task.output) == Some(update), WAIT),
            "missing frontier {update:?}"
        );
        let next = page(&mut story, job, index, c::OutputFrom::After(after));
        assert_eq!(next.records.as_slice(), std::slice::from_ref(&record));
        received.extend_from_slice(next.records.as_slice());
        expected.push(record);
        after = next.after;
    }
    assert_eq!(received, expected);
}

#[test]
fn a_watcher_resumes_from_its_cursor_after_a_lost_link_and_engine_restart() {
    let (mut story, mut job, first, mut expected) = opened_mid_process();
    story.cut_stream();
    assert!(story.run_until(|s| s.client.link().state == Link::Offline, WAIT));
    assert_eq!(story.client.document(WATCH).expect("retained watch").state, State::Behind);

    let length = THIRD_LENGTH + 3;
    for (sent, record) in
        [chunk(4, FIRST_LENGTH, b"cd#", 2, 1), chunk(5, THIRD_LENGTH, b"ef$", 1, 2), end(6, length, 0)]
    {
        story.keep_job_output(job, sent);
        expected.push(record);
    }
    assert_eq!(story.client.link().state, Link::Offline, "output committed before reconnecting");
    story.restart_job_engine(&mut job, Duration::from_millis(50));
    let update = frontier(job, length, true);
    assert!(
        story.run_until(|s| task_document(s).and_then(|task| task.output) == Some(update), WAIT),
        "reopened frontier"
    );

    let resumed = page(&mut story, job, FIRST_PAGE + 1, c::OutputFrom::After(first.after));
    let mut received = first.records.into_boxed().into_vec();
    received.extend_from_slice(resumed.records.as_slice());
    assert_eq!(received, expected);
}

#[test]
fn a_client_lists_a_dropped_process_but_cannot_read_its_output() {
    let (mut story, job) = Story::live_job(fixtures::SEED);
    for (sent, _) in prefix().into_iter().chain([end(4, FIRST_LENGTH, 0)]) {
        story.keep_job_output(job, sent);
    }
    story.finish_job(job);
    story.pass_turns_retention(job);

    let processes = listed(&mut story, job);
    assert!(processes.gone);
    assert_eq!(read(&mut story, FIRST_PAGE, output(job, c::OutputFrom::Start)), c::ReadResult::None(c::ReadNone::Gone));
}
