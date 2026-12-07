//! Opt-in checks of the real program's contracts (smith/docs/design/protocol/programs.md, 8;
//! smith/docs/design/protocol/programs-claude-code.md, 1.3 and 1.7).
use skein_lib::Duration;
use skein_world::{Deadline, Expired};
use std::{
    io::{BufRead, BufReader, Write},
    process::{Child, Command, Stdio},
    sync::mpsc,
};

use smith_agent_process_world::probe::Probe;

// Observe fields only when an event arrives; never spend to force a window.
fn probe_usage_fields(info: &serde_json::Value) {
    assert!(["allowed", "allowed_warning", "rejected"].contains(&info["status"].as_str().expect("usage status")));
    if let Some(label) = info.get("rateLimitType").filter(|value| !value.is_null()) {
        let label = label.as_str().expect("usage window label");
        assert!(!label.is_empty() && label.len() <= 32, "bounded usage label");
        assert!(label.bytes().all(|byte| (b' '..=b'~').contains(&byte)), "printable ASCII usage label");
    }
    if let Some(reset) = info.get("resetsAt").filter(|value| !value.is_null()) {
        assert!(reset.as_u64().is_some(), "a window reset is non-negative integer Unix seconds");
    }
    if let Some(used) = info.get("utilization").filter(|value| !value.is_null()) {
        assert!(used.is_number(), "the provider reports a numeric fraction");
    }
}

struct Live {
    child: Child,
    probe: Probe,
    messages: mpsc::Receiver<serde_json::Value>,
    configuration: std::path::PathBuf,
}

#[derive(Clone, Copy, Default)]
#[expect(clippy::struct_excessive_bools, reason = "each flag selects an independent live protocol probe")]
struct Options<'a> {
    permission: bool,
    thinking: bool,
    schema: Option<&'a str>,
    non_object: bool,
    summary: bool,
    large_argument: bool,
    modern_mcp: bool,
}

impl Live {
    fn start(text: &str, options: Options<'_>) -> Self {
        let root = std::env::var_os("SMITH_LIVE").filter(|value| !value.is_empty()).expect("$SMITH_LIVE unset");
        let root = smith_bench::guard::write_path(std::path::Path::new(&root)).expect("guarded $SMITH_LIVE");
        let configuration = std::env::var_os("SMITH_LIVE_CLAUDE")
            .filter(|value| !value.is_empty())
            .map_or_else(|| root.join("programs/claude"), std::path::PathBuf::from);
        let configuration = guarded_configuration(&configuration);
        assert!(
            std::fs::symlink_metadata(&configuration).is_ok(),
            "no configured Claude directory: set SMITH_LIVE_CLAUDE or prepare $SMITH_LIVE/programs/claude"
        );
        Self::start_with_configuration(text, options, configuration)
    }

