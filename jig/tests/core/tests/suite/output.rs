//! Job output reaches the store's log through both roots of the world.
use super::{jobs, retention, row_parts};
use jig_core_kit::jobs::OUTPUT_STORE;
use jig_core_world::{Fault, fixtures, reads as party_reads, watches, world::World};
use jig_domain_core::{
    self as core,
    documents::{Document, Ending, OutputFrontier, PhaseClass, PhaseLine, QueryOrder, ResultValue, Text, Watched},
    engine::host::{Channel, In},
    reads::{Answer, Cursor, EndedGroup, EndedValue, OutputFrom, OutputPage, ProcessPage, Read, Why},
};
use jig_domain_link::{
    self as link, OutputBegin, OutputChunk, OutputEnd, OutputEnding, OutputGap, OutputPart, OutputPipe, OutputRun,
};
use jig_domain_tasks as tasks;
use jig_protocol_store::{OutputAnswer, OutputProcess, OutputRead};
use jig_test_domain as root;
use skein_lib::{Token, Wall};

const JOB_CHANNEL: Token = Token::new(8);
const REDIALED: Token = Token::new(9);
const RESTARTED: Token = Token::new(10);
const PROCESS: u32 = 1;
const BEGIN: u32 = 1;
const CHUNK: u32 = 2;
const END: u32 = 3;
const LABEL: &[u8] = b"build";
const DATA: &[u8; 10] = b"0123456789";
const LENGTH: u64 = 10; // DATA's one stdout run.

#[derive(Clone, Copy)]
struct JobHost {
    channel: Token,
    run: Token,
    attempt: Token,
}

fn assigned(world: &World) -> JobHost {
    let (channel, job) = world.jobs.last().expect("job assignment");
    JobHost { channel: *channel, run: job.run, attempt: job.attempt }
}

fn running(seed: u64, rows: Option<u32>) -> (World, u64, JobHost) {
    let (mut world, procedure, _) = jobs::start_with_store(seed, OUTPUT_STORE, rows);
    world.reads = Some(party_reads::Parties::new(world.store.applied));
    world.job_hello(JOB_CHANNEL, 1, Box::new([jobs::bound(7)]));
    let attempt = assigned(&world);
    (world, procedure, attempt)
}

fn send(world: &mut World, who: JobHost, output: link::Output) {
    world.job_output(who.channel, who.run, who.attempt, output);
}

fn fixture() -> [link::Output; 3] {
    [
        link::Output {
            number: BEGIN,
            process: PROCESS,
            at: 0,
            part: OutputPart::Begin(OutputBegin { label: LABEL.into(), started: Wall::EPOCH }),
        },
        link::Output {
            number: CHUNK,
            process: PROCESS,
            at: 0,
            part: OutputPart::Chunk(OutputChunk {
                bytes: DATA.as_slice().into(),
                runs: Box::new([OutputRun {
                    pipe: OutputPipe::Stdout,
                    length: u32::try_from(LENGTH).expect("fixture length fits a run"),
                }]),
            }),
        },
        link::Output {
            number: END,
            process: PROCESS,
            at: LENGTH,
            part: OutputPart::End(OutputEnd {
                ending: OutputEnding::Exited { code: 0 },
                ended: Wall::EPOCH,
                read: LENGTH,
                dropped: 0,
            }),
        },
    ]
}

fn receipt(who: JobHost, number: u32) -> (Token, Token, Token, u32) {
    (who.channel, who.run, who.attempt, number)
}

fn page(who: JobHost, after: Option<u64>) -> OutputRead {
    OutputRead::Page { task: who.run.raw(), attempt: who.attempt.raw(), process: PROCESS, backwards: false, after }
}

fn output_log(world: &mut World, who: JobHost) -> Vec<core::OutputRecord> {
    let mut after = None;
    let mut whole = Vec::new();
    loop {
        let OutputAnswer::Records { records, next, .. } = world.store.output(page(who, after)) else {
            panic!("the job has an output log");
        };
        whole.extend(records);
        let Some(next) = next else { return whole };
        assert!(after.is_none_or(|after| next > after), "the output cursor advances");
        after = Some(next);
    }
}

fn finish(world: &mut World, procedure: u64, who: JobHost) {
    world.answer_job(who.channel, who.run, who.attempt, jobs::finished());
    jobs::finish_procedure(world, procedure);
}

