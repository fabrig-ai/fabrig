use serde_json::json;
use skein_lib::{List, Reader};
use smith_agent_process_world::{
    charter, program,
    program_world::{self, Case, Run},
};
use smith_channel::Record;
use smith_channel::{ModelFault, RunFailure, RunResult};
use smith_fake_claude::{Decision, End, Mcp, Seen, Step, Story, Turn};

fn charter_tools() -> Box<[u8]> {
    charter_mode(smith_charter::Mode::Finite)
}

fn charter_mode(mode: smith_charter::Mode) -> Box<[u8]> {
    smith_agent_process_world::wire::edit_charter(&charter(), |parts| {
        parts.mode = mode;
        if parts.mode == smith_charter::Mode::Open {
            parts.waiting = skein_lib::Duration::from_millis(10);
        }
        smith_agent_process_world::wire::budget(parts, 8, 20);
        let mut tools = parts.tools.clone();
        if parts.mode == smith_charter::Mode::Open {
            tools.wait = true;
            tools.deliver = None;
        }
        tools.families = smith_charter::Families { inspect: true, modify: true, shell: true, agents: false };
        tools.host = List::with_capacity(1);
        tools
            .host
            .push(smith_charter::HostTool {
                reserve: false,
                name: b"lookup".as_slice().into(),
                description: b"Look up".as_slice().into(),
                input: br#"{"type":"object","properties":{}}"#.as_slice().into(),
                effect: smith_charter::Effect::Read,
                deadline: skein_lib::Duration::from_secs(1),
            })
            .expect("host tool");
        parts.tools = tools;
    })
}

fn finish() -> Step {
    Step::Outcome { input: json!({"outcome":{"form":"report","text":"done","fields":{}}}) }
}

fn read(path: &str) -> Step {
    Step::Builtin { tool: "Read".into(), input: json!({"file_path":path}), result: "file text".into() }
}

fn run(story: &Story) -> Run {
    program_world::run(Case::Tools, story, Some(b"claude.ai"), &charter_tools(), &program(b"source"), None)
}

fn steps(steps: Vec<Step>) -> Run {
    run(&Story { turns: vec![Turn::new(steps)], ..Default::default() })
}

fn accepted(run: &Run) {
    assert!(
        matches!(&run.answer().expect("answer").result, RunResult::Accepted(_)),
        "answer={:?} stderr={}",
        run.answer(),
        String::from_utf8_lossy(&run.errors)
    );
}

fn turns(run: &Run) -> Vec<smith_transcript::Turn> {
    run.frames
        .iter()
        .filter(|frame| frame.kind == 0x0109)
        .map(|frame| {
            let turn = smith_channel::Turn::decode(&smith_channel::CEILINGS, &mut Reader::new(&frame.body))
                .expect("channel turn");
            smith_transcript::Turn::decode(&smith_transcript::CEILINGS, &mut Reader::new(turn.body.as_ref()))
                .expect("turn body")
        })
        .collect()
}

fn told_result(run: &Run, tool: &[u8], input: &serde_json::Value) -> smith_transcript::ToolResult {
    let mut call_id = None;
    let mut results = Vec::new();
    for turn in turns(run) {
        for message in turn.messages.as_slice() {
            for block in message.blocks.as_slice() {
                match block {
                    smith_transcript::Block::Call(call) if call.name.as_ref() == tool => {
                        call_id = Some(call.id.as_ref().to_vec());
                        assert_eq!(
                            &serde_json::from_slice::<serde_json::Value>(call.input.as_ref()).expect("input"),
                            input
                        );
                    }
                    smith_transcript::Block::Result(result) => results.push(result.clone()),
                    smith_transcript::Block::Text(_)
                    | smith_transcript::Block::Refusal(_)
                    | smith_transcript::Block::Call(_)
                    | smith_transcript::Block::Opaque(_) => {}
                }
            }
        }
    }
    let id = call_id.expect("tool call is told");
    results.into_iter().find(|result| result.id.as_ref() == id).expect("tool result is told")
}

fn result(run: &Run, path: &str, expected: &[u8], error: bool) {
    let result = told_result(run, b"Read", &json!({"file_path":path}));
    let smith_transcript::Returned::Said(said) = &result.returned else { panic!("built-in text") };
    assert_eq!(said.text.as_ref(), expected);
    assert_eq!(said.error, error);
}

