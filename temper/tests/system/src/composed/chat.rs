//! Stock chat inspection and change routing across Smith and the engine.
//! Contract: temper/docs/design/domain/agent/tools-change.md, 1 and temper/docs/design/domain/agent/agents.md;
//! temper/docs/design/domain/forge/change/README.md, 1.
use super::{World, agreement, call, engine, fake, parties, tasks, text_script};
use skein_fake_llm_domain::api::{Part, Script, Turn};

#[cfg(test)]
const REQUEST: &[u8] = b"Add the line \"Tier walk: first.\" to the end of README.md in widget.";
#[cfg(test)]
const PROHIBITION: &str =
    "Repository changes must go through change; never implement them by writing your chat workspace.";
#[cfg(test)]
const COMPLETION: &str = "After calling change, say only that work started until the delegate reports.";

#[cfg(test)]
fn chat(turns: Vec<Turn>) -> World {
    requested_chat(turns, REQUEST)
}

fn requested_chat(turns: Vec<Turn>, request: &[u8]) -> World {
    let script = Script { cue: b"Help the person with their work.".as_slice().into(), turns: turns.into_boxed_slice() };
    let mut world = World::configured_with(923, script.clone(), true, agreement::config);
    world.scripts.push_back(script);
    world.party = parties::Party::new(
        1,
        parties::Role::Owner,
        400,
        Box::new([
            parties::Act::SignIn { provider: 0, subject: temper_engine_domain_forge::user_key(1, 7).subject },
            parties::Act::Request { key: [41; 16], ask: parties::Ask::Chat { words: request.into() } },
        ]),
    );
    world
}

#[cfg(test)]
fn finish_chat(world: &mut World) {
    for _ in 0..10000 {
        world.tick();
        if world.observed.gone == 1 {
            assert!(matches!(world.agent().answer(), smith_domain_run::Answer::Parked { .. }));
            return;
        }
    }
    panic!("chat did not park: {:?}", world.observed);
}

#[cfg(test)]
fn assert_prompt(world: &World) {
    let prompt = &world.agent().prompts()[0];
    let system = String::from_utf8_lossy(&prompt.system);
    assert!(system.contains(PROHIBITION), "stock prompt must prohibit workspace-only repository edits");
    assert!(system.contains(COMPLETION), "stock prompt must wait for the delegate's report");
    assert!(prompt.messages.iter().flat_map(|message| &message.parts).any(|part| {
        matches!(part, Part::Text { text } if text.windows(REQUEST.len()).any(|bytes| bytes == REQUEST))
    }));
    assert!(!world.assignment().run.policy.modify, "the stock chat inspects its workspace");
}

#[cfg(test)]
fn assert_no_landing(world: &World) {
    assert!(!world.forge.observations().iter().any(|observation| matches!(
        observation,
        skein_fake_forge_domain::Observation::Opened { kind: fake::Kind::Pull, .. }
            | skein_fake_forge_domain::Observation::Merged { .. }
    )));
}