#[test]
fn a_jobs_output_is_kept_once_across_redial_and_restart() {
    const SEED: u64 = 920;
    let (mut world, procedure, first) = running(SEED, None);
    let redial = JobHost { channel: REDIALED, ..first };
    let restarted = JobHost { channel: RESTARTED, ..first };
    let output = fixture();
    for record in &output {
        send(&mut world, first, record.clone());
    }
    world.send(root::Event::Engine(core::Event::Host(Channel(first.channel), In::Lost)));
    jobs::hello_hosting_on(&mut world, redial.channel, redial.run.raw(), redial.attempt.raw());
    for record in &output {
        send(&mut world, redial, record.clone());
    }
    jobs::restart(&mut world);
    jobs::hello_hosting_on(&mut world, restarted.channel, restarted.run.raw(), restarted.attempt.raw());
    let commits = world.commits.len();
    for record in &output {
        send(&mut world, restarted, record.clone());
    }
    assert_eq!(world.commits.len(), commits, "restored output copies write nothing");
    let expected = output.map(|record| core::OutputRecord {
        attempt: first.attempt.raw(),
        process: record.process,
        at: record.at,
        part: record.part,
    });
    assert_eq!(output_log(&mut world, restarted), expected);
    let receipts = [first, redial, restarted]
        .into_iter()
        .flat_map(|who| [receipt(who, BEGIN), receipt(who, CHUNK), receipt(who, END)]);
    assert_eq!(world.output_kept, receipts.collect::<Vec<_>>());
    finish(&mut world, procedure, restarted);
}

#[test]
fn a_copy_below_committed_length_waits_for_preceding_commit() {
    let (mut world, procedure, job) = running(921, None);
    let [begin, chunk, end] = fixture();
    send(&mut world, job, begin);
    send(&mut world, job, chunk.clone());
    let prior = world.output_kept.len();
    world.store.fault(Fault::Hold { commits: 1 });
    send(&mut world, job, end);
    let commits = world.commits.len();
    send(&mut world, job, chunk);
    assert_eq!(world.commits.len(), commits, "a copy adds no write");
    assert_eq!(world.output_kept.len(), prior, "even a copy waits for the preceding commit's answer");
    world.release_commits();
    let mut delivered = world.output_kept[prior..].to_vec();
    delivered.sort_unstable();
    assert_eq!(delivered, [receipt(job, CHUNK), receipt(job, END)]);
    finish(&mut world, procedure, job);
}

#[test]
fn output_from_a_jobs_previous_attempt_is_only_acknowledged() {
    let (mut world, procedure, previous) = running(922, None);
    let backoff = world.env().limits.engine.tasks.retries.run.max;
    jobs::answer(&mut world, jobs::failed(link::JobFailure::Deadline));
    world.advance(backoff);
    let live = assigned(&world);
    let [begin, ..] = fixture();
    send(&mut world, live, begin.clone());
    send(&mut world, previous, begin);
    assert_eq!(world.output_kept, [receipt(live, BEGIN), receipt(previous, BEGIN)]);
    assert!(matches!(world.store.output(page(previous, None)), OutputAnswer::Missing));
    finish(&mut world, procedure, live);
}

fn sign_back_in(world: &mut World) {
    world.send(fixtures::sign_in(Token::new(89), 0, &7_u64.to_be_bytes(), b"person", b"Person"));
    assert!(matches!(
        world.people_answers.last(),
        Some(jig_domain_people::Reply::SignedIn { person: fixtures::PARTY, .. })
    ));
}