#[test]
fn a_program_grant_starts_claude_with_its_tools() {
    let run = steps(vec![finish()]);
    accepted(&run);
    let arguments = &run.invocations[1].arguments;
    let index = arguments.iter().position(|argument| argument == "--tools").expect("tools flag");
    assert_eq!(arguments[index + 1], "Read,Glob,Grep,Write,Edit,Bash");
    assert_eq!(
        run.seen[0],
        Seen::Settings {
            allow: vec!["mcp__smith".into()],
            ask: ["Read", "Glob", "Grep", "Write", "Edit", "Bash"].map(str::to_owned).into(),
            deny: vec![],
            keys: vec!["permissions".into()]
        }
    );
}

#[test]
fn a_program_discovers_modern_mcp_and_finishes() {
    let input = json!({"outcome":{"form":"report","text":"done","fields":{}}});
    let story = Story {
        mcp: Mcp::Discover,
        turns: vec![Turn::new(vec![Step::Call { tool: "finish".into(), input: input.clone() }])],
        ..Story::default()
    };
    let run = run(&story);
    accepted(&run);
    let result = told_result(&run, b"finish", &input);
    let smith_transcript::Returned::Said(said) = &result.returned else { panic!("finish result") };
    assert_eq!(said.text.as_ref(), b"accepted");
    assert!(!said.error);
}

#[test]
fn a_program_exec_offers_the_live_claude_story_s_tools() {
    use smith_events::{Event, Family};

    let story = Story { turns: vec![Turn::new(vec![finish()])], ..Story::default() };
    let run = program_world::run(Case::Events, &story, Some(b"claude.ai"), &charter_tools(), &program(b"source"), None);
    accepted(&run);
    assert_eq!(run.exits, [skein_io::kernel::Exit::Code(0); 5], "all hosted processes exit successfully");
    let started = run
        .events
        .iter()
        .find_map(|record| match &record.event {
            Event::RunStarted(start) => Some(start),
            _ => None,
        })
        .expect("program admission event");
    assert_eq!(started.tools.families.as_slice(), [Family::Inspect, Family::Modify, Family::Shell]);
    let tools = run
        .events
        .iter()
        .find_map(|record| match &record.event {
            Event::ResponseStarted(start) => {
                start.prompt.as_ref().and_then(|prompt| prompt.tools.as_ref()).filter(|tools| !tools.is_empty())
            }
            _ => None,
        })
        .expect("the first prompt's offered tools");
    let tools: Vec<&[u8]> = tools.iter().map(AsRef::as_ref).collect();
    if let Some(fault) = smith_agent_process_world::program_contract::offered_tools_fault(&tools) {
        panic!("{fault}");
    }
}

#[test]
fn a_built_in_call_is_told_with_its_text() {
    let run = steps(vec![read("a"), finish()]);
    accepted(&run);
    result(&run, "a", b"file text", false);
    let start = run
        .events
        .iter()
        .find_map(|record| match &record.event {
            smith_events::Event::ToolStarted(start) if start.tool.as_ref() == b"Read" => Some(start),
            _ => None,
        })
        .expect("tool.started");
    assert_eq!(start.source, smith_events::Source::Workspace);
    let completed = run
        .events
        .iter()
        .find_map(|record| match &record.event {
            smith_events::Event::ToolCompleted(done) if done.call == start.call => Some(done),
            _ => None,
        })
        .expect("tool.completed");
    assert_eq!(completed.bytes, 9);
    assert_eq!(completed.verdict, smith_events::Verdict::Result);
    assert!(run.seen.contains(&Seen::Prompted { tool: "Read".into(), decision: Decision::Allow { unchanged: true } }));
}

#[test]
fn a_read_outside_the_workspace_is_denied() {
    let run = steps(vec![read("/etc/passwd"), finish()]);
    accepted(&run);
    result(&run, "/etc/passwd", b"path is outside the workspace: /etc/passwd", true);
    assert!(run.seen.contains(&Seen::Prompted {
        tool: "Read".into(),
        decision: Decision::Deny("path is outside the workspace: /etc/passwd".into())
    }));
}

#[test]
fn a_built_in_after_a_host_call_runs() {
    let run = steps(vec![
        Step::Together(vec![Step::Call { tool: "lookup".into(), input: json!({}) }, read("/library/a")]),
        finish(),
    ]);
    accepted(&run);
    result(&run, "/library/a", b"file text", false);
    assert!(run.seen.contains(&Seen::Called { tool: "lookup".into(), error: false }));
    assert!(run.seen.contains(&Seen::Prompted { tool: "Read".into(), decision: Decision::Allow { unchanged: true } }));
}

