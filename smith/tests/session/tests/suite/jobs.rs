//! Jobs retain execution beside turns and end before their session's terminal.

use smith_session_world::said;

use smith_session_world::bytes;

use skein_fake_llm_domain::api::Part as ProviderPart;
use skein_lib::{Duration, Time, Token};
use smith_domain_session::{self as session, llm, record};
use smith_domain_tools::{self as tools, Budget, Call, Done, JobEnd, JobNumber, Wait};
use smith_session_world::recorded::{self, Scripted};
use smith_session_world::{tickets::Tickets, translate};
use smith_tools_world::translate as io;

fn opening(transcript: Option<record::Transcript>) -> record::Opening {
    let mut opening = recorded::opening(transcript, 100);
    opening.spec.authority.grants = tools::Grants { inspect: true, modify: true, shell: true };
    opening.spec.authority.cwd = io::names(b"/repo").into_vec().pop();
    opening.spec.authority.repos = Box::new([tools::Directory {
        host: Box::default(),
        mount: io::names(b"/repo").into_vec().pop().expect("mount name"),
        root: Token::new(7),
        writable: true,
    }]);
    opening
}

fn world() -> Scripted {
    let mut world = Scripted::new(1);
    world.open(opening(None));
    world
}

fn called(id: &[u8], call: Call) -> llm::Block {
    llm::Block::ToolCall(llm::ToolCall {
        id: id.into(),
        name: bytes(b"workspace"),
        input: Box::default(),
        call: llm::Decoded::Owned { call },
        replay: None,
    })
}

fn shell() -> llm::Block {
    called(
        b"build",
        Call::Shell {
            command: bytes(b"cargo build"),
            timeout: tools::Timeout::Default,
            output: Budget::Default,
            after: tools::Yield::Asked(Duration::from_secs(1)),
        },
    )
}

fn job(stop: bool) -> llm::Block {
    called(b"poll", Call::Job { job: JobNumber(1), wait: Wait::Default, output: Budget::Default, stop })
}

fn read(id: &[u8]) -> llm::Block {
    read_window(id, Budget::Default)
}

fn read_window(id: &[u8], window: Budget) -> llm::Block {
    called(
        id,
        Call::Read {
            path: tools::Path {
                absolute: false,
                parts: Box::new([tools::Part::Name {
                    name: tools::Name::new(bytes(b"README.md")).expect("fixture name"),
                }]),
            },
            offset: 1,
            window,
        },
    )
}

fn complete(world: &mut Scripted, blocks: Vec<llm::Block>) {
    world.complete(blocks.into_boxed_slice(), llm::Stop::ToolUse, llm::Usage::ZERO);
}

fn start_job(world: &mut Scripted) -> Token {
    complete(world, vec![shell()]);
    let owner = world.operations[0].0;
    world.env.now = Time::from_nanos(1_000_000_000);
    world.step(session::Event::Done {
        owner,
        done: Done::Held { head: bytes(b"Compiling\n"), tail: Box::default(), dropped: 0 },
    });
    owner
}

fn end_job(world: &mut Scripted, owner: Token, end: JobEnd) {
    world.step(session::Event::Done {
        owner,
        done: Done::Job { head: bytes(b"Done\n"), tail: Box::default(), dropped: 0, end },
    });
}

fn finish(world: &mut Scripted) {
    world.complete(said(b"finished"), llm::Stop::EndTurn, llm::Usage::ZERO);
    world.close();
}

fn outcomes(world: &Scripted) -> Vec<tools::Outcome> {
    world
        .turns
        .iter()
        .flat_map(|turn| &turn.messages)
        .flat_map(|message| &message.content)
        .filter_map(|block| {
            if let llm::Block::ToolResult { result: llm::Returned::Owned { outcome }, .. } = block {
                Some(outcome.clone())
            } else {
                None
            }
        })
        .collect()
}

fn read_and_edit(world: &mut Scripted) {
    complete(world, vec![read(b"read"), edit(), job(false)]);
    let read_owner = world.operations[0].0;
    world.step(session::Event::Done {
        owner: read_owner,
        done: Done::Loaded { content: bytes(b"old\n"), version: tools::Version::new([1; 4]) },
    });
    let edit_owner = world.operations[0].0;
    world.step(session::Event::Done {
        owner: edit_owner,
        done: Done::Loaded { content: bytes(b"old\n"), version: tools::Version::new([1; 4]) },
    });
    world.step(session::Event::Done { owner: edit_owner, done: Done::Stored { version: tools::Version::new([2; 4]) } });
}