#[test]
fn turns_retention_drops_job_output_but_lists_its_process() {
    const TURNS_STAGE_DAY: u64 = 15;
    const RECORD_STAGE_DAY: u64 = 31;
    let (mut world, procedure, job) = running(923, Some(4));
    let records = with_gap();
    for record in &records {
        send(&mut world, job, record.clone());
    }
    let task = job.run.raw();
    let read = Read::Task { task };
    let Answer::Document(live) = ask(&mut world, 1, read.clone()) else { panic!("live job document") };
    let Document::Task(live) = *live else { panic!("task document") };
    assert_eq!(live.chip.number, task);
    assert!(matches!(live.chip.phase, PhaseLine::Active(_)));
    let live_list = process_page(&mut world, 2, job, None);
    let live_page = output_page(&mut world, 3, job, OutputFrom::Start);
    assert_eq!(live_page.before, None);
    assert_eq!(live_page.records.as_slice(), &records.each_ref().map(|record| kept(job, record)));
    assert_eq!(Some(&live_page.process), live_list.processes.get(0));
    finish(&mut world, procedure, job);
    assert_eq!(process_page(&mut world, 4, job, None), live_list);
    assert_eq!(output_page(&mut world, 5, job, OutputFrom::Start), live_page);
    let answer = ask(&mut world, 6, read.clone());
    let Answer::Ended(ended) = answer else { panic!("retained job: {answer:?}") };
    let EndedValue::Task { document, result } = ended.value else { panic!("ended task document and result") };
    assert_eq!(document.chip.number, task);
    let report = Ending::Done(ResultValue::Report(Text { bytes: Box::new([]), cut: false }));
    assert_eq!(result.ending, report);
    assert_eq!(document.chip.details.ending, Some(report.clone()));

    let query = core::documents::TaskQuery {
        project: Some(document.project),
        requester: None,
        parent: Some(procedure),
        phase: Some(PhaseClass::Ended),
        order: QueryOrder::Ended,
        ..jig_test_profile::fixtures::own_tasks()
    };
    let Answer::Tasks(page) = ask(&mut world, 7, Read::Tasks { query, live: None, ended: None }) else {
        panic!("procedure's ended delegates")
    };
    let EndedGroup::Rows { rows, next: None, .. } = page.ended else { panic!("ended task lines") };
    let [delegate] = rows.as_slice() else { panic!("one ended delegate: {rows:?}") };
    assert_eq!(delegate.chip.number, task);
    assert_eq!(delegate.requester, tasks::Party::Task(procedure));
    assert_eq!(delegate.chip.details.ending, Some(report));
    let ended = jobs::ended(&world, task).clone();
    retention::at(&mut world, &ended, TURNS_STAGE_DAY);
    retention::pass(&mut world);
    sign_back_in(&mut world);
    assert_eq!(ask(&mut world, 8, read_page(job, PROCESS, OutputFrom::Start)), Answer::None(Why::Gone));
    let listed = process_page(&mut world, 9, job, None);
    assert_eq!(listed.processes, live_list.processes);
    assert_eq!(listed.after, None);
    assert!(listed.gone);
    assert!(retention::has(&world, task));
    retention::at(&mut world, &ended, RECORD_STAGE_DAY);
    retention::pass(&mut world);
    sign_back_in(&mut world);
    assert!(!retention::has(&world, task));
    assert_eq!(ask(&mut world, 10, read_processes(job, None)), Answer::None(Why::Unknown));
    assert_eq!(ask(&mut world, 11, read), Answer::None(Why::Gone));
}

const SHORT: &[u8; 5] = b"hello";
const SHORT_LENGTH: u64 = 5;
const LOST: u64 = 7;
const SPAN_LENGTH: u64 = SHORT_LENGTH + LOST;
const SECOND_PROCESS: u32 = 2;
const SECOND_LABEL: &[u8] = b"check";
const SECOND_STARTED_MS: u64 = 26;
const WATCHER: u64 = 80;

fn short_chunk(number: u32, at: u64) -> link::Output {
    link::Output {
        number,
        process: PROCESS,
        at,
        part: OutputPart::Chunk(OutputChunk {
            bytes: SHORT.as_slice().into(),
            runs: Box::new([OutputRun {
                pipe: OutputPipe::Stdout,
                length: u32::try_from(SHORT_LENGTH).expect("short run"),
            }]),
        }),
    }
}

fn with_gap() -> [link::Output; 4] {
    let [begin, _, end] = fixture();
    let gap = link::Output {
        number: 3,
        process: PROCESS,
        at: SHORT_LENGTH,
        part: OutputPart::Gap(OutputGap { bytes: LOST }),
    };
    let end = link::Output {
        number: 4,
        at: SPAN_LENGTH,
        part: OutputPart::End(OutputEnd {
            ending: OutputEnding::Exited { code: 0 },
            ended: Wall::EPOCH,
            read: SPAN_LENGTH,
            dropped: LOST,
        }),
        ..end
    };
    [begin, short_chunk(CHUNK, 0), gap, end]
}

fn kept(job: JobHost, record: &link::Output) -> core::OutputRecord {
    core::OutputRecord { attempt: job.attempt.raw(), process: record.process, at: record.at, part: record.part.clone() }
}

fn receipt_count(world: &World) -> usize {
    world.reads.as_ref().expect("party read referee").receipts.len()
}