#[test]
fn an_ungranted_built_in_in_init_fails_the_start() {
    let mut story = Story { turns: vec![Turn::new(vec![finish()])], ..Default::default() };
    story.init.extra_tools.push("WebFetch".into());
    let run = run(&story);
    let answer = run.answer().expect("failure");
    let RunResult::Failed(failed) = &answer.result else { panic!("program failure: {answer:?}") };
    let RunFailure::Model(model) = &failed.reason else { panic!("model failure") };
    assert!(
        matches!( &model.value, ModelFault::Program(fault) if fault.exit.is_none() && fault.detail.as_ref() == b"smith: the program offers a built-in tool the run did not grant")
    );
}

fn edit(path: &str, old: &str, new: &str) -> Step {
    Step::Act { tool: "Edit".into(), input: json!({"file_path":path,"old_string":old,"new_string":new}) }
}

#[test]
fn delivery_is_refused_while_a_native_write_is_still_outstanding() {
    const REFUSAL: &str =
        "Wait for the mutation result, verify the intended change, then retry deliver in a separate assistant message.";
    const WRITTEN: &str = "written before retry\n";
    let charter = smith_agent_process_world::wire::edit_charter(&charter_tools(), |parts| {
        // A delivery grant requires the fixture's one-minute check reserve.
        parts.budget.time = skein_lib::Duration::from_secs(120);
        parts.budget.reserve.time = skein_lib::Duration::from_secs(60);
        parts.tools.deliver =
            Some(smith_charter::ChangeRule { checks_must_pass: true, fields: List::with_capacity(0) });
    });
    let delivery = json!({"fields":{}});
    let write = json!({"file_path":"a","content":WRITTEN});
    // Together emits both blocks, then waits for the first MCP reply before
    // asking permission for the write. Waiting for its result would deadlock.
    let story = Story {
        turns: vec![Turn::new(vec![
            Step::Together(vec![
                Step::CallChecked { tool: "deliver".into(), input: delivery, contains: REFUSAL.into() },
                Step::Act { tool: "Write".into(), input: write.clone() },
            ]),
            finish(),
        ])],
        ..Story::default()
    };
    let run = program_world::run(Case::Tools, &story, Some(b"claude.ai"), &charter, &program(b"source"), None);
    assert!(
        !run.frames.iter().any(|frame| frame.kind == smith_channel::kind::CALL),
        "the mixed batch must issue no host call"
    );
    accepted(&run);
    assert!(run.seen.contains(&Seen::Called { tool: "deliver".into(), error: true }));
    assert_eq!(run.workspace_file.as_deref(), Some(WRITTEN.as_bytes()));
    let result = told_result(&run, b"Write", &write);
    let smith_transcript::Returned::Said(said) = result.returned else { panic!("native result: {result:?}") };
    assert_eq!(said.text.as_ref(), b"Wrote file.");
    assert!(!said.error);
}

#[test]
fn a_program_edits_its_workspace_through_the_prompt() {
    for path in ["a", "/work/repo/a"] {
        let run = steps(vec![edit(path, "before", "after"), finish()]);
        accepted(&run);
        assert_eq!(run.workspace_file.as_deref(), Some(b"after\n".as_slice()));
        assert!(
            run.seen.contains(&Seen::Prompted { tool: "Edit".into(), decision: Decision::Allow { unchanged: true } })
        );
        assert!(run.seen.contains(&Seen::Acted { tool: "Edit".into(), path: path.into(), error: false }));
    }
}

#[test]
fn an_edit_outside_the_workspace_is_denied_and_nothing_changes() {
    let run = steps(vec![edit("/outside/a", "outside", "changed"), finish()]);
    accepted(&run);
    assert_eq!(run.outside_file.as_deref(), Some(b"outside text".as_slice()));
    assert_eq!(run.workspace_file.as_deref(), Some(b"before\n".as_slice()));
    assert!(run.seen.contains(&Seen::Prompted {
        tool: "Edit".into(),
        decision: Decision::Deny("path is outside the workspace: /outside/a".into())
    }));
    assert!(!run.seen.iter().any(|seen| matches!(seen, Seen::Acted { .. })));
}