#[test]
fn a_command_answered_running_while_the_session_reads_edits_and_completes() {
    let mut world = world();
    let owner = start_job(&mut world);
    assert_eq!(world.prompts.len(), 2, "the command still runs during the next completion");
    read_and_edit(&mut world);
    assert_eq!(
        world.job_acts,
        vec![(owner, tools::JobAct::Read { head: 256, tail: 256, wait: Duration::from_secs(30) })]
    );
    end_job(&mut world, owner, JobEnd::Ended(tools::Exit::Code { code: 0 }));
    finish(&mut world);
    assert_eq!(world.terminal_usage, Some((3, llm::Usage::ZERO)));
    assert_eq!(world.turns.iter().map(|turn| turn.jobs).collect::<Vec<_>>(), vec![1, 1, 1]);
    assert_eq!(
        outcomes(&world).last(),
        Some(&tools::Outcome::Job {
            job: JobNumber(1),
            head: bytes(b"Done\n"),
            tail: Box::default(),
            dropped: 0,
            output: tools::BytesClamp::Within,
            wait: tools::TimeoutClamp::Within,
            end: JobEnd::Ended(tools::Exit::Code { code: 0 }),
        })
    );
}

/// Read the next query at the fake provider boundary, not the domain's stored outcome.
fn provider_output(world: &Scripted, id: &[u8]) -> (Box<[u8]>, bool) {
    let prompt = world.prompts.last().expect("the next provider prompt").clone();
    translate::query(prompt, &Tickets::default())
        .messages
        .into_iter()
        .flat_map(|message| message.parts)
        .find_map(|part| match part {
            ProviderPart::ToolOutput { id: result_id, output, is_error } if result_id.as_ref() == id => {
                Some((output, is_error))
            }
            _ => None,
        })
        .expect("the provider sees the call's result")
}

#[test]
fn the_provider_reads_job_status_and_numbered_read_continuation() {
    let mut world = Scripted::new(1);
    let mut start = opening(None);
    start.spec.delegated = Box::default();
    world.open(start);
    let input = br#"{"command":"ls","yield_seconds":0}"#;
    complete(
        &mut world,
        vec![llm::Block::ToolCall(llm::ToolCall {
            id: bytes(b"shell"),
            name: bytes(b"shell"),
            input: bytes(input),
            call: translate::decode(b"shell", input),
            replay: None,
        })],
    );
    let owner = world.operations[0].0;
    world.step(session::Event::Done {
        owner,
        done: Done::Held { head: Box::default(), tail: Box::default(), dropped: 0 },
    });
    assert_eq!(world.prompts.len(), 2, "the shell yields before its end");
    assert_eq!(provider_output(&world, b"shell"), (bytes(b"job 1 running; use `job` for output and exit."), false));

    complete(&mut world, vec![job(false)]);
    world.env.now = Time::from_nanos(500_000_000);
    end_job(&mut world, owner, JobEnd::Ended(tools::Exit::Code { code: 0 }));
    assert_eq!(
        provider_output(&world, b"poll"),
        (bytes(b"job 1 output since its last answer:\nDone\n\nexit code 0"), false)
    );

    complete(&mut world, vec![read_window(b"read", Budget::Asked(2))]);
    let owner = world.operations[0].0;
    world.step(session::Event::Done {
        owner,
        done: Done::Loaded { content: bytes(b"a\nb\n"), version: tools::Version::new([1; 4]) },
    });
    assert_eq!(provider_output(&world, b"read"), (bytes(b"1: a\n(1 of 2 lines; skipped 0) [next line 2]"), false));
    finish(&mut world);
}

#[test]
fn a_job_with_stop_runs_alone_in_its_batch() {
    let mut world = world();
    let owner = start_job(&mut world);
    complete(&mut world, vec![read(b"before"), job(true), read(b"after")]);
    assert_eq!(world.operations.len(), 1);
    assert_eq!(world.job_acts.len(), 0);
    let read_owner = world.operations[0].0;
    world.step(session::Event::Done { owner: read_owner, done: Done::Missing });
    assert_eq!(world.operations.len(), 0);
    assert_eq!(world.job_acts, vec![(owner, tools::JobAct::Stop { head: 256, tail: 256 })]);
    end_job(&mut world, owner, JobEnd::Stopped);
    assert_eq!(world.job_acts.len(), 0);
    assert_eq!(world.operations.len(), 1);
    let read_owner = world.operations[0].0;
    world.step(session::Event::Done { owner: read_owner, done: Done::Missing });
    finish(&mut world);
}

