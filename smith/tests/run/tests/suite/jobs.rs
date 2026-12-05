//! Real run/session/tools jobs on the shared agent world and fake checkout.
use skein_fake_checkout::Exit;
use skein_fake_llm_domain::api::{Line, Part, Script, Turn};
use skein_lib::{Duration, Token};
use skein_world::domain::Verdict;
use smith_agent_world::{Boundary, Job, Settings, World, scripted_charter};
use smith_domain::session::llm::{Block, NotRun, Problem, Returned};
use smith_domain::session::record::{PartKind, Resumed};
use smith_domain::{Fact, Transcript, run, session, tools};
use smith_tools_world::fixture::{Fixture, program};

const QUICK_BUILD_MS: u64 = 2_000;
const BUILD_OUTLASTING_THE_RUN_MS: u64 = 60_000;
const CODE: &[u8] = b"pub fn answer() -> u32 { 43 }\n";
const WAKE: &[u8] = b"Please read the source while checking that job.";
const RESTART: &[u8] = b"Continue the pending read after the worker stopped.";
const UNTIL_SETTLED: u32 = 20_000;
const COLLECT: &[u8] = b"Cannot go idle: parking now would end the run and stop job 1. Wait on it with `job`, or stop it with `stop: true`.";
const REPLY: &[u8] = b"The build is underway.";

#[derive(Clone, Copy)]
struct Checkout {
    checks: bool,
    build_ms: u64,
    wind_down: bool,
}

fn tool(name: &[u8], arguments: &[u8]) -> Line {
    Line::Call { name: name.into(), arguments: arguments.into() }
}

fn batch(calls: impl Into<Box<[Line]>>) -> Turn {
    smith_agent_world::fixture::calls(calls.into(), 1)
}

fn call(name: &[u8], arguments: &[u8]) -> Turn {
    batch([tool(name, arguments)])
}

fn yielding_shell() -> Line {
    tool(b"shell", br#"{"command":"cargo build","yield_seconds":0}"#)
}

fn wait_call() -> Line {
    tool(b"wait", b"{}")
}

fn say(text: &[u8]) -> Turn {
    smith_agent_world::fixture::says(Box::new([Line::Text { text: text.into() }]), 1)
}

fn shell() -> Turn {
    batch([yielding_shell()])
}

fn poll_arguments() -> &'static [u8] {
    br#"{"job":1,"wait_seconds":5}"#
}

fn poll() -> Turn {
    call(b"job", poll_arguments())
}

fn wait() -> Turn {
    batch([wait_call()])
}

