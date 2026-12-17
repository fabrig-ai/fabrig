//! Stock chat inspection and change routing across Smith and the engine.
//! Contract: temper/docs/design/domain/agent/tools-change.md, 1 and temper/docs/design/domain/agent/agents.md;
//! temper/docs/design/domain/forge/change/README.md, 1.
use super::{World, agreement, call, engine, fake, parties, tasks, text_script};
use skein_fake_llm_domain::api::{Part, Script, Turn};
#[cfg(test)]
use temper_fake_checkout::git::Remote;

#[cfg(test)]
const REQUEST: &[u8] = b"Add the line \"Tier walk: first.\" to the end of README.md in widget.";
const CUE: &[u8] = b"Work with your person on the code in your own copy.";
fn report_way(world: &mut World) {
    // These reporting stories observe only the check configured on the fake forge.
    use super::work_start as ways;
    ways::project_ways(world, b"offer = ['change']\n", &[("change", &ways::unreviewed_change())]);
    ways::project_chat_charter(world);
}

fn offer(title: &str, body: &str) -> Turn {
    let input = serde_json::json!({"fields":{"title":title,"body":body,"way":"change"}});
    call(b"deliver", input.to_string().as_bytes())
}

#[cfg(test)]
fn chat(turns: Vec<Turn>) -> World {
    requested_chat(turns, REQUEST)
}

fn requested_chat(turns: Vec<Turn>, request: &[u8]) -> World {
    chat_with_ways(turns, request, report_way)
}

fn chat_with_ways(turns: Vec<Turn>, request: &[u8], ways: fn(&mut World)) -> World {
    let script = Script { pace: None, cue: CUE.into(), turns: turns.into_boxed_slice() };
    let mut world =
        World::configured_limits(923, script.clone(), true, agreement::config, |limits| limits.fleet.slots = 1);
    ways(&mut world);
    world.scripts.push_back(script);
    world.work_start.entry = Some(super::work_start::chat(request));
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
        world.wait_tick();
        if world.observed.gone == 1 {
            let answer = world.agent().answer();
            assert!(matches!(answer, smith_domain_run::Answer::Parked { .. }), "{answer:?}");
            return;
        }
    }
    panic!("chat did not park: {:?}", world.observed);
}