fn ask(world: &mut World, number: u64, read: Read) -> Answer {
    let before = receipt_count(world);
    party_reads::ask(world, number, read);
    assert_eq!(receipt_count(world), before + 1);
    party_reads::latest(world).clone()
}

fn read_page(job: JobHost, process: u32, from: OutputFrom) -> Read {
    Read::Output { task: job.run.raw(), attempt: job.attempt.raw(), process, from }
}

fn read_processes(job: JobHost, after: Option<Cursor>) -> Read {
    Read::Processes { task: job.run.raw(), after }
}

fn output_page(world: &mut World, number: u64, job: JobHost, from: OutputFrom) -> Box<OutputPage> {
    let answer = ask(world, number, read_page(job, PROCESS, from));
    let Answer::Output(page) = answer else { panic!("output page: {answer:?}") };
    page
}

fn process_page(world: &mut World, number: u64, job: JobHost, after: Option<Cursor>) -> Box<ProcessPage> {
    let answer = ask(world, number, read_processes(job, after));
    let Answer::Processes(page) = answer else { panic!("process page: {answer:?}") };
    page
}

fn deliveries(world: &World) -> usize {
    world.watches.as_ref().expect("party watch referee").deliveries.len()
}

#[test]
fn a_task_watch_follows_each_written_frontier_but_not_a_copy() {
    const SEED: u64 = 924;
    let (mut world, procedure, job) = running(SEED, None);
    world.watches = Some(watches::Parties::new(SEED, world.store.applied, false, world.session()));
    let task = job.run.raw();
    watches::open(&mut world, WATCHER, Watched::Task { task });
    let Document::Task(initial) = watches::latest(&world, WATCHER) else { panic!("task document") };
    assert_eq!(initial.output, None);
    row_parts::ack(&mut world, WATCHER);
    let records = with_gap();
    for (record, (length, ended)) in
        records.iter().zip([(0, false), (SHORT_LENGTH, false), (SPAN_LENGTH, false), (SPAN_LENGTH, true)])
    {
        let count = deliveries(&world);
        send(&mut world, job, record.clone());
        assert_eq!(deliveries(&world), count + 1);
        let Document::Task(current) = watches::latest(&world, WATCHER) else { panic!("task document") };
        assert_eq!(
            current.output,
            Some(OutputFrontier { attempt: job.attempt.raw(), process: PROCESS, length, ended })
        );
        row_parts::ack(&mut world, WATCHER);
    }
    let current = watches::latest(&world, WATCHER).clone();
    let read = Read::Task { task };
    let before = ask(&mut world, 1, read.clone());
    assert_eq!(before, Answer::Document(Box::new(current)));
    let count = deliveries(&world);
    send(&mut world, job, records[1].clone());
    assert_eq!(deliveries(&world), count);
    assert_eq!(ask(&mut world, 2, read), before);
    row_parts::close(&mut world, WATCHER);
    finish(&mut world, procedure, job);
}

#[test]
fn process_pages_list_places_in_number_order_with_a_cursor_only_for_more() {
    let (mut world, procedure, job) = running(925, Some(1));
    let empty = process_page(&mut world, 1, job, None);
    assert!(empty.processes.is_empty() && empty.after.is_none() && !empty.gone);
    let records = with_gap();
    for record in &records {
        send(&mut world, job, record.clone());
    }
    let second = link::Output {
        number: 5,
        process: SECOND_PROCESS,
        at: 0,
        part: OutputPart::Begin(OutputBegin {
            label: SECOND_LABEL.into(),
            started: Wall::from_nanos(SECOND_STARTED_MS * 1_000_000),
        }),
    };
    send(&mut world, job, second);
    let task = job.run.raw();
    let attempt = job.attempt.raw();
    let OutputPart::End(end) = &records[3].part else { panic!("process end") };
    let first = process_page(&mut world, 2, job, None);
    assert_eq!(
        first.processes.as_slice(),
        &[OutputProcess {
            attempt,
            process: PROCESS,
            label: "build".into(),
            started: 0,
            length: SPAN_LENGTH,
            gaps: LOST,
            end: Some(end.clone()),
        }]
    );
    assert!(!first.gone);
    assert_eq!(first.after, Some(Cursor::Processes { task, attempt, process: PROCESS }));
    let last = process_page(&mut world, 3, job, first.after.clone());
    assert_eq!(
        last.processes.as_slice(),
        &[OutputProcess {
            attempt,
            process: SECOND_PROCESS,
            label: "check".into(),
            started: SECOND_STARTED_MS,
            length: 0,
            gaps: 0,
            end: None,
        }]
    );
    assert_eq!(last.after, None);
    assert!(!last.gone);
    let page = output_page(&mut world, 4, job, OutputFrom::Start);
    assert_eq!(
        ask(&mut world, 5, read_page(job, SECOND_PROCESS, OutputFrom::After(page.after))),
        Answer::None(Why::Malformed)
    );
    let wrong = first.after.expect("a genuine process-list cursor");
    assert_eq!(ask(&mut world, 6, read_page(job, PROCESS, OutputFrom::After(wrong))), Answer::None(Why::Malformed));
    finish(&mut world, procedure, job);
}