#[test]
fn a_program_reads_its_absolute_library_path() {
    let run = steps(vec![Step::Act { tool: "Read".into(), input: json!({"file_path":"/library/a"}) }, finish()]);
    accepted(&run);
    result(&run, "/library/a", b"library text", false);
    assert_eq!(run.library_file.as_deref(), Some(b"library text".as_slice()));
    assert!(run.seen.contains(&Seen::Acted { tool: "Read".into(), path: "/library/a".into(), error: false }));
}

#[test]
fn a_nested_host_input_is_told_and_answered() {
    // Object/key/array tokens: 5 + 27 * 6 + one extra scalar = 168.
    // Each array/object boundary is a token, as in skein's JSON document.
    const ENTRIES: usize = 27;
    let mut queries = vec![json!([{}, {}]); ENTRIES];
    queries[0] = json!([{}, {}, 0]);
    let input = json!({"queries":queries});
    let run = steps(vec![Step::Call { tool: "lookup".into(), input: input.clone() }, finish()]);
    accepted(&run);
    let result = told_result(&run, b"lookup", &input);
    let smith_transcript::Returned::Said(said) = &result.returned else { panic!("host answer") };
    assert_eq!(said.text.as_ref(), b"found");
    assert!(!said.error);
    assert!(run.seen.contains(&Seen::Called { tool: "lookup".into(), error: false }));
}

#[derive(Debug)]
enum Reaches {
    Whole,
    Refused(ArgumentLimit),
}

#[derive(Debug)]
enum ArgumentLimit {
    ProgramInput(u32),
    HostInput,
}

#[test]
fn a_large_host_argument_reaches_the_host_or_names_its_limit() {
    // First limits: 10,662/65,536 meets program Bound::Input ("tool input bytes"),
    // 65,532 bytes: (10,662 + 256 path bytes + 4 framing bytes) * 6.
    // 100,000/100,001 meets domain host_input_bytes; the other rows reach the host.
    // Keep the declared payload within the transcript ceiling for rendered feedback.
    for (declared, argument, reaches) in [
        (10_662, 10_000, Reaches::Whole),
        (10_662, 65_536, Reaches::Refused(ArgumentLimit::ProgramInput(65_532))),
        (100_000, 65_536, Reaches::Whole),
        (100_000, 100_000, Reaches::Whole),
        (100_000, 100_001, Reaches::Refused(ArgumentLimit::HostInput)),
    ] {
        eprintln!("declared={declared} argument={argument} expected={reaches:?}");
        // {"text":""} contributes eleven bytes to the whole JSON input.
        let input = json!({"text":"x".repeat(argument - 11)});
        let encoded = serde_json::to_vec(&input).expect("argument JSON");
        assert_eq!(encoded.len(), argument);
        let story = Story {
            turns: vec![Turn::new(vec![Step::Call { tool: "lookup".into(), input: input.clone() }, finish()])],
            ..Story::default()
        };
        let run = program_world::run(
            Case::Payload { tool_payload: declared },
            &story,
            Some(b"claude.ai"),
            &charter_tools(),
            &program(b"source"),
            None,
        );
        let calls: Vec<_> = run
            .frames
            .iter()
            .filter(|frame| frame.kind == 0x0107)
            .map(|frame| {
                smith_channel::Call::decode(&smith_channel::CEILINGS, &mut Reader::new(&frame.body)).expect("host call")
            })
            .collect();
        match reaches {
            Reaches::Whole => {
                accepted(&run);
                let result = told_result(&run, b"lookup", &input);
                let smith_transcript::Returned::Said(said) = &result.returned else { panic!("host answer") };
                assert_eq!(calls.len(), 1);
                // The host boundary receives the whole JSON, including its framing.
                let smith_channel::Ask::Host(host) = &calls[0].ask else { panic!("host lookup") };
                assert_eq!(host.input.as_ref(), encoded);
                assert_eq!(said.text.as_ref(), b"found");
                assert!(!said.error);
            }
            Reaches::Refused(limit) => {
                assert!(calls.is_empty(), "a refused call never reaches the host");
                match limit {
                    ArgumentLimit::ProgramInput(bound) => {
                        let answer = run.answer().expect("failure");
                        let RunResult::Failed(failed) = &answer.result else { panic!("program input failure") };
                        let RunFailure::Model(model) = &failed.reason else { panic!("model failure") };
                        let ModelFault::Program(fault) = &model.value else { panic!("program failure") };
                        assert_eq!(
                            fault.detail.as_ref(),
                            format!("smith: program assistant: tool input bytes: value {argument}, bound {bound}")
                                .as_bytes()
                        );
                    }
                    ArgumentLimit::HostInput => {
                        accepted(&run);
                        let result = told_result(&run, b"lookup", &input);
                        let smith_transcript::Returned::Said(said) = &result.returned else { panic!("host refusal") };
                        assert!(said.error);
                        assert_eq!(said.text.as_ref(), b"host-rejected reason=too-large");
                    }
                }
            }
        }
    }
}