    fn start_with_configuration(text: &str, options: Options<'_>, configuration: std::path::PathBuf) -> Self {
        let Options { permission, thinking, schema, non_object, summary, large_argument, modern_mcp } = options;
        let probe = Probe::new();
        let mcp = if modern_mcp {
            discovering_server(&probe)
        } else if large_argument {
            argument_server(&probe)
        } else if permission || thinking || schema.is_some() || non_object {
            prompt_server(&probe, thinking || schema.is_some(), non_object)
        } else {
            r#"{"mcpServers":{}}"#.into()
        };
        let mut arguments = vec!["--session-id", &probe.session];
        if !summary {
            arguments.extend(["--mcp-config", &mcp]);
        }
        arguments.extend([
            "--tools",
            if permission || schema.is_some() { "Read" } else { "" },
            "--max-turns",
            if permission || thinking || schema.is_some() || large_argument || modern_mcp { "4" } else { "1" },
        ]);
        if permission {
            arguments.extend([
                "--permission-prompt-tool",
                "mcp__smith__permission_prompt",
                "--settings",
                r#"{"permissions":{"allow":["mcp__smith"],"ask":["Read"]}}"#,
            ]);
        }
        if large_argument {
            arguments.extend(["--settings", r#"{"permissions":{"allow":["mcp__smith"]}}"#]);
        }
        if modern_mcp {
            arguments.extend(["--settings", r#"{"permissions":{"allow":["mcp__modern"]}}"#]);
        }
        if thinking {
            arguments.extend(["--effort", "high", "--settings", r#"{"permissions":{"allow":["mcp__smith"]}}"#]);
        }
        if let Some(schema) = schema {
            arguments.extend(["--json-schema", schema, "--settings", r#"{"permissions":{"allow":["mcp__smith"]}}"#]);
        }
        let (child, messages) = Self::spawn_model(
            probe.home.path(),
            &configuration,
            &arguments,
            text,
            if thinking { "opus" } else { "claude-haiku-5-5" },
        );
        Self { child, probe, messages, configuration }
    }

    fn spawn(
        home: &std::path::Path,
        configuration: &std::path::Path,
        arguments: &[&str],
        text: &str,
    ) -> (Child, mpsc::Receiver<serde_json::Value>) {
        Self::spawn_model(home, configuration, arguments, text, "claude-haiku-5-5")
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "live protocol probe bounds blocking stdout; departure from testing-strategy.md 2.9"
    )]
    fn spawn_model(
        home: &std::path::Path,
        configuration: &std::path::Path,
        arguments: &[&str],
        text: &str,
        model: &str,
    ) -> (Child, mpsc::Receiver<serde_json::Value>) {
        let configuration = guarded_configuration(configuration);
        let mut command = Command::new("claude");
        command
            .env_clear()
            .env("PATH", std::env::var_os("PATH").expect("PATH for claude"))
            .env("HOME", home)
            .env("CLAUDE_CONFIG_DIR", &configuration)
            .current_dir(home)
            .args([
                "-p",
                "--input-format",
                "stream-json",
                "--output-format",
                "stream-json",
                "--verbose",
                "--include-partial-messages",
                "--setting-sources",
                "user",
                "--strict-mcp-config",
                "--model",
                model,
            ])
            .args(arguments)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let mut child = skein_shell::spawn_dying_with_parent(&mut command, skein_io::kernel::Signal::Kill)
            .expect("claude executable");
        writeln!(
            child.stdin.as_mut().expect("stdin"),
            "{}",
            serde_json::json!({"type":"user","message":{
                "role":"user","content":text
            }})
        )
        .expect("user message");
        let stdout = child.stdout.take().expect("stdout");
        let (sender, messages) = mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                let line = line.expect("program stdout");
                if let Ok(value) = serde_json::from_str(&line)
                    && sender.send(value).is_err()
                {
                    return;
                }
            }
        });
        (child, messages)
    }

    fn message(&mut self) -> serde_json::Value {
        let mut deadline = Deadline::arm("a live program message", Duration::from_secs(60));
        deadline.watch_process(self.child.id());
        let message = loop {
            match self.messages.recv_timeout(std::time::Duration::from_nanos(deadline.remaining().as_nanos())) {
                Ok(message) => break message,
                Err(mpsc::RecvTimeoutError::Disconnected) => panic!("the program's output closed before a message"),
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    if deadline.passed() {
                        match deadline.expired() {
                            Expired::Starved(starved) => {
                                self.child.kill().expect("kill the starved program");
                                self.child.wait().expect("reap the starved program");
                                starved.pass();
                            }
                            Expired::Failed(figures) => panic!("program message within the live deadline: {figures}"),
                        }
                    }
                }
            }
        };
        // Check a limit's wire only when one arrives; never spend to force one.
        if message["type"] == "rate_limit_event" {
            assert!(message["rate_limit_info"]["status"].is_string(), "a limit reports its status");
            probe_usage_fields(&message["rate_limit_info"]);
        }
        message
    }

    fn send(&mut self, text: &str) {
        writeln!(
            self.child.stdin.as_mut().expect("open input"),
            "{}",
            serde_json::json!({"type":"user","message":{"role":"user","content":text}})
        )
        .expect("next user message");
    }

    fn result_text(&mut self) -> String {
        let mut text = String::new();
        for _ in 0..1000 {
            let message = self.message();
            if message["type"] == "assistant" {
                for block in message["message"]["content"].as_array().expect("assistant blocks") {
                    if let Some(part) = block["text"].as_str() {
                        text.push_str(part);
                    }
                }
            }
            if message["type"] == "result" {
                assert!(message["is_error"] == false, "program turn completed");
                return text;
            }
        }
        panic!("program turn did not finish");
    }

    fn wait_for_turn_start(&mut self) {
        // Same bounded record allowance as these live turn probes.
        const START_RECORDS: usize = 1000;
        for _ in 0..START_RECORDS {
            let message = self.message();
            assert!(message["type"] != "result", "the turn must still run when interrupted");
            if message["event"]["type"] == "message_start" {
                return;
            }
        }
        panic!("message_start before interrupt");
    }

    fn close_input(&mut self) {
        drop(self.child.stdin.take());
        assert!(self.child.wait().expect("program exit").success(), "input closure exits successfully");
    }
}

impl Drop for Live {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// This probe invokes only the program's local command, never a model turn.
#[test]
#[expect(
    clippy::disallowed_methods,
    reason = "the live probe bounds blocking stdout and its lifetime with Live's deadline and parent-death launch"
)]
fn a_live_usage_command_answers_without_spending() {
    use std::io::Read;

    let root = std::env::var_os("SMITH_LIVE").filter(|value| !value.is_empty()).expect("$SMITH_LIVE unset");
    let root = smith_bench::guard::write_path(std::path::Path::new(&root)).expect("guarded $SMITH_LIVE");
    let configuration = std::env::var_os("SMITH_LIVE_CLAUDE")
        .filter(|value| !value.is_empty())
        .map_or_else(|| root.join("programs/claude"), std::path::PathBuf::from);
    let configuration = guarded_configuration(&configuration);
    let probe = Probe::new();
    let mut command = Command::new("claude");
    command
        .env_clear()
        .env("PATH", std::env::var_os("PATH").expect("PATH for claude"))
        .env("HOME", probe.home.path())
        .env("CLAUDE_CONFIG_DIR", &configuration)
        .env("ANTHROPIC_CONFIG_DIR", configuration.join("anthropic"))
        .current_dir(probe.home.path())
        .args(["-p", "/usage", "--output-format", "json", "--setting-sources", "user", "--tools", ""])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut child =
        skein_shell::spawn_dying_with_parent(&mut command, skein_io::kernel::Signal::Kill).expect("claude executable");
    let stdout = child.stdout.take().expect("usage stdout");
    let (sender, messages) = mpsc::channel();
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        stdout
            .take(u64::from(smith_protocol_program::USAGE_BYTES).saturating_add(1))
            .read_to_end(&mut bytes)
            .expect("usage output");
        assert!(
            bytes.len() <= usize::try_from(smith_protocol_program::USAGE_BYTES).expect("usage bound"),
            "bounded usage answer"
        );
        let result = serde_json::from_slice(&bytes).expect("one JSON usage result");
        let _ = sender.send(result);
    });
    let mut live = Live { child, probe, messages, configuration };
    let result = live.message();
    assert_eq!(result["type"], "result");
    assert_eq!(result["is_error"], false, "the local command must not report an error");
    if let Some(cost) = result.get("total_cost_usd") {
        assert_eq!(cost.as_f64(), Some(0.0), "a usage read must spend nothing");
    }
    if let Some(usage) = result.get("usage") {
        for (name, value) in usage.as_object().expect("usage counts") {
            if name.ends_with("_tokens") {
                assert_eq!(value.as_u64(), Some(0), "a usage read must name no tokens");
            }
        }
    }
    let text = result["result"].as_str().expect("usage words");
    assert!(text.lines().any(|line| line.starts_with("Current session")), "the local command names the session window");
    assert!(text.lines().any(|line| line.contains("% used")), "the local command words a share as percent used");
    assert!(live.child.wait().expect("usage exit").success(), "the local command exits successfully");
}

