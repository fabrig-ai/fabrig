//! The same fake as an executable (smith/docs/design/protocol/programs.md, section 8;
//! smith/docs/design/testing-tiers.md, sections 2 and 3, and smith/docs/design/testing.md, section 4). All process state stays in scratch.

use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::Path,
    process::{Command, Output},
};

use skein_scratch::Scratch;
use smith_fake_claude::{CONFIG_DIR, LOGIN_FILE, OBSERVATIONS_FILE, observations};

fn invoke(home: &Path, config: Option<&Path>, args: &[&str]) -> Output {
    let mut command = Command::new(skein_scratch::paths::binary("fake-claude"));
    command.env_clear().env("HOME", home).current_dir(home).args(args);
    if let Some(config) = config {
        command.env(CONFIG_DIR, config);
    }
    command.output().expect("fake binary runs")
}

#[test]
fn the_binary_signs_in_and_reports_its_status() {
    let scratch = Scratch::new("fake-claude-login");
    let config = scratch.path().join("config");
    fs::create_dir(&config).expect("configuration directory");
    fs::set_permissions(&config, fs::Permissions::from_mode(0o700)).expect("private configuration");
    let login = invoke(scratch.path(), Some(&config), &["auth", "login"]);
    assert_eq!(login.status.code(), Some(0));
    assert_eq!(login.stdout, b"Signed in.\n");
    assert!(login.stderr.is_empty());
    assert_eq!(fs::read(config.join(LOGIN_FILE)).expect("login"), b"claude.ai");
    let status = invoke(scratch.path(), Some(&config), &["auth", "status"]);
    assert_eq!(status.status.code(), Some(0));
    assert!(status.stderr.is_empty());
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&status.stdout).expect("status JSON"),
        serde_json::json!({"loggedIn": true, "authMethod": "claude.ai", "apiProvider": "firstParty", "email": "you@example.com"})
    );
    let records = observations(&fs::read(config.join(OBSERVATIONS_FILE)).expect("observations"));
    assert_eq!(records.len(), 2);
    assert_eq!(records[0].arguments, ["auth", "login"]);
    assert_eq!(records[1].arguments, ["auth", "status"]);
    for record in records {
        assert_eq!(record.environment, ["CLAUDE_CONFIG_DIR", "HOME"]);
    }
    assert!(!scratch.path().join(".claude").exists());
}

