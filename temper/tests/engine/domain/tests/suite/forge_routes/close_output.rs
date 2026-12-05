//! A close job across its goal's end (temper/docs/design/client/pages/task-output.md, 8).
use super::*;
use jig_domain_core::{documents, reads};
use jig_domain_link::{Output, OutputBegin, OutputChunk, OutputEnd, OutputEnding, OutputPart, OutputPipe, OutputRun};
use temper_engine_domain_world::tier_task_show;
use temper_engine_service_vocabulary::store::OWNER_SETS;

const LANDING: &[u8] = b"main";
const STOCK_GOAL: u32 = 4;
const PROCESS: u32 = 1;
const LABEL: &str = "hook `.temper/hooks/close`";
const BYTES: &[u8; 11] = b"check\nwarn\n";
const RUNS: [OutputRun; 2] =
    [OutputRun { pipe: OutputPipe::Stdout, length: 6 }, OutputRun { pipe: OutputPipe::Stderr, length: 5 }];
const LENGTH: u64 = BYTES.len() as u64;

#[test]
fn a_goals_close_job_and_its_output_read_by_number_and_through_the_ended_plan() {
    let defaults = stock_defaults();
    let world = configured_closer_world(LANDING, engine::LANDING_ATTEMPTS, &defaults, None, false);
    let mut world = prepare_closer_world(world.with_owner_sets(OWNER_SETS), LANDING);
    start_closer_worker(&mut world, defaults.rules.maximum_run_spend);
    let (mut world, run, branch, _) = start_goal(world, STOCK_GOAL, true, None, None, LANDING);
    answer_parked(&mut world, &run, 0);
    let goal = run.task;
    let closer = closer_of(&mut world, goal);
    let (change, job) = next_close(&mut world, closer);
    let task = job.run.raw();
    let job_reads = [
        reads::Read::Task { task },
        reads::Read::Processes { task, after: None },
        reads::Read::Output { task, attempt: job.attempt.raw(), process: PROCESS, from: reads::OutputFrom::Start },
    ];
    let owner = world.signed_in.expect("project owner session");
    let guest = sign_in_guest(&mut world);

    let sent = output_parts(world.env.wall);
    send_output(&mut world, &job, 1, 0, &sent[0]);
    send_output(&mut world, &job, 2, 0, &sent[1]);
    let task_arg = task.to_string();
    let output_args = [b"task".as_slice(), b"output", task_arg.as_bytes()];
    let running = tier_task_show::print(&mut world, &output_args, false);
    assert_ctl_output(&running, job.attempt.raw(), "running since ", false);
    let selected = world.signed_in.replace(guest);
    let hidden = tier_task_show::print(&mut world, &output_args, false);
    assert_eq!(hidden.status, 2);
    assert_eq!(hidden.stderr.as_ref(), b"unknown\n");
    world.signed_in = selected;
    send_output(&mut world, &job, 3, LENGTH, &sent[2]);
    let [task_read, process_read, log_read] = &job_reads;
    let reads::Answer::Document(document) = world.party_read(task_read.clone()) else { panic!("live job document") };
    let documents::Document::Task(live) = *document else { panic!("task document") };
    assert_eq!(live.chip.number, task);
    assert!(matches!(live.chip.phase, documents::PhaseLine::Active(_)));
    let processes = world.party_read(process_read.clone());
    let output = world.party_read(log_read.clone());
    assert_output(&job, &processes, &output, &sent);
    assert_hidden(&mut world, guest, &job_reads);

    finish_close(&mut world, change, &branch, &job);
    wait_ended(&mut world, change);
    wait_landing(&mut world, closer);
    pass_landing(&mut world, goal, &branch);
    assert_eq!(world.signed_in, Some(owner));

    let shown = tier_task_show::show(&mut world, task);
    assert_eq!(shown.status, 0, "{}", String::from_utf8_lossy(&shown.stderr));
    let text = std::str::from_utf8(&shown.stdout).expect("ctl task show text");
    assert!(text.starts_with(&format!("task {task} · job 4 · Ended")), "{text}");
    assert!(text.lines().any(|line| line == "result: Completed · job"), "{text}");
    assert!(!text.contains("unknown"), "{text}");
    assert!(!text.contains("settled"), "job payload is not rendered: {text}");

    let printed = tier_task_show::print(&mut world, &output_args, false);
    assert_ctl_output(&printed, job.attempt.raw(), "exit 0", true);
    let joined = tier_task_show::print(&mut world, &[b"task", b"show", task_arg.as_bytes(), b"--output"], false);
    assert_ctl_output(&joined, job.attempt.raw(), "exit 0", true);
    assert!(joined.stdout.starts_with(format!("task {task} · job 4 · Ended").as_bytes()));

    for (parent, child) in [(goal, closer), (closer, change), (change, task)] {
        assert_ended_task(&mut world, child);
        assert_ended_delegate(&mut world, parent, child);
        assert_ctl_lists_delegate(&mut world, live.project, parent, child);
    }
    assert_eq!(world.party_read(process_read.clone()), processes);
    assert_eq!(world.party_read(log_read.clone()), output);
    assert_hidden(&mut world, guest, &job_reads);
    world.close();
}