#[test]
fn end_and_before_cover_output_once_in_stream_order() {
    let (mut world, procedure, job) = running(927, Some(2));
    let records = with_gap();
    for record in &records {
        send(&mut world, job, record.clone());
    }
    let [begin, chunk, gap, end] = records.each_ref().map(|record| kept(job, record));
    let last = output_page(&mut world, 1, job, OutputFrom::End);
    assert_eq!(last.records.as_slice(), &[gap, end]);
    let before = last.before.clone().expect("there are earlier records");
    let first = output_page(&mut world, 2, job, OutputFrom::Before(before.clone()));
    assert_eq!(first.records.as_slice(), &[begin, chunk]);
    assert_eq!(first.before, None);
    assert_eq!(first.after, before);
    assert_eq!(first.process, last.process);
    finish(&mut world, procedure, job);
}

#[test]
fn a_running_end_cursor_is_stable_until_a_new_chunk_even_across_restart() {
    const SEED: u64 = 928;
    let (mut world, procedure, job) = running(SEED, None);
    let [begin, _, _] = fixture();
    send(&mut world, job, begin.clone());
    let start = output_page(&mut world, 1, job, OutputFrom::Start);
    assert_eq!(start.records.as_slice(), &[kept(job, &begin)]);
    let from = OutputFrom::After(start.after.clone());
    let empty = output_page(&mut world, 2, job, from.clone());
    assert!(empty.records.is_empty());
    assert_eq!(empty.after, start.after);
    let chunk = short_chunk(CHUNK, 0);
    world.store.fault(Fault::Hold { commits: 1 });
    send(&mut world, job, chunk.clone());
    let count = receipt_count(&world);
    party_reads::ask(&mut world, 3, read_page(job, PROCESS, from.clone()));
    assert_eq!(receipt_count(&world), count);
    world.release_commits();
    assert_eq!(receipt_count(&world), count + 1);
    let Answer::Output(added) = party_reads::latest(&world) else { panic!("the held output page") };
    assert_eq!(added.records.as_slice(), &[kept(job, &chunk)]);
    let added = added.clone();
    jobs::restart(&mut world);
    let job = JobHost { channel: RESTARTED, ..job };
    jobs::hello_hosting_on(&mut world, job.channel, job.run.raw(), job.attempt.raw());
    assert_eq!(output_page(&mut world, 4, job, from), added);
    finish(&mut world, procedure, job);
}

#[test]
fn output_reads_hide_live_and_retained_tasks_from_a_party_without_a_project_role() {
    let (mut world, procedure, job) = running(929, None);
    let [begin, _, _] = fixture();
    send(&mut world, job, begin);
    let owner = world.session();
    world.send(fixtures::sign_in(Token::new(89), 0, b"other-reader", b"other", b"Other Reader"));
    let Some(jig_domain_people::Reply::SignedIn { sign_in, person, .. }) = world.people_answers.last() else {
        panic!("second party signed in");
    };
    let guest = *sign_in;
    assert_eq!(world.domain.core().people.role(*person, fixtures::PROJECT), None);
    let reads =
        [Read::Task { task: job.run.raw() }, read_processes(job, None), read_page(job, PROCESS, OutputFrom::Start)];
    for (stage, ended) in [(0, false), (1, true)] {
        world.sign_in = Some(owner);
        if ended {
            finish(&mut world, procedure, job);
        }
        world.sign_in = Some(guest);
        for (index, read) in reads.iter().cloned().enumerate() {
            assert_eq!(
                ask(
                    &mut world,
                    stage * u64::try_from(reads.len()).expect("reads fit u64")
                        + u64::try_from(index).expect("read index fits u64"),
                    read
                ),
                Answer::None(Why::Unknown)
            );
        }
    }
}