fn report() -> Turn {
    call(b"finish", br#"{"report":"Jobs settled.","source":"workspace"}"#)
}

fn finish_change() -> Turn {
    call(b"finish", br#"{"title":"Jobs settled","body":"The checked change."}"#)
}

fn script(cue: &[u8], turns: Vec<Turn>) -> Script {
    Script { pace: None, cue: cue.into(), turns: turns.into() }
}

fn workspace(fixture: &Fixture) -> run::Workspace {
    run::Workspace {
        directories: Box::new([run::Directory {
            results: None,
            hooks: None,
            host: b"/work/temper".as_slice().into(),
            name: b"work".as_slice().into(),
            root: fixture.repos[0].root,
            writable: true,
            git: true,
            conflicts: Box::default(),
        }]),
    }
}

fn source_fixture() -> Fixture {
    let mut fixture = Fixture::new();
    fixture.checkout.write(b"work/temper/src/lib.rs", CODE);
    fixture
}

fn setup(settings: &Settings, turns: Vec<Turn>, children: Vec<Script>, checkout: Checkout) -> World {
    setup_on(settings, turns, children, checkout, scripted_charter(settings))
}

fn setup_on(
    settings: &Settings,
    turns: Vec<Turn>,
    children: Vec<Script>,
    checkout: Checkout,
    mut charter: run::Charter,
) -> World {
    let mut fixture = source_fixture();
    fixture.checkout.program(b"cargo build", program(checkout.build_ms, b"Finished\n", Exit::Code(0), &[]));
    if checkout.checks {
        fixture.checkout.write(b"work/temper/.temper/hooks/deliver", b"#!checks\n");
        fixture.checkout.link(b"work/temper/.temper/hooks/finish", b"deliver");
    }
    let workspace = workspace(&fixture);
    if checkout.wind_down {
        charter.reserve.turns = 1;
    }
    let cue = charter.brief.sections[0].text.clone();
    let scripts = std::iter::once(script(&cue, turns)).chain(children).collect::<Vec<_>>();
    World::with_workspace_scripts_charter(*settings, None, Some(workspace), fixture.checkout, scripts.into(), charter)
}

fn run(settings: &Settings, turns: Vec<Turn>, children: Vec<Script>, checkout: Checkout) -> World {
    let mut world = setup(settings, turns, children, checkout);
    world.run(UNTIL_SETTLED);
    assert_eq!(world.judged().1, 1);
    let seen = world
        .facts()
        .iter()
        .filter_map(|fact| {
            let Fact::Session { fact } = fact else { return None };
            let observation = match fact.kind {
                session::FactKind::Tools {
                    opener,
                    fact: tools::FactKind::Answered { job: Some(job), tool, verdict, .. },
                } if tool == tools::Tool::Shell && verdict == tools::Verdict::Running => {
                    smith_run_world::lease_referee::Seen::JobStarted { conversation: opener, job: job.0 }
                }
                session::FactKind::Tools {
                    opener,
                    fact: tools::FactKind::Answered { job: Some(job), verdict, .. },
                } if verdict != tools::Verdict::Running => {
                    smith_run_world::lease_referee::Seen::JobTerminal { conversation: opener, job: job.0 }
                }
                session::FactKind::JobEnded { opener, job, .. } => {
                    smith_run_world::lease_referee::Seen::JobTerminal { conversation: opener, job: job.0 }
                }
                session::FactKind::Ended { opener, .. } => {
                    smith_run_world::lease_referee::Seen::ConversationClosed { conversation: opener }
                }
                session::FactKind::Tools { .. }
                | session::FactKind::Opened { .. }
                | session::FactKind::CompactionStarted { .. }
                | session::FactKind::CompactionEnded { .. }
                | session::FactKind::CompletionStarted { .. }
                | session::FactKind::CompletionAnswered { .. }
                | session::FactKind::ReasoningDropped { .. }
                | session::FactKind::CompletionFailed { .. }
                | session::FactKind::CompletionCancelled { .. }
                | session::FactKind::CompletionRetried { .. }
                | session::FactKind::BuiltinStarted { .. }
                | session::FactKind::BuiltinAnswered { .. }
                | session::FactKind::DelegateStarted { .. }
                | session::FactKind::DelegateAnswered { .. }
                | session::FactKind::DelegateCancelled { .. }
                | session::FactKind::DelegateWithheld { .. }
                | session::FactKind::Yielded { .. }
                | session::FactKind::Used { .. } => return None,
            };
            Some((fact.at, Token::new(1), observation))
        })
        .collect::<Vec<_>>();
    assert_eq!(smith_run_world::lease_referee::judge(&seen), vec![Verdict::Passed]);
    world
}

fn ends(world: &World) -> Vec<tools::JobEnd> {
    world
        .turns()
        .iter()
        .flat_map(|turn| &turn.messages)
        .flat_map(|message| &message.content)
        .filter_map(|block| match block {
            session::llm::Block::ToolResult {
                result: session::llm::Returned::Owned { outcome: tools::Outcome::Job { end, .. } },
                ..
            } => Some(*end),
            session::llm::Block::Refusal { .. }
            | session::llm::Block::Text { .. }
            | session::llm::Block::Opaque { .. }
            | session::llm::Block::ToolCall(_)
            | session::llm::Block::ToolResult { .. } => None,
        })
        .chain(world.facts().iter().filter_map(|fact| match fact {
            Fact::Session { fact: session::Fact { kind: session::FactKind::JobEnded { end, .. }, .. } } => Some(*end),
            Fact::Session { .. } | Fact::Run { .. } => None,
        }))
        .collect()
}

#[test]
fn a_build_run_as_a_job_while_main_reads_and_edits_is_read_to_its_end() {
    let world = run(
        &Settings { job: Job::Reporting, ..Settings::calm(1001) },
        vec![
            shell(),
            call(b"read", br#"{"path":"src/lib.rs"}"#),
            call(b"edit", br#"{"path":"src/lib.rs","edits":[{"old":"43","new":"44"}]}"#),
            poll(),
            report(),
        ],
        vec![],
        Checkout { checks: false, build_ms: QUICK_BUILD_MS, wind_down: false },
    );
    assert_eq!(ends(&world), vec![tools::JobEnd::Ended(tools::Exit::Code { code: 0 })]);
    assert_eq!(world.code(), b"pub fn answer() -> u32 { 44 }\n");
}

fn no_wait_before_last_completion(world: &World, completions: usize) {
    assert!(matches!(world.answer(), run::Answer::Parked { .. }));
    let [waiting] = world.waiting() else { panic!("one host wait, after collection") };
    assert_eq!(world.completions().len(), completions);
    assert!(world.completions().last().expect("collection response").terminal.expect("completed").0 <= waiting.0);
}

fn wait_errors(world: &World) -> Vec<(&[u8], bool)> {
    world
        .prompts()
        .last()
        .expect("request to collect")
        .messages
        .iter()
        .flat_map(|message| &message.parts)
        .filter_map(|part| match part {
            Part::ToolOutput { output, is_error, .. } if output.starts_with(b"Cannot go idle:") => {
                Some((output.as_ref(), *is_error))
            }
            _ => None,
        })
        .collect()
}

#[test]
fn a_running_poll_does_not_clear_a_job_before_wait() {
    let world = run(
        &Settings { job: Job::Waiting, waiting: Duration::ZERO, ..Settings::calm(1009) },
        vec![
            batch([
                yielding_shell(),
                wait_call(),
                tool(b"edit", br#"{"path":"src/lib.rs","edits":[{"old":"43","new":"44"}]}"#),
            ]),
            batch([tool(b"job", br#"{"job":1,"wait_seconds":0}"#), wait_call()]),
            batch([tool(b"job", br#"{"job":1,"stop":true}"#), wait_call()]),
        ],
        vec![],
        Checkout { checks: false, build_ms: BUILD_OUTLASTING_THE_RUN_MS, wind_down: false },
    );
    assert_eq!(wait_errors(&world), [(COLLECT, true), (COLLECT, true)]);
    assert_eq!(world.code(), b"pub fn answer() -> u32 { 44 }\n");
    assert_eq!(ends(&world), [tools::JobEnd::Running, tools::JobEnd::Stopped]);
    no_wait_before_last_completion(&world, 3);
}

#[test]
fn an_ended_job_blocks_wait_until_its_exit_is_collected() {
    let settings = Settings { job: Job::Waiting, ..Settings::calm(1010) };
    let world = run(
        &settings,
        vec![
            // A second foreground build outlasts the yielded build.
            batch([yielding_shell(), tool(b"shell", br#"{"command":"cargo build"}"#), wait_call()]),
            batch([tool(b"job", poll_arguments()), wait_call()]),
        ],
        vec![],
        Checkout { checks: false, build_ms: QUICK_BUILD_MS, wind_down: false },
    );
    assert_eq!(wait_errors(&world), [(COLLECT, true)]);
    assert_eq!(ends(&world), [tools::JobEnd::Ended(tools::Exit::Code { code: 0 })]);
    let collection = world.turns().last().expect("collection turn");
    assert!(collection.messages.iter().flat_map(|m| &m.content).any(|block| {
        matches!(block, Block::ToolResult {
            result: Returned::Owned { outcome: tools::Outcome::Job { head, tail, .. } }, ..
        } if [head.as_ref(), tail.as_ref()].concat() == b"Finished\n")
    }));
    no_wait_before_last_completion(&world, 2);
    let waiting_at = world.waiting()[0].0;
    assert!(world.answered_at() >= waiting_at.saturating_add(settings.waiting));
}

#[test]
fn a_reply_is_told_once_before_the_collection_instruction() {
    let settings = Settings { job: Job::Waiting, ..Settings::calm(1011) };
    let mut charter = scripted_charter(&settings);
    charter.conversation = true;
    let mut world = setup_on(
        &settings,
        vec![shell(), say(REPLY), poll(), say(b"The build passed.")],
        vec![],
        Checkout { checks: false, build_ms: QUICK_BUILD_MS, wind_down: false },
        charter,
    );
    world.run(UNTIL_SETTLED);
    let replies = world
        .turns()
        .iter()
        .flat_map(|turn| &turn.messages)
        .flat_map(|m| &m.content)
        .filter(|block| matches!(block, Block::Text { text, .. } if text.as_ref() == REPLY))
        .count();
    assert_eq!(replies, 1);
    assert_eq!(ends(&world), [tools::JobEnd::Ended(tools::Exit::Code { code: 0 })]);
    no_wait_before_last_completion(&world, 4);
    let continuation = &world.prompts()[2]; // After the conversational reply, before collecting.
    let parts: Vec<_> = continuation.messages.last().expect("recovery message").parts.iter().collect();
    assert!(matches!(parts.as_slice(), [Part::Text { text }] if text.as_ref() == COLLECT));
}

#[test]
fn mains_jobs_are_cancelled_before_a_writing_child_opens() {
    let child = script(
        b"@job-child",
        vec![smith_agent_world::fixture::says(Box::new([Line::Text { text: b"child done".as_slice().into() }]), 1)],
    );
    let world = run(
        &Settings { job: Job::Reporting, ..Settings::calm(1002) },
        vec![shell(), call(b"sub_agent", br#"{"brief":"@job-child","tools":["inspect","modify"]}"#), poll(), report()],
        vec![child],
        Checkout { checks: false, build_ms: BUILD_OUTLASTING_THE_RUN_MS, wind_down: false },
    );
    assert_eq!(ends(&world), vec![tools::JobEnd::Cancelled]);
}

#[test]
fn a_finishs_checks_and_a_deliver_run_after_mains_jobs_are_cancelled() {
    let world = run(
        &Settings::calm(1003),
        vec![shell(), finish_change()],
        vec![],
        Checkout { checks: true, build_ms: BUILD_OUTLASTING_THE_RUN_MS, wind_down: false },
    );
    assert_eq!(ends(&world), vec![tools::JobEnd::Cancelled]);
    assert_eq!(world.checked(), [true]);
    assert_eq!(world.pushes(), [smith_agent_world::delivered()]);
}

#[test]
fn a_delivers_checks_run_after_mains_jobs_are_cancelled() {
    let world = run(
        &Settings { job: Job::MidReport, ..Settings::calm(1004) },
        vec![shell(), call(b"deliver", br#"{"ticket":"jobs"}"#), poll(), report()],
        vec![],
        Checkout { checks: true, build_ms: BUILD_OUTLASTING_THE_RUN_MS, wind_down: false },
    );
    assert_eq!(ends(&world), vec![tools::JobEnd::Cancelled]);
    assert_eq!(world.checked(), [true]);
}

#[test]
fn a_writing_childs_job_ends_with_the_child() {
    let child = script(
        b"@job-child",
        vec![
            shell(),
            smith_agent_world::fixture::says(Box::new([Line::Text { text: b"child done".as_slice().into() }]), 1),
        ],
    );
    let world = run(
        &Settings { job: Job::Reporting, ..Settings::calm(1005) },
        vec![call(b"sub_agent", br#"{"brief":"@job-child","tools":["shell"]}"#), report()],
        vec![child],
        Checkout { checks: false, build_ms: BUILD_OUTLASTING_THE_RUN_MS, wind_down: false },
    );
    assert_eq!(ends(&world), vec![tools::JobEnd::Cancelled]);
    assert_eq!(
        world
            .facts()
            .iter()
            .filter(|fact| matches!(
                fact,
                Fact::Session { fact: session::Fact { kind: session::FactKind::JobEnded { .. }, .. } }
            ))
            .count(),
        1
    );
}

#[test]
fn a_wind_down_with_a_job_running_is_cancelled_by_the_finish_that_delivers() {
    let settings = Settings { budget: run::Budget { turns: 2, ..smith_agent_world::BUDGET }, ..Settings::calm(1006) };
    let world = run(
        &settings,
        vec![shell(), finish_change()],
        vec![],
        Checkout { checks: true, build_ms: BUILD_OUTLASTING_THE_RUN_MS, wind_down: true },
    );
    assert_eq!(ends(&world), vec![tools::JobEnd::Cancelled]);
    assert_eq!(world.checked(), [true]);
    assert_eq!(
        world
            .facts()
            .iter()
            .filter(|fact| matches!(
                fact,
                Fact::Run {
                    fact: run::facts::Fact {
                        kind: run::facts::FactKind::Budget {
                            standing: run::facts::Standing { stage: run::Stage::WindDown, .. },
                            ..
                        },
                        ..
                    },
                    ..
                }
            ))
            .count(),
        2
    );
}

fn stale_job_batch() -> Turn {
    smith_agent_world::fixture::calls(
        Box::new([
            tool(b"job", poll_arguments()),
            tool(b"edit", br#"{"path":"src/lib.rs","edits":[{"old":"43","new":"44"}]}"#),
            tool(b"read", br#"{"path":"src/lib.rs"}"#),
        ]),
        1,
    )
}

fn resume(first: &World, settings: &Settings, message: Token, text: &[u8]) -> World {
    let turn = first.turns().first().expect("main recorded its job");
    let history = Transcript {
        version: turn.version,
        endpoint: turn.endpoint,
        dialect: turn.dialect,
        turns: first.turns().into(),
    };
    let fixture = source_fixture();
    let mut next = World::with_workspace_scripts(
        Settings { resume: true, ..*settings },
        Some(history),
        Some(workspace(&fixture)),
        fixture.checkout,
        Box::new([script(b"@waiting", vec![shell(), wait(), stale_job_batch(), wait()])]),
    );
    next.waking_messages(Box::new([run::Message {
        finish_requested: false,
        name: message,
        label: b"host".as_slice().into(),
        text: text.into(),
    }]));
    next
}

fn park_with_a_job(settings: &Settings) -> World {
    run(
        &Settings { budget: run::Budget { turns: 2, ..settings.budget }, ..*settings },
        vec![shell(), wait()],
        vec![],
        Checkout { checks: false, build_ms: BUILD_OUTLASTING_THE_RUN_MS, wind_down: true },
    )
}

fn assert_resumed_batch(first: &World, next: &World) {
    let wait_id = first
        .turns()
        .last()
        .expect("parked turn")
        .messages
        .iter()
        .flat_map(|message| &message.content)
        .find_map(Block::tool_call)
        .expect("withheld wait call")
        .id
        .as_ref();
    let turn = next.turns().first().expect("settled batch");
    let call_ids = turn
        .messages
        .iter()
        .flat_map(|m| &m.content)
        .filter_map(Block::tool_call)
        .map(|call| call.id.as_ref())
        .collect::<Vec<_>>();
    let results = turn
        .messages
        .last()
        .expect("settled result message")
        .content
        .iter()
        .filter_map(|block| match block {
            Block::ToolResult { id, result } => Some((id.as_ref(), result)),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert!(
        matches!(results.as_slice(), [
        (_, Returned::Invalid { problem: Problem::UnknownJob { job: 1 } }),
        (_, Returned::NotRun { why: NotRun::AfterFailedWrite { call: 1 } }),
        (_, Returned::Owned { outcome: tools::Outcome::Read { content, .. } }),
    ] if content.as_ref() == CODE),
        "batch results: {results:?}"
    );
    let io = next
        .boundaries()
        .iter()
        .filter_map(|(_, boundary)| match boundary {
            Boundary::Io { op } => Some(op),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert!(matches!(io.as_slice(), [tools::Op::Load { .. }]), "only the read reaches io: {io:?}");

    let outputs = next
        .prompts()
        .last()
        .expect("request after the batch")
        .messages
        .iter()
        .flat_map(|message| &message.parts)
        .filter_map(|part| match part {
            Part::ToolOutput { id, output, is_error } => Some((id.as_ref(), output.as_ref(), *is_error)),
            _ => None,
        })
        .collect::<Vec<_>>();
    // The fake provider can reuse call IDs across turns. Identify the resumed wait by its waking text too.
    let wakes =
        outputs.iter().filter(|(_, output, _)| skein_lib::bytes::find(output, WAKE).is_some()).collect::<Vec<_>>();
    assert!(matches!(wakes.as_slice(), [(id, _, false)] if *id == wait_id), "wait results: {wakes:?}");
    assert!(
        matches!(outputs.as_slice(), [.., (job, invalid, true), (edit, not_run, true), (read, file, false)]
        if [*job, *edit, *read] == call_ids.as_slice()
        && *invalid == b"Invalid { problem: UnknownJob { job: 1 } }"
        && *not_run == b"NotRun { why: AfterFailedWrite { call: 1 } }"
        && file.starts_with(b"Owned { outcome: Read {")),
        "provider outputs: {outputs:?}"
    );
    assert_eq!(results.iter().map(|(id, _)| *id).collect::<Vec<_>>(), call_ids);
}

#[test]
fn a_run_parked_with_a_job_running_tells_it_ended_and_a_later_job_call_is_invalid() {
    let settings = Settings { job: Job::Waiting, waiting: Duration::ZERO, ..Settings::calm(1007) };
    let first = park_with_a_job(&settings);
    assert_eq!(ends(&first), vec![tools::JobEnd::Cancelled]);
    let mut next = resume(&first, &settings, Token::new(91), WAKE);
    next.run(UNTIL_SETTLED);
    assert_resumed_batch(&first, &next);
}

#[test]
fn a_cut_answer_replays_the_stale_job_batch_before_completing() {
    const CUT_ACTIVATION: u64 = 2;
    let settings = Settings { job: Job::Waiting, waiting: Duration::ZERO, ..Settings::calm(1008) };
    let first = park_with_a_job(&settings);
    let mut cut = resume(&first, &settings, Token::new(91), WAKE);
    cut.resume_parts(Box::default(), CUT_ACTIVATION);
    // The crash leaves just the answer durable: no result part or whole turn.
    cut.record_window(smith_domain::Window { turns: 1, bytes: u64::MAX });
    while cut.parts().is_empty() {
        assert!(!cut.drive(1));
    }
    let [(_, _, turn, part)] = cut.parts() else { panic!("only the answer part was kept") };
    assert_eq!(part.kind, PartKind::Answer);
    assert_eq!(cut.turns(), []);
    let mut next = resume(&first, &settings, Token::new(92), RESTART);
    next.resume_parts(
        Box::new([Resumed { activation: CUT_ACTIVATION, turn: *turn, part: part.clone() }]),
        CUT_ACTIVATION + 1,
    );
    next.run(UNTIL_SETTLED);
    assert_eq!(next.completions().len(), 1, "only the request after results goes to the provider");
    assert_resumed_batch(&first, &next);
}
