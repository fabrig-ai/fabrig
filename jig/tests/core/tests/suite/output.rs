//! Job output reaches the store's log through both roots of the world.
use super::{jobs, retention};
use jig_core_world::{Fault, world::World};
use jig_domain_core::{
    self as core,
    engine::host::{Channel, In},
};
use jig_domain_link::{
    self as link, OutputBegin, OutputChunk, OutputEnd, OutputEnding, OutputPart, OutputPipe, OutputRun,
};
use jig_protocol_store::{self as store, OutputAnswer, OutputRead, OwnerSets};
use jig_test_domain as root;
use skein_lib::{Token, Wall};

// The memory world registers just the output frames and its usual task history.
const SETS: OwnerSets = OwnerSets {
    sets: &[store::OwnerSet {
        families: &[
            store::KeptFamily { retired: &[], types: &[], frames: None, ..store::STORE_FAMILIES[3] },
            store::KeptFamily { retired: &[], types: &[], ..store::STORE_FAMILIES[4] },
        ],
        jobs: &[],
        level: None,
        ..store::JIG_STORE_SET
    }],
};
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

fn running(seed: u64) -> (World, u64, JobHost) {
    let (mut world, procedure, _) = jobs::start_with_store(seed, SETS);
    world.job_hello(JOB_CHANNEL, 1, Box::new([jobs::bound(7)]));
    let attempt = assigned(&world);
    (world, procedure, attempt)
}

fn send(world: &mut World, who: JobHost, output: link::Output) {
    world.send(root::Event::Engine(core::Event::Host(
        Channel(who.channel),
        In::Up(link::LinkUp::Output { run: who.run, attempt: who.attempt, output }),
    )));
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
        let OutputAnswer::Records { records, next } = world.store.output(page(who, after)) else {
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
    let (mut world, procedure, first) = running(SEED);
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
    jobs::restart(&mut world, SEED);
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
    let (mut world, procedure, job) = running(921);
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
    let (mut world, procedure, previous) = running(922);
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

#[test]
fn turns_retention_drops_job_output_but_lists_its_process() {
    const TURNS_STAGE_DAY: u64 = 15;
    const RECORD_STAGE_DAY: u64 = 31;
    let (mut world, procedure, job) = running(923);
    for output in fixture() {
        send(&mut world, job, output);
    }
    finish(&mut world, procedure, job);
    let task = job.run.raw();
    let ended = jobs::ended(&world, task).clone();
    retention::at(&mut world, &ended, TURNS_STAGE_DAY);
    retention::pass(&mut world);
    assert!(matches!(world.store.output(page(job, None)), OutputAnswer::Gone));
    let listed = OutputRead::Processes { task, after: None };
    let OutputAnswer::Processes { processes, gone: true, next: None } = world.store.output(listed) else {
        panic!("the dropped log's processes are listed as gone");
    };
    let [process] = processes.as_ref() else { panic!("one process was kept: {processes:?}") };
    assert_eq!((process.attempt, process.process, process.label.as_bytes()), (job.attempt.raw(), PROCESS, LABEL));
    assert!(retention::has(&world, task));
    retention::at(&mut world, &ended, RECORD_STAGE_DAY);
    retention::pass(&mut world);
    assert!(!retention::has(&world, task));
}
