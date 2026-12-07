use super::fixtures::{
    Frame,
    mcp::{Client, Era},
};
use crate::start::{Command, parse_with_status};
use serde_json::{Value, json};
use skein_io::kernel::{Exit, ServiceSignal};
use skein_lib::{Duration, Time};
use temper_client_tools::{jig::table::Reach, table};

mod admission;
mod stories;

const WAIT_MOST_SECS: u64 = 2;
const WAIT_MOST: Duration = Duration::from_secs(WAIT_MOST_SECS);
const LONG_WAIT_SECS: u64 = 90; // Past the server's wait-most, but valid for ctl.
const CHAT_TASK: u64 = 41; // The task made by Frame's first chat act.
const CHAT_DONE: &str = "done: task 41, chat\n";
const WAIT_TASK: u64 = 7; // The task in jig_client_test_records::task_record().

fn chat_call() -> Value {
    json!({
        "tool": "chat start",
        "arguments": {"project": "shop", "template": "ask-temper", "text": "hello", "key": "start-chat"},
    })
}

fn me_call() -> Value {
    json!({"tool": "me", "arguments": {}, "json": true})
}

fn task_wait(timeout: u64) -> Value {
    json!({"tool": "task show", "arguments": {"task": WAIT_TASK, "until": "changed", "timeout": timeout}})
}

#[test]
fn mcp_takes_only_its_wait_most_flag_and_has_shell_help() {
    assert_eq!(table::MCP.reach, Reach::Shell { lock: false });
    let forms: &[(&[&[u8]], Duration)] = &[
        (&[b"directory", b"mcp"], Duration::from_secs(240)),
        (&[b"directory", b"mcp", b"--wait-most", b"1"], Duration::from_secs(1)),
        (&[b"directory", b"mcp", b"--wait-most", b"25m"], Duration::from_secs(1500)),
    ];
    for (words, most) in forms {
        let Command::Mcp { directory, wait_most } = parse_with_status(words).expect("MCP invocation") else {
            panic!("expected MCP command");
        };
        assert_eq!(directory, b"directory");
        assert_eq!(wait_most, *most);
    }
    let refused: &[&[&[u8]]] = &[
        &[b"mcp"],
        &[b"directory", b"mcp", b"--wait-most"],
        &[b"directory", b"mcp", b"--wait-most", b"0"],
        &[b"directory", b"mcp", b"--wait-most", b"1501s"],
        &[b"directory", b"mcp", b"--wait-most", b"1.5"],
        &[b"directory", b"mcp", b"--wait-most", b"1", b"--wait-most", b"2"],
        &[b"directory", b"mcp", b"--json"],
        &[b"directory", b"--json", b"mcp"],
        &[b"directory", b"mcp", b"--key", b"request"],
        &[b"directory", b"mcp", b"anything"],
    ];
    for words in refused {
        assert_eq!(parse_with_status(words).expect_err("usage error").0, 1, "{words:?}");
    }
    let mut help = Frame::act(&[b"help", b"mcp"]);
    help.run();
    assert_eq!(help.exit(), Some(Exit::Code(0)));
    assert!(help.stdout().starts_with(b"mcp [--wait-most DURATION]\n"));
    assert_eq!(help.stderr(), b"");
}