// Two API messages (lookup, then reply) at the existing per-message spend
// fixture's input count. The thinking estimate is included in output_tokens.
const THINKING_MESSAGES: u32 = 2;
const THINKING_SPEND: u64 = 2;

// Finite adds one StructuredOutput completion; its result supplies finish's
// input within that same completion, without another model turn.
const FINITE_THINKING_MESSAGES: u32 = 3;
const FINITE_THINKING_SPEND: u64 = 3;

fn thinking_story() -> Story {
    Story {
        turns: vec![Turn {
            end: End::Success {
                structured_output: Some(json!({"outcome":{"form":"report","text":"done","fields":{}}})),
            },
            ..Turn::new(vec![
                Step::Think {
                    tokens: 100,
                    step: Box::new(Step::CallChecked {
                        tool: "lookup".into(),
                        input: json!({}),
                        contains: "found".into(),
                    }),
                },
                Step::Text("Reply after found.".into()),
            ])
        }],
        usage: smith_fake_claude::Usage { input_tokens: 600_000, output_tokens: 154 },
        ..Story::default()
    }
}

fn thinking_reply(run: &Run, messages: u32, spend: u64) {
    assert_eq!(run.answer().expect("answer").turns, messages);
    assert_eq!(run.answer().expect("answer").spent, spend);
    assert!(run.seen.contains(&Seen::Called { tool: "lookup".into(), error: false }));
    let result = told_result(run, b"lookup", &json!({}));
    let smith_transcript::Returned::Said(said) = &result.returned else { panic!("host answer") };
    assert_eq!(said.text.as_ref(), b"found");
    let replies: Vec<_> = turns(run)
        .into_iter()
        .flat_map(|turn| {
            turn.messages
                .as_slice()
                .iter()
                .filter(|message| message.role == smith_transcript::Role::Assistant)
                .flat_map(|message| message.blocks.as_slice())
                .filter_map(|block| match block {
                    smith_transcript::Block::Text(text) => Some(text.text.as_ref().to_vec()),
                    smith_transcript::Block::Call(_)
                    | smith_transcript::Block::Result(_)
                    | smith_transcript::Block::Refusal(_)
                    | smith_transcript::Block::Opaque(_) => None,
                })
                .collect::<Vec<_>>()
        })
        .collect();
    assert_eq!(replies, [b"Reply after found.".to_vec()]);
}

#[test]
fn a_finite_thinking_turn_calls_then_replies_once() {
    let run = run(&thinking_story());
    accepted(&run);
    thinking_reply(&run, FINITE_THINKING_MESSAGES, FINITE_THINKING_SPEND);
    let result = told_result(&run, b"finish", &json!({"form":"report","text":"done","fields":{}}));
    let smith_transcript::Returned::Said(said) = &result.returned else { panic!("program result") };
    assert_eq!(said.text.as_ref(), b"accepted");
    assert!(!said.error);
}

#[test]
fn an_open_thinking_turn_calls_then_replies_once() {
    let run = program_world::open(&thinking_story(), &charter_mode(smith_charter::Mode::Open), &[]);
    assert!(matches!(&run.answer().expect("answer").result, RunResult::Parked), "{:?}", run.answer());
    thinking_reply(&run, THINKING_MESSAGES, THINKING_SPEND);
}

fn coder_charter(modify: bool) -> Box<[u8]> {
    smith_agent_process_world::wire::edit_charter(&charter_tools(), |parts| {
        let mut tools = parts.tools.clone();
        tools.families = smith_charter::Families { inspect: true, modify, shell: false, agents: false };
        parts.tools = tools;
    })
}

fn remove(path: &str, contains: &str) -> Step {
    Step::CallChecked { tool: "remove".into(), input: json!({"path":path}), contains: contains.into() }
}

fn native_read(input: serde_json::Value) -> Step {
    Step::Act { tool: "Read".into(), input }
}

