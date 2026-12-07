//! The shipped MCP server over stdio (temper/docs/design/client/ctl/mcp.md, 11).
use crate::support::{self, box_link, parent::Guard};
use serde_json::{Value, json};
use skein_io::kernel::{Fd, Signal};
use skein_world::{Deadline, Expired, Starved};
use std::{
    io::{BufRead, BufReader, Write},
    os::fd::AsRawFd,
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
};

const PROTOCOL: &str = "2026-07-28";
const REPLY_BYTES: usize = 1024 * 1024;

#[test]
fn ctl_mcp_discovers_reads_acts_and_drains_on_eof() {
    if let Err(starved) = walk() {
        starved.pass();
    }
}

fn walk() -> Result<(), Starved> {
    let client = skein_scratch::paths::built("temper", "temper");
    let mut boxed = box_link::Boxed::start("ctl-mcp", None);
    let link = boxed.link();
    boxed.wait(|boxed| support::boxed::serve_listening(&boxed.root().join("data")));
    let directory = boxed.root().join("client");
    let ctl = |args: &[&str]| {
        let mut command = Command::new(&client);
        command.arg("ctl").arg(&directory).args(args).stdin(Stdio::piped()).stderr(Stdio::piped());
        command
    };
    let mut sign_in = Guard::new(
        support::fixture::spawn(ctl(&["sign-in", "-"]).stdout(Stdio::null()), Signal::Kill).expect("start sign-in"),
    );
    let child = sign_in.child.as_mut().expect("sign-in child");
    child.stdin.take().expect("sign-in stdin").write_all(&link).expect("private link on stdin");
    let deadline = watching("ctl sign-in exits", child);
    finish(&mut sign_in, &deadline)?;

    let mut server =
        Guard::new(support::fixture::spawn(ctl(&["mcp"]).stdout(Stdio::piped()), Signal::Kill).expect("start ctl mcp"));
    let child = server.child.as_mut().expect("MCP child");
    let deadline = watching("ctl mcp answers on stdout", child);
    let mut input = child.stdin.take().expect("MCP stdin");
    let mut output = BufReader::new(child.stdout.take().expect("MCP stdout"));

    let discovered = request(&mut input, &mut output, &deadline, 1, "server/discover", json!({}))?;
    assert_eq!(discovered["supportedVersions"], json!([PROTOCOL]));
    let listed = request(&mut input, &mut output, &deadline, 2, "tools/list", json!({}))?;
    let tools = listed["tools"].as_array().expect("tool list");
    let names = tools.iter().map(|tool| tool["name"].as_str().expect("tool name")).collect::<Vec<_>>();
    assert_eq!(names, ["help", "read", "act"]);

    let me = request(
        &mut input,
        &mut output,
        &deadline,
        3,
        "tools/call",
        json!({"name": "read", "arguments": {"tool": "me", "arguments": {}, "json": true}}),
    )?;
    assert_eq!(me["isError"], false, "me was refused");
    assert!(me["structuredContent"]["party"]["number"].is_u64(), "me names the signed-in party");

    let made = request(
        &mut input,
        &mut output,
        &deadline,
        4,
        "tools/call",
        json!({"name": "act", "arguments": {
            "tool": "project make", "arguments": {"name": "mcp-project", "key": "mcp-project"}, "json": true
        }}),
    )?;
    assert_eq!(made["isError"], false, "project make was refused");
    let outcome = &made["structuredContent"]["outcome"]["done"]["document"];
    assert!(outcome["project_made"]["project"].is_u64(), "the keyed act made a project");

    drop(input);
    let deadline = watching("ctl mcp exits after stdin ends", child);
    finish(&mut server, &deadline)?;
    boxed.stop();
    Ok(())
}

fn request(
    input: &mut ChildStdin,
    output: &mut BufReader<ChildStdout>,
    deadline: &Deadline,
    id: u64,
    method: &str,
    mut params: Value,
) -> Result<Value, Starved> {
    params["_meta"] = json!({
        "io.modelcontextprotocol/protocolVersion": PROTOCOL,
        "io.modelcontextprotocol/clientCapabilities": {},
    });
    let request = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
    writeln!(input, "{request}").expect("request on MCP stdin");

    let mut line = Vec::new();
    loop {
        if output.buffer().is_empty()
            && !skein_shell::keeper::wait_readable(Fd::new(output.get_ref().as_raw_fd()), deadline.remaining())
                .expect("MCP stdout readiness")
        {
            return Err(starved_or_fail(deadline));
        }
        let chunk = output.fill_buf().expect("read MCP stdout");
        assert!(!chunk.is_empty(), "MCP stdout ended before the {method} reply");
        let end = chunk.iter().position(|byte| *byte == b'\n');
        let count = end.map_or(chunk.len(), |at| at + 1);
        assert!(line.len() + count <= REPLY_BYTES, "{method} reply exceeds the story's read bound");
        line.extend_from_slice(&chunk[..count]);
        output.consume(count);
        if end.is_some() {
            break;
        }
        if deadline.passed() {
            return Err(starved_or_fail(deadline));
        }
    }
    let reply: Value = serde_json::from_slice(&line).expect("one JSON-RPC reply line");
    assert_eq!(reply["jsonrpc"], "2.0");
    assert_eq!(reply["id"], id);
    assert!(reply["result"].is_object(), "{method} has a result");
    Ok(reply["result"].clone())
}

fn watching(what: &'static str, child: &Child) -> Deadline {
    let mut deadline = Deadline::arm(what, support::WITHIN);
    deadline.watch_process(child.id());
    deadline
}

fn finish(guard: &mut Guard, deadline: &Deadline) -> Result<(), Starved> {
    let child = guard.child.as_mut().expect("ctl child");
    while child.try_wait().expect("ctl status").is_none() {
        if deadline.passed() {
            return Err(starved_or_fail(deadline));
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    let output = guard.child.take().expect("exited ctl child").wait_with_output().expect("ctl outcome");
    assert_eq!(output.status.code(), Some(0), "{}", support::without_secrets(&output.stderr));
    Ok(())
}

fn starved_or_fail(deadline: &Deadline) -> Starved {
    match deadline.expired() {
        Expired::Starved(starved) => starved,
        Expired::Failed(figures) => panic!("{figures}"),
    }
}