#[test]
fn mcp_checks_directory_before_reading_any_request() {
    type Case = (fn(&mut Frame), &'static [u8]);
    let cases: &[Case] = &[
        (|f| f.absent = true, b"temper ctl: DIRECTORY does not exist\n"),
        (|f| f.refused = true, b"temper ctl: DIRECTORY is not private: Mode(63)\n"),
        (|f| f.address = b"http://192.0.2.1:4000\n", b"temper ctl: the engine's address must be on loopback\n"),
        (|f| f.token = b"", b"temper ctl: DIRECTORY is not signed in\n"),
        (|f| f.party = None, b"temper ctl: DIRECTORY names no party; sign it in again to serve it over MCP\n"),
    ];
    for (edit, line) in cases {
        let mut client = Client::new(WAIT_MOST);
        edit(&mut client.engine);
        client.request(Era::Modern, 1, "server/discover", json!({}));
        assert_eq!(client.stdin_reads, 0);
        assert_eq!(client.engine.stderr(), *line);
        assert_eq!(client.next_line(), None);
        assert_eq!(client.exit(), Some(Exit::Code(1)));
        assert_eq!((client.engine.requests(), client.engine.locks), (0, 0));
    }
}

#[test]
fn both_eras_handshake_and_list_the_three_tools_in_order() {
    for era in [Era::Modern, Era::Legacy] {
        let mut client = Client::new(WAIT_MOST);
        client.engine.write_size = 61;
        let server = handshake(&mut client, era);
        assert_eq!(server, json!({"name": "temper", "version": "1.2.3"}));
        client.request(era, 2, "tools/list", json!({}));
        let list = client.next_line().expect("tool list");
        assert_eq!(list["id"], 2);
        let tools = list["result"]["tools"].as_array().expect("ordered tools");
        assert_eq!(tools.len(), 3);
        for (offered, expected) in tools.iter().zip(temper_client_tools::mcp::tools()) {
            assert_eq!(offered["name"].as_str().expect("name").as_bytes(), expected.name);
            let schema: Value = serde_json::from_slice(&expected.input_schema).expect("schema document");
            assert_eq!(offered["inputSchema"], schema);
            assert_eq!(offered["annotations"]["readOnlyHint"], expected.read_only);
            assert_eq!(offered["annotations"]["destructiveHint"], expected.destructive);
        }
        if matches!(era, Era::Modern) {
            assert_eq!(list["result"]["ttlMs"], 3_600_000);
        }
        assert_eq!(client.next_line(), None);
        assert_eq!((client.engine.token_reads, client.engine.locks, client.engine.requests()), (1, 0, 0));
        assert_eq!(client.engine.stderr(), b"");
        client.end();
        assert_eq!(client.exit(), Some(Exit::Code(0)));
    }
}

fn handshake(client: &mut Client, era: Era) -> Value {
    match era {
        Era::Modern => {
            client.request(era, 1, "server/discover", json!({}));
            let line = client.next_line().expect("discovery reply");
            assert_eq!(line["id"], 1);
            assert_eq!(line["result"]["supportedVersions"], json!(["2026-07-28"]));
            assert_eq!(line["result"]["ttlMs"], 3_600_000);
            line["result"]["_meta"]["io.modelcontextprotocol/serverInfo"].clone()
        }
        Era::Legacy => {
            client.request(era, 1, "initialize", json!({"protocolVersion": "2025-03-26", "capabilities": {}}));
            let line = client.next_line().expect("initialize reply");
            assert_eq!(line["id"], 1);
            assert_eq!(line["result"]["protocolVersion"], "2025-03-26");
            line["result"]["serverInfo"].clone()
        }
    }
}

#[test]
fn help_handles_each_selector_without_reaching_the_engine() {
    let mut client = Client::new(WAIT_MOST);
    for (id, args, phrase) in [
        (1, json!({}), "me  Read your party"),
        (2, json!({"tool": "task stop"}), r#"act {"tool":"task stop""#),
        (3, json!({"page": "index"}), "end\n"),
        (4, json!({"search": "loopback"}), "ctl:"),
        (
            5,
            json!({"tool": "task message"}),
            "the shell's alone: temper ctl DIR task message TASK WORDS --file PATH --key KEY\n",
        ),
    ] {
        client.call(Era::Modern, id, "help", &args);
        let answer = client.answer(id);
        assert!(!answer.is_error, "help {id}: {}", answer.text);
        assert!(answer.text.contains(phrase), "help {id} should contain {phrase:?}: {}", answer.text);
        if args["tool"] == "task message" {
            assert!(!answer.text.contains("act {") && !answer.text.contains("read {"), "{}", answer.text);
        }
        assert_eq!(answer.structured, None);
        // Exercise the selectors independently of the starts-per-second limit.
        client.advance(Duration::from_secs(1));
    }
    assert_eq!((client.engine.token_reads, client.engine.requests(), client.engine.locks), (1, 0, 0));
    assert_eq!(client.engine.stderr(), b"");
    client.end();
}

#[test]
fn both_eras_serve_reads_and_acts() {
    for era in [Era::Modern, Era::Legacy] {
        let mut client = Client::with_engine(Frame::act_with(super::fixtures::small_store(&[])), WAIT_MOST);
        client.engine.answer_acts();
        let _ = handshake(&mut client, era);
        client.call(era, 2, "read", &me_call());
        let answer = client.answer(2);
        assert!(!answer.is_error);
        let record: Value = serde_json::from_str(&answer.text).expect("ctl --json record in the text block");
        assert_eq!(record["party"]["number"], 7);
        assert_eq!(answer.structured, matches!(era, Era::Modern).then_some(record));
        assert_eq!((client.engine.token_reads, client.engine.locks), (2, 0));

        client.call(era, 3, "act", &chat_call());
        let answer = client.answer(3);
        assert!(!answer.is_error);
        assert_eq!(answer.text, CHAT_DONE);
        assert_eq!(client.engine.act_keys().len(), 1);
        assert_eq!(client.engine.stderr(), b"");
        client.end();
    }
}

#[test]
fn a_keyed_mcp_act_sends_once_and_unkeyed_is_refused_without_io() {
    let mut client = Client::with_engine(Frame::act_with(super::fixtures::small_store(&[])), WAIT_MOST);
    client.engine.answer_acts();
    // A checkpoint needs no key in the shell, so only MCP's own rule can
    // refuse this before opening DIRECTORY for the call.
    client.call(Era::Modern, 1, "act", &json!({"tool": "deployment checkpoint", "arguments": {}}));
    assert_eq!((client.engine.token_reads, client.engine.requests(), client.engine.locks), (1, 0, 0));
    let refused = client.answer(1);
    assert!(refused.is_error);
    assert_eq!(
        refused.text,
        "an act over MCP names arguments.key: a name for this request, the same on every retry of it"
    );

    client.call(Era::Modern, 2, "act", &chat_call());
    let answer = client.answer(2);
    assert!(!answer.is_error, "{}", answer.text);
    assert_eq!(answer.text, CHAT_DONE);
    assert_eq!(client.engine.act_keys().len(), 1);
    assert_eq!(client.engine.locks, 1);
    assert_eq!(client.engine.released_after, Some(client.engine.store_count()));
    assert_eq!(client.engine.stderr(), b"");
    client.end();
}

fn wait_on_task(client: &mut Client) {
    client.call(Era::Modern, 2, "read", &task_wait(LONG_WAIT_SECS));
    assert!(client.engine.stream_live());
    assert_eq!(client.deadline(), Some(Time::ZERO.saturating_add(WAIT_MOST)));
    assert_eq!(client.next_line(), None);
}

#[test]
fn eof_and_each_termination_signal_cancel_a_wait_before_exiting() {
    for (signal, code) in [(None, 0), (Some(ServiceSignal::Interrupt), 130), (Some(ServiceSignal::Terminate), 143)] {
        let mut client = Client::new(WAIT_MOST);
        wait_on_task(&mut client);
        assert_eq!(client.exit(), None);
        if let Some(signal) = signal {
            client.signal(signal);
        } else {
            client.end();
        }
        assert_eq!(client.exit(), Some(Exit::Code(code)));
        assert!(!client.engine.stream_live(), "the stream closed before exit");
        assert_eq!(client.next_line(), None);
        assert_eq!(client.engine.stderr(), b"");
    }
}

#[test]
fn blocked_stdout_pauses_input_then_resumes_in_order() {
    let mut client = Client::new(WAIT_MOST);
    client.output_stalled = true;
    let mut input = Vec::new();
    let padding = "x".repeat(800);
    for id in 1..=24 {
        let request = json!({"jsonrpc": "2.0", "id": id, "method": "ping", "params": {"padding": padding}});
        serde_json::to_writer(&mut input, &request).expect("encode ping");
        input.push(b'\n');
    }
    client.send_bytes(&input);
    assert_eq!(client.next_line(), None);
    assert!(client.stdin_buffered() > 0, "the peer's input has not all been read");
    client.output_stalled = false;
    client.run();
    assert_eq!(client.stdin_buffered(), 0);
    for id in 1..=24 {
        assert_eq!(client.next_line().expect("ping reply")["id"], id);
    }
    assert_eq!(client.next_line(), None);
    client.end();
    assert_eq!(client.exit(), Some(Exit::Code(0)));
}

#[test]
fn an_mcp_cancel_suppresses_the_reply_and_the_id_can_be_used_again() {
    let mut client = Client::new(WAIT_MOST);
    wait_on_task(&mut client);
    client.cancel(2);
    assert!(!client.engine.stream_live());
    assert_eq!(client.next_line(), None);
    assert_eq!(client.exit(), None);
    client.call(Era::Modern, 2, "help", &json!({"tool": "me"}));
    assert!(!client.answer(2).is_error);
    client.end();
}