#[test]
fn the_binary_refuses_without_a_configuration_directory() {
    let scratch = Scratch::new("fake-claude-no-config");
    let output = invoke(scratch.path(), None, &["auth", "login"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    assert_eq!(output.stderr, b"fake claude: CLAUDE_CONFIG_DIR is not set\n");
    assert_eq!(fs::read_dir(scratch.path()).expect("scratch").count(), 0);
}

#[test]
fn the_binary_logout_accepts_an_absent_directory() {
    let scratch = Scratch::new("fake-claude-absent-logout");
    let config = scratch.path().join("absent");
    let output = invoke(scratch.path(), Some(&config), &["auth", "logout"]);
    assert_eq!(output.status.code(), Some(0));
    assert!(output.stderr.is_empty());
    assert_eq!(output.stdout, b"Signed out.\n");
    assert!(!config.exists());
}

use crate::support;

use smith_fake_claude::{Answer, STORY_FILE, Seen, ServerScript, Step, Story, Tool, Turn, Verdict, seen};
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, Stdio};

fn print_child(story: Story) -> (Scratch, Child) {
    print_scripted_child(story, ServerScript::default())
}

fn print_scripted_child(story: Story, script: ServerScript) -> (Scratch, Child) {
    let scratch = Scratch::new("fake-claude-print");
    let config = scratch.path().join("config");
    let run = scratch.path().join("run");
    fs::create_dir(&config).expect("configuration");
    fs::create_dir(&run).expect("run directory");
    fs::write(config.join(LOGIN_FILE), b"claude.ai").expect("login");
    fs::write(config.join(STORY_FILE), story.encode()).expect("story");
    fs::write(scratch.path().join("unread"), b"test system prompt").expect("system prompt");
    let configuration = serde_json::json!({"mcpServers":{"smith":{"type":"stdio", "command":skein_scratch::paths::binary("fake-claude-server"),"args":[script.encode()],"env":{}}}});
    fs::write(run.join("mcp.json"), serde_json::to_vec(&configuration).expect("configuration JSON"))
        .expect("MCP configuration");
    let child = Command::new(skein_scratch::paths::binary("fake-claude"))
        .env_clear()
        .env("HOME", scratch.path())
        .env(CONFIG_DIR, &config)
        .current_dir(scratch.path())
        .args(support::print::arguments())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("print child");
    (scratch, child)
}

fn read_message(reader: &mut BufReader<std::process::ChildStdout>) -> serde_json::Value {
    let mut line = String::new();
    assert!(reader.read_line(&mut line).expect("read message") > 0, "message before EOF");
    serde_json::from_str(&line).expect("JSON message")
}

fn send_user(child: &mut Child) {
    child
        .stdin
        .as_mut()
        .expect("input")
        .write_all(b"{\"type\":\"user\",\"message\":{\"role\":\"user\",\"content\":\"hello\"}}\n")
        .expect("user message");
}

fn signal(child: &Child, name: &str, scratch: &Scratch) {
    assert!(
        Command::new("/bin/kill")
            .env_clear()
            .env("HOME", scratch.path())
            .env(CONFIG_DIR, scratch.path().join("config"))
            .args(["-s", name, &child.id().to_string()])
            .status()
            .expect("signal command")
            .success()
    );
}

fn hanging_child() -> (Scratch, std::process::Child, BufReader<std::process::ChildStdout>) {
    let story = Story { turns: vec![Turn::new(vec![Step::Text("waiting".into()), Step::Hang])], ..Story::default() };
    let (scratch, mut child) = print_child(story);
    let mut reader = BufReader::new(child.stdout.take().expect("output"));
    assert_eq!(read_message(&mut reader)["subtype"], "init");
    assert_eq!(read_message(&mut reader)["subtype"], "status");
    send_user(&mut child);
    assert_eq!(read_message(&mut reader)["type"], "assistant");
    (scratch, child, reader)
}

#[test]
fn the_binary_ends_a_turn_on_an_interrupt() {
    let (scratch, mut child, mut reader) = hanging_child();
    signal(&child, "INT", &scratch);
    let result = read_message(&mut reader);
    assert_eq!(result["terminal_reason"], "aborted_streaming");
    assert_eq!(result.get("stop_reason"), Some(&serde_json::Value::Null));
    assert_eq!(result["is_error"], true);
    let mut rest = String::new();
    assert_eq!(reader.read_line(&mut rest).expect("stdout closes after SIGINT"), 0);
    child.stdin.take();
    assert_eq!(child.wait().expect("exit").code(), Some(0));
}

#[test]
fn the_binary_exits_143_on_a_termination() {
    let story = Story { turns: vec![Turn::new(vec![Step::Text("waiting".into()), Step::Hang])], ..Story::default() };
    let (scratch, mut child) = print_child(story);
    let mut reader = BufReader::new(child.stdout.take().expect("output"));
    assert_eq!(read_message(&mut reader)["subtype"], "init");
    assert_eq!(read_message(&mut reader)["subtype"], "status");
    send_user(&mut child);
    assert_eq!(read_message(&mut reader)["type"], "assistant");
    child.stdin.take();
    signal(&child, "TERM", &scratch);
    assert_eq!(child.wait().expect("exit").code(), Some(143));
}

#[test]
fn the_binary_connects_to_its_server() {
    let story = Story {
        turns: vec![Turn::new(vec![Step::Call { tool: "finish".into(), input: serde_json::json!({"answer":"done"}) }])],
        ..Story::default()
    };
    let script = ServerScript {
        tools: vec![Tool { name: "finish".into(), answer: Answer::Text("accepted".into()) }],
        ..ServerScript::default()
    };
    let (_scratch, mut child) = print_scripted_child(story, script);
    let mut reader = BufReader::new(child.stdout.take().expect("output"));
    let init = read_message(&mut reader);
    assert_eq!(init["mcp_servers"], serde_json::json!([{"name":"smith","status":"connected","source":"dynamic"}]));
    assert!(init["tools"].as_array().expect("tools").contains(&serde_json::json!("mcp__smith__finish")));
    assert_eq!(read_message(&mut reader)["subtype"], "status");
    send_user(&mut child);
    assert_eq!(read_message(&mut reader)["message"]["content"][0]["name"], "mcp__smith__finish");
    assert_eq!(read_message(&mut reader)["message"]["content"][0]["content"], "accepted");
    assert_eq!(read_message(&mut reader)["subtype"], "success");
    child.stdin.take();
    assert_eq!(child.wait().expect("exit").code(), Some(0));
}

#[test]
fn bash_obeys_permission_and_reports_exit_status_and_output() {
    let run = |command: &str| Step::Bash { command: command.into() };
    let success = "test \"$HOME\" = \"$(pwd)\" && printf 'in %s\\n' \"${PWD##*/}\"";
    let failure = "printf 'before failure\\n'; printf 'diagnostic\\n' >&2; exit 7";
    let story =
        Story { turns: vec![Turn::new(vec![run("touch denied"), run(success), run(failure)])], ..Story::default() };
    let script = ServerScript { verdicts: vec![Verdict::Deny("Not allowed".into())], ..ServerScript::default() };
    let (scratch, mut child) = print_scripted_child(story, script);
    let mut reader = BufReader::new(child.stdout.take().expect("output"));
    assert_eq!(read_message(&mut reader)["subtype"], "init");
    assert_eq!(read_message(&mut reader)["subtype"], "status");
    send_user(&mut child);
    let directory = scratch.path().file_name().expect("scratch name").to_string_lossy();
    let stdout = format!("in {directory}\n");
    let ok = format!("exit status: 0\nstdout:\n{stdout}\nstderr:\n");
    for (expected, error) in [
        ("Not allowed", true),
        (ok.as_str(), false),
        ("exit status: 7\nstdout:\nbefore failure\n\nstderr:\ndiagnostic\n", true),
    ] {
        let mut message = read_message(&mut reader);
        while message["type"] == "system" {
            message = read_message(&mut reader);
        }
        assert_eq!(message["message"]["content"][0]["name"], "Bash");
        let result = read_message(&mut reader);
        assert_eq!(result["message"]["content"][0]["content"], expected);
        assert_eq!(result["message"]["content"][0]["is_error"], error);
    }
    assert_eq!(read_message(&mut reader)["subtype"], "success");
    child.stdin.take();
    assert_eq!(child.wait().expect("exit").code(), Some(0));
    assert!(!scratch.path().join("denied").exists());
    let observations = fs::read(scratch.path().join("config").join(OBSERVATIONS_FILE)).expect("observations");
    let commands: Vec<_> = seen(&observations).into_iter().filter(|row| matches!(row, Seen::Bash { .. })).collect();
    assert_eq!(
        commands,
        [
            Seen::Bash { command: success.into(), status: Some(0), stdout, stderr: String::new() },
            Seen::Bash {
                command: failure.into(),
                status: Some(7),
                stdout: "before failure\n".into(),
                stderr: "diagnostic\n".into(),
            },
        ]
    );
}