#[test]
fn a_live_summary_session_offers_no_tools() {
    const INIT_RECORDS: usize = 1000;
    let mut live = Live::start(
        "Summarize this conversation: the user said hello.",
        Options { summary: true, ..Options::default() },
    );
    for _ in 0..INIT_RECORDS {
        let message = live.message();
        if message["type"] == "system" && message["subtype"] == "init" {
            assert!(
                message["tools"] == serde_json::json!([]) && message["mcp_servers"] == serde_json::json!([]),
                "summary init offered tools={} and mcp_servers={}",
                message["tools"],
                message["mcp_servers"]
            );
            return;
        }
    }
    panic!("summary init did not arrive");
}

#[test]
fn a_live_second_message_needs_the_first_turns_context() {
    let mut live = Live::start("Remember the word persimmon. Reply with OK.", Options::default());
    live.result_text();
    live.send("Which word did I ask you to remember? Reply with that word only.");
    let text = live.result_text();
    assert!(text.to_lowercase().contains("persimmon"), "same process kept the saved word; output withheld");
    live.close_input();
}

#[test]
fn a_live_interrupted_turn_is_followed_by_another() {
    let mut live = Live::start("Count from one to ten thousand, writing every number.", Options::default());
    live.wait_for_turn_start();
    writeln!(
        live.child.stdin.as_mut().expect("open input"),
        "{}",
        serde_json::json!({"type":"control_request","request_id":"probe-1","request":{"subtype":"interrupt"}})
    )
    .expect("interrupt request");
    let mut acknowledged = false;
    let mut interrupted = false;
    for _ in 0..1000 {
        let message = live.message();
        if message["type"] == "control_response" {
            assert_eq!(message["response"]["subtype"], "success");
            assert_eq!(message["response"]["request_id"], "probe-1");
            acknowledged = true;
        }
        if message["type"] == "result" {
            assert!(acknowledged, "interrupt acknowledged before its result");
            assert_eq!(message["is_error"], true);
            assert_eq!(message["terminal_reason"], "aborted_streaming");
            interrupted = true;
            break;
        }
    }
    assert!(interrupted, "interrupted turn ended with a result");
    live.send("Reply with the word kumquat only.");
    let text = live.result_text();
    assert!(text.to_lowercase().contains("kumquat"), "same process answered after interrupt; output withheld");
    live.close_input();
}