fn coder_story(steps: Vec<Step>) -> Story {
    Story { turns: vec![Turn::new(steps)], observe_tools: true, ..Story::default() }
}

fn coder_steps(steps: Vec<Step>) -> Run {
    program_world::run(
        Case::Tools,
        &coder_story(steps),
        Some(b"claude.ai"),
        &coder_charter(true),
        &program(b"source"),
        None,
    )
}

fn coder_removed(run: &Run, error: bool) {
    accepted(run);
    assert!(
        run.seen.contains(&Seen::Called { tool: "remove".into(), error }),
        "observed: {:?}; file: {:?}",
        run.seen,
        run.workspace_file
    );
    assert!(
        run.seen.iter().any(|seen| matches!(seen, Seen::Tools { names } if names.iter().any(|name| name == "remove")))
    );
    let arguments = &run.invocations[1].arguments;
    let index = arguments.iter().position(|argument| argument == "--tools").expect("tools flag");
    assert_eq!(arguments[index + 1], "Read,Glob,Grep,Write,Edit");
}

#[test]
fn a_program_removes_a_file_after_a_whole_native_read() {
    let run = coder_steps(vec![native_read(json!({"file_path":"a"})), remove("a", "removed"), finish()]);
    coder_removed(&run, false);
    assert!(run.workspace_file.is_none());
}

#[test]
fn a_program_remove_after_a_partial_native_read_asks_for_the_whole_file() {
    // The one-line fixture fits this window; field presence still makes it partial.
    for field in ["offset", "limit"] {
        let mut input = json!({"file_path":"a"});
        input[field] = json!(1);
        let run = coder_steps(vec![native_read(input), remove("a", "read the file whole"), finish()]);
        coder_removed(&run, true);
        let result = told_result(&run, b"remove", &json!({"path":"a"}));
        let smith_transcript::Returned::Outcome(outcome) = &result.returned else { panic!("owned refusal") };
        assert_eq!((&outcome.value), &smith_transcript::Outcome::NotRead);
        assert_eq!(run.workspace_file.as_deref(), Some(b"before\n".as_slice()));
    }
}

#[test]
fn a_partial_native_read_keeps_an_earlier_whole_read_version() {
    let run = coder_steps(vec![
        native_read(json!({"file_path":"a"})),
        native_read(json!({"file_path":"a","limit":1})),
        remove("a", "removed"),
        finish(),
    ]);
    coder_removed(&run, false);
    assert!(run.workspace_file.is_none());
}

#[test]
fn a_program_removes_the_version_its_native_write_or_edit_leaves() {
    for step in [
        Step::Act { tool: "Write".into(), input: json!({"file_path":"a","content":"written\n"}) },
        edit("a", "before", "edited"),
    ] {
        let run = coder_steps(vec![step, remove("a", "removed"), finish()]);
        coder_removed(&run, false);
        assert!(run.workspace_file.is_none());
    }
}

#[test]
fn an_allowed_native_edit_error_still_teaches_the_file_version() {
    let run = coder_steps(vec![edit("a", "absent", "unused"), remove("a", "removed"), finish()]);
    coder_removed(&run, false);
    assert!(run.seen.contains(&Seen::Acted { tool: "Edit".into(), path: "a".into(), error: true }));
    assert!(run.workspace_file.is_none());
}

#[test]
fn a_program_remove_refuses_a_file_changed_after_its_native_snapshot() {
    let story = coder_story(vec![native_read(json!({"file_path":"a"})), remove("a", "file changed"), finish()]);
    let run = program_world::run_after_snapshot(&story, &coder_charter(true));
    coder_removed(&run, true);
    let result = told_result(&run, b"remove", &json!({"path":"a"}));
    let smith_transcript::Returned::Outcome(outcome) = &result.returned else { panic!("owned refusal") };
    assert_eq!((&outcome.value), &smith_transcript::Outcome::Stale);
    assert!(run.snapshot_changed);
    assert_eq!(run.workspace_file.as_deref(), Some(b"world!\n".as_slice()));
}

#[test]
fn a_program_removes_an_empty_directory_without_reading_it() {
    let run = coder_steps(vec![remove("empty", "removed"), finish()]);
    coder_removed(&run, false);
    assert!(!run.workspace_empty_directory);
    assert_eq!(run.workspace_file.as_deref(), Some(b"before\n".as_slice()));
}