fn output_parts(now: skein_lib::Wall) -> [OutputPart; 3] {
    [
        OutputPart::Begin(OutputBegin { label: LABEL.as_bytes().into(), started: now }),
        OutputPart::Chunk(OutputChunk { bytes: BYTES.as_slice().into(), runs: Box::new(RUNS) }),
        OutputPart::End(OutputEnd { ending: OutputEnding::Exited { code: 0 }, ended: now, read: LENGTH, dropped: 0 }),
    ]
}

fn send_output(world: &mut World, job: &host::JobAssignment, number: u32, at: u64, part: &OutputPart) {
    world.send(protocol::up(
        CHANNEL,
        host::LinkUp::Output {
            run: job.run,
            attempt: job.attempt,
            output: Output { number, process: PROCESS, at, part: part.clone() },
        },
        engine::Parts::none(),
    ));
}

fn assert_ctl_output(printed: &temper_client_tools::jig::Printed, attempt: u64, ending: &str, ended: bool) {
    assert_eq!(printed.status, 0, "{}", String::from_utf8_lossy(&printed.stderr));
    let text = std::str::from_utf8(&printed.stdout).expect("ctl task output text");
    assert!(text.contains(&format!("process {attempt}.{PROCESS}: {LABEL} · {ending}")), "{text}");
    assert!(text.contains("\nout| check\nerr| warn\n"), "{text}");
    assert_eq!(text.contains("\nEnded: exit 0 after 0 s.\n"), ended, "{text}");
    assert!(text.ends_with("no more\n"), "{text}");
}

fn assert_output(job: &host::JobAssignment, processes: &reads::Answer, output: &reads::Answer, sent: &[OutputPart; 3]) {
    let reads::Answer::Processes(page) = processes else { panic!("process list: {processes:?}") };
    let [process] = page.processes.as_slice() else { panic!("one process: {page:?}") };
    assert!(!page.gone);
    assert_eq!(page.after, None);
    assert_eq!((process.attempt, process.process, process.label.as_ref()), (job.attempt.raw(), PROCESS, LABEL));
    let OutputPart::End(end) = &sent[2] else { panic!("end fixture") };
    assert_eq!(process.end.as_ref(), Some(end));

    let reads::Answer::Output(page) = output else { panic!("output page: {output:?}") };
    assert_eq!(&page.process, process);
    assert_eq!(page.before, None);
    assert_eq!(page.records.iter().map(|record| &record.part).collect::<Vec<_>>(), sent.iter().collect::<Vec<_>>());
}

fn assert_ended_task(world: &mut World, task: u64) {
    let answer = world.party_read(reads::Read::Task { task });
    let reads::Answer::Ended(ended) = answer else { panic!("ended T{task} document: {answer:?}") };
    let reads::EndedValue::Task { document, result } = ended.value else { panic!("retained task") };
    assert_eq!(document.chip.number, task);
    assert!(matches!(result.ending, documents::Ending::Done(_)), "T{task} ended: {:?}", result.ending);
}

fn assert_ended_delegate(world: &mut World, parent: u64, child: u64) {
    let answer = world.party_read(reads::Read::EndedDelegates { task: parent, from: None });
    let reads::Answer::Page(page) = answer else { panic!("T{parent} ended delegates: {answer:?}") };
    assert!(
        page.rows.iter().any(|row| matches!(row, reads::PageRow::EndedDelegate(line) if line.chip.number == child)),
        "T{child} not among T{parent}'s ended delegates: {page:?}"
    );
}

fn assert_ctl_lists_delegate(world: &mut World, project: u32, parent: u64, child: u64) {
    let project = project.to_string();
    let parent = parent.to_string();
    let args: &[&[u8]] =
        &[b"task", b"list", b"--project", project.as_bytes(), b"--ended", b"--parent", parent.as_bytes()];
    let printed = tier_task_show::call(world, args, false, |_, _, _| panic!("task list is a read"));
    assert_eq!(printed.status, 0, "{}", String::from_utf8_lossy(&printed.stderr));
    let text = std::str::from_utf8(&printed.stdout).expect("ctl task list text");
    assert!(text.lines().any(|line| line.starts_with(&format!("{child} "))), "T{child} not listed: {text}");
}

fn sign_in_guest(world: &mut World) -> u64 {
    const GUEST: u64 = 48;
    let owner = world.signed_in.take();
    world.send(engine::Event::Party(engine::PartyInput::SignedIn {
        until: None,
        held: None,
        reply_to: ReplyTo::new(Token::new(GUEST)),
        identity: people::Identity {
            key: forge_top::user_key(1, GUEST),
            login: b"guest".as_slice().into(),
            name: b"Guest".as_slice().into(),
        },
    }));
    world.oracle_settle();
    let guest = world.signed_in.expect("guest session");
    world.signed_in = owner;
    guest
}

fn assert_hidden(world: &mut World, guest: u64, reads: &[reads::Read]) {
    let owner = world.signed_in.replace(guest);
    for read in reads {
        assert_eq!(world.party_read(read.clone()), reads::Answer::None(reads::Why::Unknown), "{read:?}");
    }
    world.signed_in = owner;
}