#[test]
fn jobs_cancelled_by_the_opener_before_another_writer_answer_cancelled() {
    let mut world = world();
    let owner = start_job(&mut world);
    world.step(session::Event::CancelJobs { session: world.session.expect("opened") });
    assert_eq!(world.jobs_cancelled, 0, "the opener still waits for the command's terminal");
    assert_eq!(world.cancelled_operations, vec![owner]);
    end_job(&mut world, owner, JobEnd::Cancelled);
    assert_eq!(world.jobs_cancelled, 1, "another writer may now take its lease");
    complete(&mut world, vec![job(false)]);
    world.resume();
    finish(&mut world);
    assert_eq!(
        outcomes(&world).last(),
        Some(&tools::Outcome::Job {
            job: JobNumber(1),
            head: bytes(b"Done\n"),
            tail: Box::default(),
            dropped: 0,
            output: tools::BytesClamp::Within,
            wait: tools::TimeoutClamp::Within,
            end: JobEnd::Cancelled,
        })
    );
}

// The park story for a running job: its terminal precedes the old session's end.
#[test]
fn a_session_closing_with_a_job_running_tells_its_job_ended() {
    let mut world = world();
    let owner = start_job(&mut world);
    world.step(session::Event::Close { session: world.session.expect("opened") });
    let completing = world.completing.expect("pending completion");
    world.step(session::Event::Cancelled { owner: completing });
    assert_eq!(world.end, None);
    world.env.now = Time::from_nanos(3_000_000_000);
    end_job(&mut world, owner, JobEnd::Cancelled);
    let ended =
        world.facts.iter().filter(|fact| matches!(fact.kind, session::FactKind::JobEnded { .. })).collect::<Vec<_>>();
    assert_eq!(ended.len(), 1);
    assert_eq!(
        ended[0].kind,
        session::FactKind::JobEnded {
            opener: Token::new(31),
            job: JobNumber(1),
            end: JobEnd::Cancelled,
            unread_bytes: 5,
            started: Time::ZERO,
        }
    );
    assert_eq!(ended[0].at, Time::from_nanos(3_000_000_000));
    assert_eq!(ended[0].call.as_ref().expect("provider identity").id.as_ref(), b"build");
    let order = world
        .facts
        .iter()
        .filter_map(|fact| {
            if matches!(fact.kind, session::FactKind::JobEnded { .. }) {
                Some("job")
            } else if matches!(fact.kind, session::FactKind::Ended { .. }) {
                Some("session")
            } else {
                None
            }
        })
        .collect::<Vec<_>>();
    assert_eq!(order, vec!["job", "session"]);
    world.close();
}

#[test]
fn a_session_closing_while_a_job_read_waits_answers_the_read_before_it_ends() {
    const READ_WITHOUT_STOPPING: bool = false;
    let mut world = world();
    let owner = start_job(&mut world);
    complete(&mut world, vec![job(READ_WITHOUT_STOPPING)]);
    world.facts.clear();
    world.step(session::Event::Close { session: world.session.expect("opened") });
    end_job(&mut world, owner, JobEnd::Cancelled);
    let order = world
        .facts
        .iter()
        .filter_map(|fact| {
            if matches!(fact.kind, session::FactKind::Tools { fact: tools::FactKind::Answered { .. }, .. }) {
                Some("answer")
            } else if matches!(fact.kind, session::FactKind::Ended { .. }) {
                Some("end")
            } else {
                None
            }
        })
        .collect::<Vec<_>>();
    assert_eq!(order, vec!["answer", "end"]);
    world.close();
}

// The park story for a running job, resumed: the number survives but the job does not.
#[test]
fn a_resumed_session_numbers_its_next_job_after_its_last_turns() {
    const OLD_JOB: JobNumber = JobNumber(3);
    let old = recorded::scenario(1);
    let mut transcript = recorded::transcript(&old);
    transcript.turns.last_mut().expect("last turn").jobs = OLD_JOB.0;
    let mut world = Scripted::new(1);
    world.open(opening(Some(transcript)));
    complete(
        &mut world,
        vec![called(b"poll", Call::Job { job: OLD_JOB, wait: Wait::Default, output: Budget::Default, stop: false })],
    );
    assert!(world.job_acts.is_empty() && world.operations.is_empty(), "the tools refuse the poll at admission");
    world.resume();
    let result = &world.prompts[1].messages.last().expect("poll result message").content[0];
    assert_eq!(
        result,
        &llm::Block::ToolResult {
            id: bytes(b"poll"),
            result: llm::Returned::Invalid { problem: llm::Problem::UnknownJob { job: OLD_JOB.0 } },
        }
    );
    let owner = start_job(&mut world);
    assert_eq!(world.turns.last().expect("new job's turn").jobs, 4);
    assert_eq!(
        outcomes(&world)[0],
        tools::Outcome::Running {
            job: JobNumber(4),
            head: bytes(b"Compiling\n"),
            tail: Box::default(),
            dropped: 0,
            output: tools::BytesClamp::Within,
            timeout: tools::TimeoutClamp::Within,
            after: tools::TimeoutClamp::Within,
        }
    );
    world.step(session::Event::CancelJobs { session: world.session.expect("opened") });
    end_job(&mut world, owner, JobEnd::Cancelled);
    world.close();
}