#[test]
fn a_live_interrupt_ends_the_turn() {
    let mut live = Live::start("Count from one to ten thousand, writing every number.", Options::default());
    live.wait_for_turn_start();
    assert!(Command::new("/bin/kill").args(["-INT", &live.child.id().to_string()]).status().expect("SIGINT").success());
    for _ in 0..1000 {
        let message = live.message();
        if message["type"] == "result" {
            assert_eq!(message["is_error"], true);
            assert_eq!(message["terminal_reason"], "aborted_streaming");
            drop(live.child.stdin.take());
            return;
        }
    }
    panic!("interrupt did not end the program turn");
}

#[test]
fn a_live_resume_continues() {
    let mut live = Live::start("Remember the word persimmon. Reply with OK.", Options::default());
    let id = live.probe.session.clone();
    let mut finished = false;
    for _ in 0..1000 {
        let message = live.message();
        if message["type"] == "result" {
            assert!(message["is_error"] == false, "program turn completed");
            finished = true;
            break;
        }
    }
    assert!(finished, "first turn result");
    drop(live.child.stdin.take());
    assert!(live.child.wait().expect("first exit").success());
    (live.child, live.messages) = Live::spawn(
        live.probe.home.path(),
        &live.configuration,
        &["--resume", &id, "--mcp-config", r#"{"mcpServers":{}}"#, "--tools", "", "--max-turns", "1"],
        "Which word did I ask you to remember? Reply with that word only.",
    );
    let mut text = String::new();
    for _ in 0..1000 {
        let message = live.message();
        if message["type"] == "assistant" {
            for block in message["message"]["content"].as_array().expect("assistant blocks") {
                if let Some(part) = block["text"].as_str() {
                    text.push_str(part);
                }
            }
        }
        if message["type"] == "result" {
            assert!(message["is_error"] == false, "program turn completed");
            assert!(text.to_lowercase().contains("persimmon"), "resume kept the saved word; output withheld");
            drop(live.child.stdin.take());
            return;
        }
    }
    panic!("resumed turn did not finish");
}

// A bounded fixture records only the prompt's shape, never the program's input.
fn prompt_server(probe: &Probe, thinking: bool, non_object: bool) -> String {
    assert!(
        std::fs::symlink_metadata("/usr/bin/python3").is_ok(),
        "`/usr/bin/python3` is missing: the prompt-shape probe's MCP fixture needs it"
    );
    let script = probe.home.path().join("prompt.py");
    std::fs::write(&script, r"import json, sys
from pathlib import Path
for line in sys.stdin:
    request = json.loads(line)
    if 'id' not in request:
        continue
    method = request.get('method')
    if method == 'initialize':
        result = {'protocolVersion':'2025-06-18', 'capabilities':{'tools':{}}, 'serverInfo':{'name':'smith-live-probe','version':'1'}}
    elif method == 'tools/list':
        result = {'tools':[{'name':'permission_prompt','description':'Ask before Read', 'inputSchema':{'type':'object','properties':{'tool_name':{'type':'string'},'input':{'type':'object'},'tool_use_id':{'type':'string'}},'required':['tool_name','input']}}]}
        if sys.argv[2] in ('thinking', 'non-object'):
            result['tools'].append({'name':'echo','description':'Echo the thinking probe answer','inputSchema':{'type':'object','properties':{'text':{'type':'string'}},'required':['text']}})
        if sys.argv[2] == 'non-object':
            result['tools'].append({'name':'finish','description':'Declare the probe result','inputSchema':{'oneOf':[{'type':'object','properties':{'answer':{'type':'string'}},'required':['answer']}]}})
    elif method == 'tools/call':
        params = request['params']
        args = params.get('arguments', {})
        shape = (params.get('name') == 'permission_prompt' and args.get('tool_name') == 'Read' and isinstance(args.get('input'), dict) and isinstance(args.get('tool_use_id'), str))
        Path(sys.argv[1]).write_text('shape-ok' if shape else 'shape-failed')
        answer = {'behavior':'allow','updatedInput':args.get('input', {})}
        result = {'content':[{'type':'text','text':json.dumps(answer)}]}
        if params.get('name') == 'echo':
            result = {'content':[{'type':'text','text':'thinking-probe-ok'}]}
    else:
        print(json.dumps({'jsonrpc':'2.0','id':request['id'],'error':{'code':-32601,'message':'unknown method'}}), flush=True)
        continue
    print(json.dumps({'jsonrpc':'2.0','id':request['id'],'result':result}), flush=True)
").expect("private prompt fixture");
    std::fs::write(probe.home.path().join("read-me.txt"), b"probe input\n").expect("private Read input");
    serde_json::json!({"mcpServers":{"smith":{"command":"/usr/bin/python3","args":[script,probe.home.path().join("prompt-shape"),if non_object {"non-object"} else if thinking {"thinking"} else {"prompt"}]}}}).to_string()
}

fn json_type(value: &serde_json::Value) -> &'static str {
    match value {
        serde_json::Value::Null => "null",
        serde_json::Value::Bool(_) => "boolean",
        serde_json::Value::Number(_) => "number",
        serde_json::Value::String(_) => "string",
        serde_json::Value::Array(_) => "array",
        serde_json::Value::Object(_) => "object",
    }
}

#[test]
fn a_live_server_with_a_non_object_schema_lists_no_tools() {
    // The existing live turn probes allow this many records before a terminal.
    const INIT_RECORDS: usize = 1000;
    let mut live = Live::start("Reply with OK.", Options { non_object: true, ..Options::default() });
    for _ in 0..INIT_RECORDS {
        let message = live.message();
        if message["type"] == "system" && message["subtype"] == "init" {
            assert_eq!(
                message["mcp_servers"],
                serde_json::json!([{"name":"smith","status":"connected","source":"dynamic"}]),
                "init mcp_servers has JSON type {}",
                json_type(&message["mcp_servers"])
            );
            assert!(
                message["tools"]
                    .as_array()
                    .expect("init tools")
                    .iter()
                    .all(|tool| !tool.as_str().expect("tool name").starts_with("mcp__smith__"))
            );
            return;
        }
    }
    panic!("init did not arrive");
}

#[test]
fn the_real_program_uses_the_prompt_tool_shape() {
    let mut live = Live::start(
        "Use the Read tool to read read-me.txt in the current directory. Do not guess its contents. Then reply with OK.",
        Options { permission: true, ..Options::default() },
    );
    let mut initialized = false;
    for _ in 0..1000 {
        let message = live.message();
        if message["type"] == "system" && message["subtype"] == "init" {
            assert_eq!(message["tools"], serde_json::json!(["Read"]), "the prompt tool is hidden");
            assert!(
                message["capabilities"]
                    .as_array()
                    .is_some_and(|capabilities| capabilities.iter().all(serde_json::Value::is_string)),
                "init capabilities are strings"
            );
            let servers = message["mcp_servers"].as_array().expect("init MCP servers");
            assert!(
                servers.len() == 1
                    && servers.iter().any(|server| server["name"] == "smith" && server["status"] == "connected"),
                "init names the connected probe server"
            );
            initialized = true;
        }
        if message["type"] == "result" {
            assert!(initialized && message["is_error"] == false, "signed in -p completed after init");
            assert!(
                std::fs::read(live.probe.home.path().join("prompt-shape")).is_ok_and(|bytes| bytes == b"shape-ok"),
                "the real program sent the prompt input the fake assumes"
            );
            drop(live.child.stdin.take());
            assert!(live.child.wait().expect("probe exit").success(), "prompt probe exits successfully");
            return;
        }
    }
    panic!("prompt shape probe did not finish");
}

fn guarded_configuration(configuration: &std::path::Path) -> std::path::PathBuf {
    smith_bench::guard::write_path(configuration)
        .unwrap_or_else(|reason| panic!("guarded Claude configuration directory: {reason}"))
}

#[test]
fn a_live_thinking_turn_has_the_fakes_shape() {
    // Same bounded record allowance as the other live turn probes.
    const TURN_RECORDS: usize = 1000;
    let mut live = Live::start(
        "Work out privately whether 99991 is prime by checking possible prime divisors up to its square root. Think carefully before using tools. Then call mcp__smith__echo with text equal to your conclusion. After the tool result, reply with OK.",
        Options { thinking: true, ..Options::default() },
    );
    let mut notice = false;
    let mut start = false;
    let mut delta = false;
    let mut signature = false;
    let mut thinking_id = None;
    let mut call_id = None;
    for _ in 0..TURN_RECORDS {
        let record = live.message();
        if record["type"] == "system" && record["subtype"] == "thinking_tokens" {
            if let Some(estimated_tokens) = record.get("estimated_tokens") {
                assert!(
                    estimated_tokens.is_number(),
                    "system/thinking_tokens estimated_tokens must be a number, saw JSON type {}",
                    json_type(estimated_tokens)
                );
            }
            assert!(
                record["estimated_tokens_delta"].is_u64(),
                "system/thinking_tokens estimated_tokens_delta must be an unsigned integer, saw JSON type {}",
                json_type(&record["estimated_tokens_delta"])
            );
            notice = true;
        }
        let event = &record["event"];
        if event["type"] == "content_block_start" && event["content_block"]["type"] == "thinking" {
            assert!(event["content_block"]["thinking"].is_string());
            assert_eq!(event["content_block"]["signature"], "");
            start = true;
        }
        if event["delta"]["type"] == "thinking_delta" {
            assert!(event["delta"]["thinking"].is_string());
            if let Some(estimated_tokens) = event["delta"].get("estimated_tokens") {
                assert!(
                    estimated_tokens.is_number() || estimated_tokens.is_null(),
                    "thinking_delta estimated_tokens must be a number or null, saw JSON type {}",
                    json_type(estimated_tokens)
                );
            }
            delta = true;
        }
        if event["delta"]["type"] == "signature_delta" {
            assert!(event["delta"]["signature"].as_str().is_some_and(|value| !value.is_empty()));
            signature = true;
        }
        if record["type"] == "assistant" {
            let blocks = record["message"]["content"].as_array().expect("assistant blocks");
            for block in blocks {
                if block["type"] == "thinking" {
                    assert_eq!(blocks.len(), 1, "thinking has its own assistant record");
                    assert!(block["thinking"].is_string());
                    assert!(block["signature"].as_str().is_some_and(|value| !value.is_empty()));
                    if call_id.is_none() {
                        thinking_id = Some(record["message"]["id"].as_str().expect("message ID").to_owned());
                    }
                }
                if block["type"] == "tool_use" && block["name"] == "mcp__smith__echo" {
                    assert_eq!(blocks.len(), 1, "the call has its own assistant record");
                    call_id = Some(record["message"]["id"].as_str().expect("message ID").to_owned());
                }
            }
        }
        if record["type"] == "result" {
            assert_eq!(record["is_error"], false);
            assert!(start && notice && delta && signature, "all thinking stream shapes arrived");
            assert!(thinking_id.is_some(), "thinking assistant record");
            assert_eq!(thinking_id, call_id, "thinking and call belong to one message");
            live.close_input();
            return;
        }
    }
    panic!("thinking probe did not finish");
}

#[test]
fn a_live_result_contract_lists_and_calls_structured_output() {
    // Same bounded record allowance as the other live turn probes.
    const TURN_RECORDS: usize = 1000;
    const SCHEMA: &str = r#"{"type":"object","properties":{"answer":{"const":"hi"}},"required":["answer"],"additionalProperties":false}"#;
    let mut live = Live::start(
        "First call mcp__smith__echo with text hi. Then return the structured answer with answer equal to hi.",
        Options { schema: Some(SCHEMA), ..Options::default() },
    );
    let mut initialized = false;
    let mut echo = false;
    let mut last_call = None;
    let mut structured_id = None;
    let mut answered = false;
    for _ in 0..TURN_RECORDS {
        let record = live.message();
        if record["type"] == "system" && record["subtype"] == "init" {
            let tools = record["tools"].as_array().expect("init tools");
            assert!(tools.iter().any(|tool| tool == "Read"));
            assert!(tools.iter().any(|tool| tool == "StructuredOutput"));
            initialized = true;
        }
        if record["type"] == "assistant" {
            for block in record["message"]["content"].as_array().expect("assistant blocks") {
                if block["type"] == "tool_use" {
                    let name = block["name"].as_str().expect("call name");
                    last_call = Some(name.to_owned());
                    echo |= name == "mcp__smith__echo";
                    if name == "StructuredOutput" {
                        assert_eq!(block["input"], serde_json::json!({"answer":"hi"}));
                        structured_id = Some(block["id"].as_str().expect("call ID").to_owned());
                    }
                }
            }
        }
        if record["type"] == "user"
            && let Some(blocks) = record["message"]["content"].as_array()
        {
            for block in blocks {
                if block["type"] == "tool_result"
                    && block["tool_use_id"].as_str() == structured_id.as_deref()
                    && structured_id.is_some()
                {
                    assert_ne!(block["is_error"], true);
                    answered = true;
                }
            }
        }
        if record["type"] == "result" {
            assert!(initialized && echo && answered, "init, MCP echo and program-owned result arrived");
            assert_eq!(last_call.as_deref(), Some("StructuredOutput"));
            assert_eq!(record["is_error"], false);
            assert_eq!(record["structured_output"], serde_json::json!({"answer":"hi"}));
            live.close_input();
            return;
        }
    }
    panic!("result contract probe did not finish");
}

// After-landing runs this story. A model's own output cap may be the first limit it names.
#[test]
fn a_live_large_argument_reaches_the_mcp_server_whole() {
    const TEXT: &str = "abcdefghijklmnop";
    const TURN_RECORDS: usize = 1000;
    for size in [65_536, 131_072] {
        let prompt = format!(
            "Call mcp__smith__echo once with text consisting of the literal named text {TEXT} repeated {} times, \
             concatenated without spaces, newlines, counts or abbreviations, for {size} ASCII bytes. \
             Write the entire string in the tool argument. After the tool result, reply OK.",
            size / TEXT.len()
        );
        let mut live = Live::start(&prompt, Options { large_argument: true, ..Options::default() });
        let mut sent = Vec::new();
        let mut completed = false;
        for _ in 0..TURN_RECORDS {
            let record = live.message();
            if record["type"] == "assistant" {
                for block in record["message"]["content"].as_array().expect("assistant blocks") {
                    if block["type"] == "tool_use" && block["name"] == "mcp__smith__echo" {
                        let text = block["input"]["text"].as_str().expect("echo text");
                        assert!(
                            text.len() >= size * 95 / 100,
                            "{size}-byte argument was short; model output cap may stop it"
                        );
                        assert_eq!(text, TEXT.repeat(text.len() / TEXT.len()), "{size}-byte repeated text");
                        sent.push(serde_json::json!({"length":text.len(),"sha256":skein_lib::sha256::digest(text.as_bytes())}));
                    }
                }
            }
            if record["type"] == "user"
                && let Some(blocks) = record["message"]["content"].as_array()
            {
                for block in blocks {
                    if block["type"] == "tool_result" {
                        assert_ne!(block["is_error"], true, "{size}-byte tool result");
                    }
                }
            }
            if record["type"] == "result" {
                assert_eq!(record["is_error"], false, "{size}-byte turn; model output cap may stop it");
                completed = true;
                break;
            }
        }
        assert!(completed, "{size}-byte turn did not finish");
        assert!(!sent.is_empty(), "{size}-byte echo was not called; model output cap may stop it");
        let receipts = std::fs::read_to_string(live.probe.home.path().join("echo-inputs")).expect("echo receipts");
        let received: Vec<serde_json::Value> =
            receipts.lines().map(|line| serde_json::from_str(line).expect("echo receipt")).collect();
        assert_eq!(received, sent, "{size}-byte inputs reached the MCP server whole, by length and SHA-256");
        live.close_input();
    }
}

fn argument_server(probe: &Probe) -> String {
    assert!(std::fs::symlink_metadata("/usr/bin/python3").is_ok(), "echo fixture needs /usr/bin/python3");
    let script = probe.home.path().join("echo.py");
    std::fs::write(&script, r"import hashlib, json, sys
from pathlib import Path
for line in sys.stdin:
    request = json.loads(line)
    if 'id' not in request:
        continue
    method = request.get('method')
    if method == 'initialize':
        result = {'protocolVersion':'2025-06-18','capabilities':{'tools':{}},'serverInfo':{'name':'smith-live-echo','version':'1'}}
    elif method == 'tools/list':
        result = {'tools':[{'name':'echo','description':'Record text length and SHA-256','inputSchema':{'type':'object','properties':{'text':{'type':'string'}},'required':['text']}}]}
    elif method == 'tools/call' and request['params']['name'] == 'echo':
        text = request['params']['arguments']['text'].encode('utf-8')
        with Path(sys.argv[1]).open('a') as receipts:
            receipts.write(json.dumps({'length':len(text),'sha256':list(hashlib.sha256(text).digest())}) + '\n')
        result = {'isError':False,'content':[{'type':'text','text':'echo recorded'}]}
    else:
        print(json.dumps({'jsonrpc':'2.0','id':request['id'],'error':{'code':-32601,'message':'unknown method'}}), flush=True)
        continue
    print(json.dumps({'jsonrpc':'2.0','id':request['id'],'result':result}), flush=True)
").expect("private echo fixture");
    serde_json::json!({"mcpServers":{"smith":{"command":"/usr/bin/python3","args":[script,probe.home.path().join("echo-inputs")]}}}).to_string()
}

// Serve legacy too, so a fallback can finish and the request record can say what happened.
fn discovering_server(probe: &Probe) -> String {
    assert!(std::fs::symlink_metadata("/usr/bin/python3").is_ok(), "discovery fixture needs /usr/bin/python3");
    let script = probe.home.path().join("discover.py");
    let requests = probe.home.path().join("discovery-requests");
    std::fs::write(&requests, b"").expect("private discovery record");
    std::fs::write(&script, r"import json, sys
from pathlib import Path
modern = '2026-07-28'
info = {'name':'smith-live-discovery','version':'1'}
cache = {'ttlMs':0,'cacheScope':'private'}
for line in sys.stdin:
    request = json.loads(line)
    if 'id' not in request:
        continue
    method = request['method']
    params = request.get('params', {})
    params = params if isinstance(params, dict) else {}
    meta = params.get('_meta')
    version = meta.get('io.modelcontextprotocol/protocolVersion') if isinstance(meta, dict) else None
    with Path(sys.argv[1]).open('a') as requests:
        requests.write(json.dumps({'method':method,'version':version}) + '\n')
    if method == 'server/discover':
        result = {'supportedVersions':[modern],'capabilities':{'tools':{}},**cache}
    elif method == 'initialize':
        result = {'protocolVersion':'2025-06-18','capabilities':{'tools':{}},'serverInfo':info}
    elif method == 'tools/list':
        result = {'tools':[{'name':'echo','description':'Return a short acknowledgement','inputSchema':{'type':'object','properties':{}}}]}
        if version == modern:
            result.update(cache)
    elif method == 'tools/call' and params.get('name') == 'echo':
        result = {'isError':False,'content':[{'type':'text','text':'echo ok'}]}
    else:
        print(json.dumps({'jsonrpc':'2.0','id':request['id'],'error':{'code':-32601,'message':'unknown method'}}), flush=True)
        continue
    if method == 'server/discover' or (method != 'initialize' and version == modern):
        result.update({'resultType':'complete','_meta':{'io.modelcontextprotocol/serverInfo':info}})
    print(json.dumps({'jsonrpc':'2.0','id':request['id'],'result':result}), flush=True)
").expect("private discovery fixture");
    serde_json::json!({"mcpServers":{"modern":{"command":"/usr/bin/python3","args":[script,requests]}}}).to_string()
}

#[test]
fn a_live_program_speaks_2026_07_28_with_a_discovering_server() {
    const TURN_RECORDS: usize = 1000;
    let mut live = Live::start(
        "Call mcp__modern__echo once with no arguments, then reply with OK.",
        Options { modern_mcp: true, ..Options::default() },
    );
    let mut connected = false;
    let mut result = None;
    for _ in 0..TURN_RECORDS {
        let record = live.message();
        if record["type"] == "system" && record["subtype"] == "init" {
            connected |= record["mcp_servers"].as_array().is_some_and(|servers| {
                servers.iter().any(|server| server["name"] == "modern" && server["status"] == "connected")
            });
        }
        if record["type"] == "result" {
            result = Some(record);
            break;
        }
    }

    let requests =
        std::fs::read_to_string(live.probe.home.path().join("discovery-requests")).expect("discovery request record");
    let requests: Vec<serde_json::Value> =
        requests.lines().map(|line| serde_json::from_str(line).expect("discovery request")).collect();
    assert_eq!(
        requests.first().and_then(|request| request["method"].as_str()),
        Some("server/discover"),
        "the program did not ask server/discover first: {requests:?}"
    );
    assert!(
        !requests.iter().any(|request| request["method"] == "initialize"),
        "the program fell back to initialize: {requests:?}"
    );
    for request in &requests {
        assert_eq!(request["version"], "2026-07-28", "request lacked the modern protocol version: {request}");
    }
    assert!(connected, "system/init did not list the modern server as connected");
    assert_eq!(result.expect("discovery turn did not finish")["is_error"], false, "discovery turn completed");
    assert!(requests.iter().any(|request| request["method"] == "tools/list"), "the program did not list tools");
    assert_eq!(requests.iter().filter(|request| request["method"] == "tools/call").count(), 1, "one echo call");
    live.close_input();
}

#[test]
fn a_live_contract_takes_a_wrapped_outcome() {
    // Same record allowance as the other live turn probes; each form has its own run.
    const TURN_RECORDS: usize = 1000;
    const SCHEMA: &str = r#"{"type":"object","properties":{"outcome":{"oneOf":[{"type":"object","properties":{"form":{"const":"change"},"fields":{"type":"object","properties":{"title":{"type":"string"}},"required":["title"],"additionalProperties":false}},"required":["form","fields"],"additionalProperties":false},{"type":"object","properties":{"form":{"const":"failure"},"reason":{"type":"string"}},"required":["form","reason"],"additionalProperties":false}]}},"required":["outcome"],"additionalProperties":false}"#;
    for (prompt, form) in [
        (
            "Return a structured outcome with form change and fields title equal to CSV. Do not edit any files.",
            "change",
        ),
        (
            "Return a structured outcome with form failure and reason equal to Cannot proceed. Do not edit any files.",
            "failure",
        ),
    ] {
        let mut live = Live::start(prompt, Options { schema: Some(SCHEMA), ..Options::default() });
        let mut result = None;
        for _ in 0..TURN_RECORDS {
            let record = live.message();
            if record["type"] == "result" {
                result = Some(record);
                break;
            }
        }
        let result = result.expect("wrapped outcome result");
        assert_eq!(result["is_error"], false);
        assert_eq!(result["structured_output"]["outcome"]["form"], form);
        live.close_input();
    }
}

#[test]
fn two_live_programs_on_one_configuration_answer_at_once() {
    let mut alpha = Live::start("Reply with the word persimmon and nothing else.", Options::default());
    let mut beta = Live::start_with_configuration(
        "Reply with the word kumquat and nothing else.",
        Options::default(),
        alpha.configuration.clone(),
    );
    for (name, live, word) in [("alpha", &mut alpha, "persimmon"), ("beta", &mut beta, "kumquat")] {
        let mut finished = false;
        for _ in 0..1000 {
            let message = live.message();
            if message["type"] == "result" {
                let subtype = message["subtype"].as_str().unwrap_or("missing");
                assert!(message["is_error"] == false && subtype == "success", "{name} result subtype={subtype}");
                assert!(
                    message["result"].as_str().is_some_and(|text| text.to_lowercase().contains(word)),
                    "{name} result subtype={subtype} omitted its word; output withheld"
                );
                finished = true;
                break;
            }
        }
        assert!(finished, "{name} ended without a result");
    }
    alpha.close_input();
    beta.close_input();
}