#[cfg(test)]
fn assert_prompt(world: &World) {
    let prompt = &world.agent().prompts()[0];
    let system = String::from_utf8_lossy(&prompt.system);
    assert!(system.contains("Tell your person of an offer only as the delivery's answer names it"));
    assert!(system.contains("You start nothing yourself."));
    assert!(prompt.tools.iter().all(|tool| ![b"change".as_slice(), b"goal"].contains(&tool.name.as_ref())));
    assert!(
        skein_lib::bytes::find(&prompt.system, REQUEST).is_some()
            || prompt
                .messages
                .iter()
                .flat_map(|message| &message.parts)
                .any(|part| { matches!(part, Part::Text { text } if skein_lib::bytes::find(text, REQUEST).is_some()) })
    );
    assert!(world.assignment().run.policy.modify, "the stock chat may edit its own copy");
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
fn a_stock_chat_write_does_not_change_main() {
    copy_edit(b"write", br##"{"path":"README.md","content":"# widget\n\nTier walk: first.\n"}"##);
}

#[test]
fn a_stock_chat_edit_does_not_change_main() {
    copy_edit(
        b"edit",
        br#"{"path":"README.md","edits":[{"old":"The answer is 42.\n","new":"The answer is 42.\nTier walk: first.\n"}]}"#,
    );
}

#[cfg(test)]
fn copy_edit(tool: &[u8], arguments: &[u8]) {
    let mut turns =
        vec![call(b"list", br#"{"path":"."}"#), call(b"read", br#"{"path":"README.md"}"#), call(tool, arguments)];
    turns.extend(text_script(b"Added \"Tier walk: first.\" to the end of README.md.").turns);
    let mut world = chat(turns);
    let head = world.forge.branch(b"org/repo", b"main").expect("main exists");
    finish_chat(&mut world);
    assert!(
        world
            .agent()
            .disk()
            .files()
            .values()
            .any(|bytes| { bytes.windows(b"Tier walk: first.".len()).any(|line| line == b"Tier walk: first.") }),
        "the chat's copy contains the edit"
    );
    assert_eq!(world.forge.branch(b"org/repo", b"main"), Some(head));
    assert_no_landing(&world);
    assert_prompt(&world);
}

#[test]
fn a_separate_land_offer_pins_the_edited_readme() {
    use super::work_start as ways;
    const LAND: &[u8] = b"land";
    const README: &[u8] = b"README.md";
    let mut turns = vec![
        call(b"read", br#"{"path":"README.md"}"#),
        call(b"edit", br#"{"path":"README.md","edits":[{"old":"The answer is 42.\n","new":"The answer is 42.\nTier walk: first.\n"}]}"#),
        call(b"read", br#"{"path":"README.md"}"#),
        call(b"deliver", br#"{"fields":{"title":"Add tier walk line","body":"Append the requested line.","way":"land"}}"#),
    ];
    turns.extend(text_script(b"Offer 1, way land, is ready.").turns);
    let mut world = chat_with_ways(turns, REQUEST, |world| {
        ways::project_ways(world, b"offer = ['land']\n", &[("land", ways::stock_way_text(LAND))]);
        ways::project_chat_charter(world);
    });
    let main = world.forge.branch(b"org/repo", b"main").expect("main exists");
    finish_chat(&mut world);
    let copy = world.assignment().workspace.repositories[0].copy.as_ref().expect("the chat's checkout");
    let head = world.forge.branch(b"org/repo", &copy.offer).expect("the chat's offer ref");
    let prompt = world.agent().prompts().last().expect("prompt carrying the delivery result");
    let replies = evidence(&prompt.messages);
    assert!(replies.contains(&format!("pushed {} to branch ", commit_hex(head))));
    assert!(replies.contains("; offer 1, way `land`;"), "{replies}");
    assert_eq!(
        world.forge.api(b"org/repo", 1, fake::Op::Read(fake::Read::File { commit: head, path: README.into() })),
        Ok(fake::Answer::File(b"The answer is 42.\nTier walk: first.\n".as_slice().into()))
    );
    assert_eq!(world.forge.branch(b"org/repo", b"main"), Some(main));
    assert_no_landing(&world);
}

fn main_commit(world: &World) -> String {
    commit_hex(world.forge.branch(b"org/repo", b"main").expect("main exists"))
}

fn commit_hex(head: u64) -> String {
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
    let words = format!("{} Read README.md at {hex}: The answer is 42.\n", String::from_utf8_lossy(REQUEST));
    let turns = vec![
        call(b"read_forge", br#"{"what":"branch","branch":"main"}"#),
        call(
            b"read_forge",
            format!(r#"{{"what":"file","commit":"{hex}","path":"README.md","max_bytes":4096}}"#).as_bytes(),
        ),
        offer("Add tier walk line", &words),
        text_script(b"Offer 1 is ready for acceptance.").turns[0].clone(),
    ];
    world.scripts = super::VecDeque::from([Script { pace: None, cue: CUE.into(), turns: turns.into_boxed_slice() }]);
    (world, words)
}

#[test]
fn a_stock_chat_reads_then_starts_a_durable_change_without_a_workspace_edit() {
    let (mut world, words) = started_change();
    let head = world.forge.branch(b"org/repo", b"main").expect("main exists");
    finish_chat(&mut world);
    assert_prompt(&world);
    let started = b"Offer 1 is ready for acceptance.";
    assert!(
        world.store.rows.values().any(|row| matches!(row,
            engine::Record::Core(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::Turn(turn)))
                if turn.task == 1 && turn.transcript.windows(started.len()).any(|bytes| bytes == started)
        )),
        "the offer reply is durable"
    );
    assert!(world.agent().disk().files().values().any(|bytes| *bytes == b"The answer is 42.\n"));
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
    assert_no_landing(&world);
    assert_eq!(world.accept_offer(1, 200), 2);
    assert!(
        world.store.rows.values().any(|row| matches!(row,
            engine::Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(row)))
                if skein_lib::bytes::find(&row.spec.words, words.as_bytes()).is_some() && row.requester == tasks::Party::Task(1)
                    && matches!(row.executor(), tasks::Executor::Procedure { code: 2, .. })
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
        pace: None,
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

fn accept_change(world: &mut World) {
    for _ in 0..super::STEPS {
        if world.observed.gone != 0 {
            break;
        }
        world.wait_tick();
    }
    assert_eq!(world.observed.gone, 1, "the offering turn parked");
    assert_eq!(world.accept_offer(1, 200), 2);
}

fn landing_report(world: &mut World) -> String {
    accept_change(world);
    for _ in 0..10000 {
        if world.lanes[0].process.answered.is_some()
            && world.lanes[0].worker_events.is_empty()
            && world.root_events.is_empty()
            && !world.committing()
        {
            world.jump(super::Duration::from_secs(1));
        }
        world.wait_tick();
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
    let head = csv.forge.branch(b"org/repo", b"main").expect("first change landed");
    let files = csv.forge.tree(head);
    dark.forge.advance(b"org/repo", b"main", b"export.csv", files.get(b"export.csv".as_slice()).expect("CSV file"));
    let mut dark =
        echo_change(dark, "Add a dark theme to widget", "theme.css", "body { color: white; background: black; }\\n");
    let report = landing_report(&mut dark);
    assert!(report.contains(UNAVAILABLE), "{report}");
    assert!(report.contains(": build passed\n"), "{report}");
    assert!(report.contains("Landed: pull request #1 merged into main"), "{report}");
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
    let evidence = evidence(&prompt.messages);
    assert!(evidence.contains(&report), "the reporting turn must receive the landed result: {evidence}");
    assert!(evidence.contains("starter check passed"), "the reporting turn retains the inspected echo workflow");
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
    let world = requested_chat(Vec::new(), b"Add CSV export to widget");
    let mut world = echo_change(world, "Add CSV export to widget", "export.csv", "fruit,count\\n");
    let report = landing_report(&mut world);
    let merge = main_commit(&world);
    assert_eq!(report.lines().next(), Some(merge.as_str()), "the ended change names its merge");
    let told = format!("Result from task 2:\n{report}");
    begin_reporting(&mut world, text_script(REPLY));

    // Look at the reporting activation's query while its reply is still absent from the store.
    let mut heard = false;
    for _ in 0..super::STEPS {
        world.wait_tick();
        let assigned = world.assignment();
        if assigned.task == CHAT && !world.lanes[0].process.prepared() {
            if world.store.rows.values().any(|row| {
                matches!(row,
                    engine::Record::Core(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::Turn(turn)))
                        if turn.task == CHAT && turn.attempt == assigned.attempt
                            && skein_lib::bytes::find(&turn.transcript, REPLY).is_some()
                )
            }) {
                assert!(heard, "the reporting query must carry the landed result before the reply commits");
                world.run();
                let live = engine::Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Live(CHAT)));
                assert!(
                    matches!(world.store.rows.get(&live),
                        Some(engine::Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(row))))
                            if row.phase == tasks::Phase::Active(tasks::Active::Idle)
                    ),
                    "the chat parks after its reply"
                );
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
    let first_reply = text_script(b"Offer 1 is ready for acceptance.").turns[0].clone();
    let script = Script {
        pace: None,
        cue: CUE.into(),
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
            offer(request, "README.md says The answer is 42. CI only echoes a message."),
            first_reply,
            text_script(b"The change landed.").turns[0].clone(),
        ]),
    };
    world.scripts = super::VecDeque::from([
        script,
        Script {
            pace: None,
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
                (b".temper/landing.toml".to_vec(), super::FIXTURE_LANDING.to_vec()),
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
        report_way(&mut world);
        let mut world = echo_change(world, "Add CSV export to widget", "export.csv", "fruit,count\\n");
        accept_change(&mut world);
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
        world.wait_tick();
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
        [43; 16],
    );
}