#[test]
fn a_stock_chat_cannot_write_its_workspace_in_place_of_a_change() {
    refused_workspace_change(b"write", br##"{"path":"README.md","content":"# widget\n\nTier walk: first.\n"}"##);
}

#[test]
fn a_stock_chat_cannot_edit_its_workspace_in_place_of_a_change() {
    refused_workspace_change(
        b"edit",
        br#"{"path":"README.md","edits":[{"old":"The answer is 42.\n","new":"The answer is 42.\nTier walk: first.\n"}]}"#,
    );
}

#[cfg(test)]
fn refused_workspace_change(tool: &[u8], arguments: &[u8]) {
    // The system world is the lowest tier joining Smith tools, Open replies and durable change admission.
    let mut turns =
        vec![call(b"list", br#"{"path":"."}"#), call(b"read", br#"{"path":"README.md"}"#), call(tool, arguments)];
    // Scripted prose does not prove completion; the rail must reject the preceding tool call.
    turns.extend(text_script(b"Added \"Tier walk: first.\" to the end of README.md.").turns);
    let mut world = chat(turns);
    let head = world.forge.branch(b"org/repo", b"main").expect("main exists");
    finish_chat(&mut world);
    assert!(
        world.agent().prompts().iter().all(|prompt| prompt
            .tools
            .iter()
            .all(|tool| { ![b"write".as_slice(), b"edit", b"remove"].contains(&tool.name.as_ref()) })),
        "modifying tools must not be offered"
    );
    assert_refused_tool(&world, tool);
    assert!(world.agent().disk().files().values().any(|bytes| *bytes == b"The answer is 42.\n"));
    assert!(
        !world
            .agent()
            .disk()
            .files()
            .values()
            .any(|bytes| bytes.windows(b"Tier walk: first.".len()).any(|line| line == b"Tier walk: first."))
    );
    assert!(world.agent().host_submissions().is_empty(), "workspace tools made no change call");
    assert_eq!(world.forge.branch(b"org/repo", b"main"), Some(head));
    assert_no_landing(&world);
    assert_prompt(&world);
}

#[cfg(test)]
fn assert_refused_tool(world: &World, tool: &[u8]) {
    let prompt = world.agent().prompts().last().expect("feedback reaches the next turn");
    let parts = prompt.messages.iter().flat_map(|message| &message.parts).collect::<Vec<_>>();
    let called = parts
        .iter()
        .find_map(|part| match part {
            Part::ToolCall { id, name, .. } if name.as_ref() == tool => Some(id),
            Part::Text { .. } | Part::ToolCall { .. } | Part::ToolOutput { .. } | Part::Opaque { .. } => None,
        })
        .expect("scripted modifying call");
    assert!(
        parts.iter().any(|part| matches!(part,
            Part::ToolOutput { id, is_error: true, .. } if id == called
        )),
        "the attempted workspace modification must fail"
    );
}

fn main_commit(world: &World) -> String {
    let head = world.forge.branch(b"org/repo", b"main").expect("main exists");
    let mut hex = String::new();
    for byte in skein_fake_forge_domain::object_bytes(head) {
        hex.push(char::from(b"0123456789abcdef"[usize::from(byte >> 4)]));
        hex.push(char::from(b"0123456789abcdef"[usize::from(byte & 15)]));
    }
    hex
}

#[cfg(test)]
fn started_change() -> (World, String) {
    let mut world = chat(Vec::new());
    let hex = main_commit(&world);
    let words = format!("{} Read README.md at {hex}: The answer is 42.\\n", String::from_utf8_lossy(REQUEST));
    let turns = vec![
        call(b"read_forge", br#"{"what":"branch","branch":"main"}"#),
        call(
            b"read_forge",
            format!(r#"{{"what":"file","commit":"{hex}","path":"README.md","max_bytes":4096}}"#).as_bytes(),
        ),
        call(b"change", format!(r#"{{"words":"{}"}}"#, words.replace('"', "\\\"")).as_bytes()),
        text_script(b"I started the change.").turns[0].clone(),
    ];
    world.scripts = super::VecDeque::from([Script {
        cue: b"Help the person with their work.".as_slice().into(),
        turns: turns.into_boxed_slice(),
    }]);
    (world, words.replace("\\n", "\n"))
}

#[test]
fn a_stock_chat_reads_then_starts_a_durable_change_without_a_workspace_edit() {
    let (mut world, words) = started_change();
    let head = world.forge.branch(b"org/repo", b"main").expect("main exists");
    finish_chat(&mut world);
    assert_prompt(&world);
    let started = b"I started the change.";
    assert!(
        world.store.rows.values().any(|row| matches!(row,
            engine::Record::Core(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::Turn(turn)))
                if turn.task == 1 && turn.transcript.windows(started.len()).any(|bytes| bytes == started)
        )),
        "the started-only reply is durable"
    );
    assert!(world.agent().disk().files().values().any(|bytes| *bytes == b"The answer is 42.\n"));
    assert_eq!(
        world.agent().host_submissions().iter().map(|call| call.tool.as_ref()).collect::<Vec<_>>(),
        [b"change".as_slice()]
    );
    let outputs = world
        .agent()
        .prompts()
        .iter()
        .flat_map(|prompt| &prompt.messages)
        .flat_map(|message| &message.parts)
        .filter_map(|part| match part {
            Part::ToolOutput { output, is_error, .. } => {
                assert!(!is_error, "{}", String::from_utf8_lossy(output));
                Some(output.as_ref())
            }
            Part::Text { .. } | Part::ToolCall { .. } | Part::Opaque { .. } => None,
        })
        .collect::<Vec<_>>();
    assert!(
        outputs
            .iter()
            .any(|output| output.windows(b"The answer is 42.".len()).any(|bytes| bytes == b"The answer is 42."))
    );
    assert!(
        world.store.rows.values().any(|row| matches!(row,
            engine::Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(row)))
                if row.spec.words.as_ref() == words.as_bytes() && row.requester == tasks::Party::Task(1)
                    && matches!(row.executor, tasks::Executor::Procedure { code: 2, .. })
        )),
        "the change delegate and its read evidence are durable"
    );
    assert_eq!(world.forge.branch(b"org/repo", b"main"), Some(head));
    assert_no_landing(&world);
}

#[test]
fn a_stock_chats_delegate_reports_the_landed_pull_and_merge_without_invented_checks() {
    let (mut world, _) = started_change();
    world.next_script(Script {
        cue: b"Run only what your change needs".as_slice().into(),
        turns: Box::new([
            call(b"read", br#"{"path":"README.md"}"#),
            call(b"write", br#"{"path":"README.md","content":"The answer is 42.\nTier walk: first.\n"}"#),
            call(b"finish", br#"{"title":"Add tier walk line","body":"Append the requested line."}"#),
        ]),
    });
    let report = landing_report(&mut world);
    let head = world.forge.branch(b"org/repo", b"main").expect("main exists");
    let hex = main_commit(&world);
    let line = format!("Landed: pull request #1 merged into main as {}.", &hex[..12]);
    assert!(report.contains(&line), "{report}");
    assert!(report.contains(": build passed\n"), "the fake CI's build is reported: {report}");
    assert!(report.ends_with("reviews: none"), "no reviewer result is invented: {report}");
    assert_eq!(
        world.forge.api(
            b"org/repo",
            1,
            fake::Op::Read(fake::Read::File { commit: head, path: b"README.md".as_slice().into() })
        ),
        Ok(fake::Answer::File(b"The answer is 42.\nTier walk: first.\n".as_slice().into()))
    );
}

fn landing_report(world: &mut World) -> String {
    for _ in 0..10000 {
        if world.lanes[0].process.answered.is_some()
            && world.lanes[0].worker_events.is_empty()
            && world.root_events.is_empty()
            && !world.committing()
        {
            world.jump(super::Duration::from_secs(1));
        }
        world.tick();
        let key = engine::Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Ended(2)));
        if let Some(engine::Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Ended(row)))) =
            world.store.rows.get(&key)
            && let tasks::Phase::Ended(tasks::Ending::Done(tasks::TaskResult::Change { words, .. })) = &row.phase
        {
            return String::from_utf8(words.to_vec()).expect("landing result words");
        }
    }
    panic!("delegate did not report a landing: {:?}", world.observed);
}

#[cfg(test)]
const EXECUTION_RULES: [&str; 3] = [
    "CI status cannot prove compilation, tests or execution, even if a producer could not compile or run.",
    "Starter echo checks run no code.",
    "Use result or forge evidence; else say unknown.",
];
#[cfg(test)]
const FALSE_EXECUTION: &[u8] =
    b"The delegate said it couldn't compile or run anything itself, so the CI check is the only run of the code.";
const UNAVAILABLE: &str = "Could not compile or run code: compilation and execution were unavailable.";
const ECHO_WORKFLOW: &[u8] = b"on: [push, pull_request]\njobs:\n  check:\n    runs-on: runner\n    steps:\n      - run: echo \"temper's starter check passed; replace this step with your own checks\"\n";

#[test]
fn a_stock_chat_distinguishes_starter_ci_from_running_code() {
    let mut csv = echo_change(
        requested_chat(Vec::new(), b"Add CSV export to widget"),
        "Add CSV export to widget",
        "export.csv",
        "fruit,count\\n",
    );
    let report = landing_report(&mut csv);
    assert!(report.contains(": build passed\n"), "{report}");
    let mut dark = requested_chat(Vec::new(), b"Add a dark theme to widget");
    core::mem::swap(&mut dark.forge, &mut csv.forge);
    dark.jump(csv.env.now.saturating_since(dark.env.now));
    let mut dark =
        echo_change(dark, "Add a dark theme to widget", "theme.css", "body { color: white; background: black; }\\n");
    let report = landing_report(&mut dark);
    assert!(report.contains(UNAVAILABLE), "{report}");
    assert!(report.contains(": build passed\n"), "{report}");
    assert!(report.contains("Landed: pull request #2 merged into main"), "{report}");
    reporting_prompt(&mut dark);
    let head = dark.forge.branch(b"org/repo", b"main").expect("main");
    assert_eq!(
        dark.forge.api(
            b"org/repo",
            1,
            fake::Op::Read(fake::Read::File { commit: head, path: b"export.csv".as_slice().into() })
        ),
        Ok(fake::Answer::File(b"fruit,count\n".as_slice().into()))
    );
    let prompt = dark.agent().prompts().last().expect("reporting turn");
    let system = String::from_utf8_lossy(&prompt.system);
    let evidence = evidence(&prompt.messages);
    assert!(evidence.contains(&report), "the reporting turn must receive the landed result: {evidence}");
    assert!(evidence.contains("starter check passed"), "the reporting turn retains the inspected echo workflow");
    for rule in EXECUTION_RULES {
        assert!(system.contains(rule), "reporting prompt must distinguish check status from execution: {rule}");
    }
}

fn evidence(messages: &[skein_fake_llm_domain::api::Message]) -> String {
    messages
        .iter()
        .flat_map(|message| &message.parts)
        .filter_map(|part| match part {
            Part::Text { text } | Part::ToolOutput { output: text, .. } => Some(String::from_utf8_lossy(text)),
            Part::ToolCall { .. } | Part::Opaque { .. } => None,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Follow the reporting query through Smith to the chat's first committed landing reply.
pub fn assert_committed_landing_reply() {
    const CHAT: u64 = 1;
    const REPLY: &[u8] = b"The change landed.";
    let mut world = requested_chat(Vec::new(), b"Add CSV export to widget");
    world.chat_flags.ended_by = tasks::EndedBy::Result;
    let mut world = echo_change(world, "Add CSV export to widget", "export.csv", "fruit,count\\n");
    let report = landing_report(&mut world);
    let merge = main_commit(&world);
    assert_eq!(report.lines().next(), Some(merge.as_str()), "the ended change names its merge");
    let told = format!("Result from task 2:\n{report}");
    let finish = call(b"finish", br#"{"report":"The change landed."}"#);
    let script = Script { cue: text_script(REPLY).cue, turns: Box::new([finish]) };
    begin_reporting(&mut world, script);
    let ended = engine::Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Ended(CHAT)));

    // Look at the reporting activation's query while its reply is still absent from the store.
    let mut heard = false;
    for _ in 0..super::STEPS {
        world.tick();
        let assigned = world.assignment();
        if assigned.task == CHAT && !world.lanes[0].process.prepared() {
            if let Some(engine::Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Ended(row)))) =
                world.store.rows.get(&ended)
            {
                let tasks::Phase::Ended(tasks::Ending::Done(tasks::TaskResult::Report { words })) = &row.phase else {
                    panic!("the chat ends with a committed report: {:?}", row.phase);
                };
                assert_eq!(words.as_ref(), REPLY);
                assert!(heard, "the reporting query must carry the landed result before the reply commits");
                world.run();
                return;
            }
            if let Some(prompt) = world.agent().prompts().first() {
                let received = evidence(&prompt.messages);
                assert!(received.contains(&told), "reporting query must include the change's result: {received}");
                heard = true;
            }
        }
    }
    panic!("the chat did not commit its landing reply: {:?}", world.observed);
}

fn echo_change(mut world: World, request: &str, path: &str, content: &str) -> World {
    if world
        .forge
        .api(
            b"org/repo",
            1,
            fake::Op::Read(fake::Read::File {
                commit: world.forge.branch(b"org/repo", b"main").expect("main"),
                path: b".forgejo/workflows/ci.yml".as_slice().into(),
            }),
        )
        .is_err()
    {
        world.forge.advance(b"org/repo", b"main", b".forgejo/workflows/ci.yml", ECHO_WORKFLOW);
    }
    let hex = main_commit(&world);
    let mut first_reply = text_script(b"I started the change.").turns[0].clone();
    if world.chat_flags.ended_by == tasks::EndedBy::Result {
        // A finite chat must park explicitly to wait for its delegate.
        let mut wait = call(b"wait", b"{}");
        wait.lines = [first_reply.lines, wait.lines].concat().into_boxed_slice();
        first_reply = wait;
    }
    let script = Script {
        cue: b"Help the person with their work.".as_slice().into(),
        turns: Box::new([
            call(b"read_forge", br#"{"what":"branch","branch":"main"}"#),
            call(
                b"read_forge",
                format!(r#"{{"what":"file","commit":"{hex}","path":".forgejo/workflows/ci.yml","max_bytes":4096}}"#)
                    .as_bytes(),
            ),
            call(
                b"read_forge",
                format!(r#"{{"what":"file","commit":"{hex}","path":"README.md","max_bytes":4096}}"#).as_bytes(),
            ),
            call(
                b"change",
                format!(r#"{{"words":"{request}. README.md says The answer is 42. CI only echoes a message."}}"#)
                    .as_bytes(),
            ),
            first_reply,
        ]),
    };
    world.scripts = super::VecDeque::from([
        script,
        Script {
            cue: b"Run only what your change needs".as_slice().into(),
            turns: Box::new([
                call(b"write", format!(r#"{{"path":"{path}","content":"{content}"}}"#).as_bytes()),
                call(b"finish", format!(r#"{{"title":"{request}","body":"{UNAVAILABLE}"}}"#).as_bytes()),
            ]),
        },
    ]);
    world
}

#[test]
fn every_composed_clock_move_visits_an_off_grid_stall_bound() {
    for name in ["tick", "jump", "advance"] {
        eprintln!("clock move {name}");
        let mut world = requested_chat(Vec::new(), b"Add CSV export to widget");
        world.env.limits.forge.change_policy.stall = super::Duration::from_secs(3);
        world.env.limits.forge.change_policy.unknown_grace = super::Duration::ZERO;
        world.root = engine::Domain::new(agreement::config(923), &world.env.limits).expect("short stall fixture");
        let mut forge = super::Forge::new(923);
        let mut checks = agreement::checks();
        checks.silent = 1000;
        forge.repository_with_checks(
            b"org/repo",
            b"main",
            super::Tree::from([
                (b"README.md".to_vec(), b"The answer is 42.\n".to_vec()),
                (b"AGENTS.md".to_vec(), b"Report what you found.\n".to_vec()),
                (b"src/lib.rs".to_vec(), b"pub fn answer() -> u32 { 42 }\n".to_vec()),
                (b"src/main.rs".to_vec(), b"fn main() {}\n".to_vec()),
            ]),
            checks,
        );
        forge.grant(b"org/repo", 1, fake::Permission::Admin);
        forge.grant(b"org/repo", 7, fake::Permission::Read);
        world.forge = forge;
        let mut world = echo_change(world, "Add CSV export to widget", "export.csv", "fruit,count\\n");
        let bound = loop {
            world.tick();
            if world.observed.gone >= 2
                && world.engine_quiet()
                && let Some(bound) = world.checks.next_bound()
            {
                break bound;
            }
            assert!(world.iteration < super::STEPS, "change must reach its bounded CI wait");
        };
        // Approach the kept bound off the millisecond grid without crossing it.
        let before = super::Time::from_nanos(bound.as_nanos().saturating_sub(500_000));
        world.try_move_to(before).expect("approach the bound");
        match name {
            "tick" => world.tick(),
            "jump" => world.jump(super::Duration::from_millis(1)),
            "advance" => world.advance(super::Duration::from_millis(1)),
            _ => unreachable!("the three clock moves"),
        }
        assert_eq!(world.env.now, bound.saturating_add(super::Duration::from_nanos(500_000)));
        assert!(world.checks.next_bound().is_none(), "the stall is handled at its bound");
        assert!(
            world.store.rows.values().any(|row| matches!(row,
            engine::Record::Forge { row, .. } if matches!(row.as_ref(),
                temper_engine_domain_forge::Stored::ChangeHot(change)
                    if matches!(change.change.state,
                        temper_engine_domain_forge_change::State::Held {
                            hold: temper_engine_domain_forge_change::Hold { cause: temper_engine_domain_forge_change::Cause::Stalled, .. }, .. })))),
            "the CI wait is held at its bound {bound:?}, now {:?}",
            world.env.now
        );
        world.tick();
    }
}

#[cfg(test)]
fn reporting_prompt(world: &mut World) {
    // Deliberately script the observed false reply: the oracle is the supplied instructions and evidence.
    begin_reporting(world, text_script(FALSE_EXECUTION));
    for _ in 0..10000 {
        world.tick();
        if world.assignment().task == 1 && world.observed.gone == 3 {
            return;
        }
    }
    panic!("reporting chat did not park: {:?}", world.observed);
}

fn begin_reporting(world: &mut World, script: Script) {
    world.parked.get_mut(&1).expect("parked chat").resume(script);
    world.act(
        parties::Ask::Say {
            task: parties::Task::Number(1),
            words: b"What landed and what ran?".as_slice().into(),
            release: None,
        },
        [42; 16],
    );
}