fn polling(blocks: Vec<llm::Block>) -> (Scripted, Token) {
    let mut world = world();
    let owner = start_job(&mut world);
    complete(&mut world, blocks);
    (world, owner)
}

#[test]
fn a_job_call_beside_reads_answers_once_they_have_answered() {
    let (mut world, owner) = polling(vec![job(false), read(b"first"), read(b"last")]);
    assert_eq!(world.hastened, vec![]);
    let first = world.operations[0].0;
    world.step(session::Event::Done { owner: first, done: Done::Missing });
    assert_eq!(world.hastened, vec![]);
    let last = world.operations[0].0;
    world.step(session::Event::Done { owner: last, done: Done::Missing });
    assert_eq!(world.hastened, vec![owner]);
    end_job(&mut world, owner, JobEnd::Ended(tools::Exit::Code { code: 0 }));
    finish(&mut world);
}

fn edit() -> llm::Block {
    called(
        b"edit",
        Call::Edit {
            path: tools::Path {
                absolute: false,
                parts: Box::new([tools::Part::Name {
                    name: tools::Name::new(bytes(b"README.md")).expect("fixture name"),
                }]),
            },
            edits: Box::new([tools::Replacement {
                old: bytes(b"old"),
                new: bytes(b"new"),
                occurrences: tools::Occurrences::Once,
            }]),
        },
    )
}

fn answer_operation(world: &mut Scripted, done: Option<Done>) {
    if let Some(done) = done {
        let owner = world.operations[0].0;
        world.step(session::Event::Done { owner, done });
    }
}

#[test]
fn a_job_call_in_a_batch_of_its_own_beside_other_calls_answers_at_once() {
    let exited =
        Done::Exited { head: Box::default(), tail: Box::default(), dropped: 0, exit: tools::Exit::Code { code: 0 } };
    for (case, blocks, before, after) in [
        ("before edit", vec![job(false), edit()], None, Some(Done::Missing)),
        ("after shell", vec![shell(), job(false)], Some(exited), None),
    ] {
        let (mut world, owner) = polling(blocks);
        answer_operation(&mut world, before);
        assert_eq!(world.hastened, vec![owner], "{case}");
        end_job(&mut world, owner, JobEnd::Ended(tools::Exit::Code { code: 0 }));
        answer_operation(&mut world, after);
        finish(&mut world);
    }
}

#[test]
fn job_calls_alone_wait_as_each_asks() {
    let (mut world, owner) = polling(vec![job(false), job(false)]);
    assert_eq!(world.hastened, vec![]);
    end_job(&mut world, owner, JobEnd::Running);
    assert_eq!(world.hastened, vec![]);
    end_job(&mut world, owner, JobEnd::Ended(tools::Exit::Code { code: 0 }));
    finish(&mut world);
}

#[test]
fn inspection_reads_four_job_cells_until_the_session_closes() {
    use skein_world::inspect::{Inspection, Moment, Release, check_tables};
    use smith_inspect::KINDS;

    let mut world = world();
    let owners = [start_job(&mut world), start_job(&mut world), start_job(&mut world), start_job(&mut world)];
    world.domain.reclaim();
    let mut reading = Inspection::new("smith", KINDS);
    smith_inspect::session(&world.domain, &mut reading);
    let cells: Vec<_> = reading.tables().iter().filter(|table| table.name == "job cells").collect();
    let [cells] = cells.as_slice() else { panic!("one kit's cells") };
    assert_eq!(cells.capacity, 4);
    assert_eq!(cells.entries.len(), 4);
    assert!(cells.entries.iter().all(|cell| cell.release == Release::Pending));
    let moment = Moment { seed: 1, at: world.env.now, iteration: 1 };
    check_tables(&[&reading], moment).expect("all four jobs still hold their cells");
    smith_inspect::room(&world.domain, moment).expect("four independently owned cells");

    world.step(session::Event::Close { session: world.session.expect("opened") });
    for owner in owners {
        end_job(&mut world, owner, JobEnd::Cancelled);
    }
    if let Some(owner) = world.completing {
        world.step(session::Event::Cancelled { owner });
    }
    assert!(world.end.is_some());
    world.domain.reclaim();
    let mut reading = Inspection::new("smith", KINDS);
    smith_inspect::session(&world.domain, &mut reading);
    assert!(reading.tables().iter().filter(|table| table.name == "job cells").all(|table| table.entries.is_empty()));
}