#[test]
fn a_program_without_modify_has_no_remove_tool() {
    let run = program_world::run(
        Case::Tools,
        &coder_story(vec![finish()]),
        Some(b"claude.ai"),
        &coder_charter(false),
        &program(b"source"),
        None,
    );
    accepted(&run);
    let inventories: Vec<_> = run
        .seen
        .iter()
        .filter_map(|seen| match seen {
            Seen::Tools { names } => Some(names),
            Seen::Fault { .. }
            | Seen::Selected { .. }
            | Seen::Interrupted
            | Seen::Terminated
            | Seen::Settings { .. }
            | Seen::UnreadableSettings
            | Seen::Acted { .. }
            | Seen::Bash { .. }
            | Seen::Called { .. }
            | Seen::ReportedCall { .. }
            | Seen::ReplyMismatch { .. }
            | Seen::Prompted { .. } => None,
        })
        .collect();
    assert_eq!(inventories.len(), 1);
    assert!(!inventories[0].iter().any(|name| name == "remove"));
    assert!(run.workspace_empty_directory);
}

#[test]
fn a_program_wait_and_reply_do_not_park_over_background_bash() {
    use smith_channel::kind::{BACKGROUND, BACKGROUND_ENDED, WAITING};
    const WORDS: &str = "Run the brief's exit tests";
    const INSTRUCTION: &str = "Cannot go idle: parking now would end the run and stop background command: Run the brief's exit tests. Wait on it with a foreground `Bash` call that returns once it has ended, or stop it first if no longer needed.";
    let charter = smith_agent_process_world::wire::edit_charter(&charter_mode(smith_charter::Mode::Open), |parts| {
        parts.waiting = skein_lib::Duration::ZERO;
        parts.brief = List::from_boxed(Box::new([smith_charter::Section {
            title: Box::from(*b"Task"),
            body: Box::from(*b"Run the tests and park."),
        }]));
    });
    let wait = || Step::Call { tool: "wait".into(), input: json!({}) };
    let notice = |id: &str| Step::TaskNotification { task_id: id.into(), status: "completed".into() };
    for reply in [false, true] {
        let mut steps = vec![
            Step::BackgroundBash {
                input: json!({"command":"cargo test", "run_in_background":true, "description":WORDS}),
                result: "Command running in background".into(),
                task_id: Some("b1".into()),
            },
            notice("unrelated"),
        ];
        let turns = if reply {
            steps.push(Step::Text("Tests are running.".into()));
            vec![Turn::new(steps), Turn::new(vec![notice("b1"), Step::Text("Tests ended.".into())])]
        } else {
            steps.push(Step::CallChecked { tool: "wait".into(), input: json!({}), contains: INSTRUCTION.into() });
            steps.extend([notice("b1"), notice("b1"), wait()]);
            vec![Turn::new(steps)]
        };
        let run = program_world::run(
            Case::Tools,
            &Story { turns, ..Story::default() },
            Some(b"claude.ai"),
            &charter,
            &program(b"source"),
            None,
        );
        let answer = run.answer().expect("final answer");
        assert_eq!(answer.result, RunResult::Parked, "{:?}", run.errors);
        assert!(answer.cut_short.is_empty());
        let notices: Vec<_> =
            run.frames.iter().filter(|frame| matches!(frame.kind, BACKGROUND | BACKGROUND_ENDED | WAITING)).collect();
        assert_eq!(
            notices.iter().map(|frame| frame.kind).collect::<Vec<_>>(),
            [BACKGROUND, BACKGROUND_ENDED, WAITING],
            "seen={:?}, received={:?}",
            run.seen,
            run.received
        );
        let started = smith_channel::Background::decode(&smith_channel::CEILINGS, &mut Reader::new(&notices[0].body))
            .expect("background start");
        assert_eq!((started.number, started.description.as_deref()), (1, Some(WORDS.as_bytes())));
        let ended =
            smith_channel::BackgroundEnded::decode(&smith_channel::CEILINGS, &mut Reader::new(&notices[1].body))
                .expect("background end");
        assert_eq!(ended.number, started.number);
        if reply {
            let input = run.received.last().expect("continued after reply");
            assert!(format!("{input:?}").contains(INSTRUCTION));
            assert_eq!(answer.turns, 3, "Bash result, real first reply and final reply");
        } else {
            assert!(run.seen.contains(&Seen::Called { tool: "wait".into(), error: true }));
            assert!(!run.seen.contains(&Seen::ReplyMismatch { tool: "wait".into() }));
        }
    }
}
