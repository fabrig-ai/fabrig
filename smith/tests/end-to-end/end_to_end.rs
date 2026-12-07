mod credentials;
mod program_check;
mod program_children;
mod program_commands;
mod program_lifetime;
mod program_runs;
mod relay;
pub use smith_end_to_end_kit as support;

use smith_local_process_world::{Placement, referee::CheckoutRead};
use smith_real_world::{Scratch, World};

fn assert_delivered(scratch: &Scratch) {
    let checkout = scratch.checkout();
    let files = checkout.files(&checkout.head().expect("committed head"));
    for (path, expected) in [
        (b"original.txt".as_slice(), b"edited\n".as_slice()),
        (b"result.txt", b"new\n"),
        (b"command.txt", b"ran\n"),
        (b"checks-ran.txt", b"checked\n"),
    ] {
        assert_eq!(
            files.get(path).expect("delivered file").as_slice(),
            expected,
            "delivered {}",
            String::from_utf8_lossy(path)
        );
    }
}

#[test]
fn the_terminal_modes_are_unchanged_after_smith_exits() {
    use smith_local_process_world::terminal::Action;
    let scratch = Scratch::new();
    let _file = support::user_layer(&scratch, &support::fake_provider_settings(&scratch));
    let (ran, queries) = support::chat_modes(
        &scratch,
        vec![Action::Wait(b"> ".as_slice().into()), Action::Send(b"Ask first\n".as_slice().into()), Action::Eof],
    );
    assert_eq!(ran.code, 0, "{}", String::from_utf8_lossy(&ran.stderr));
    assert_eq!(queries.len(), 1);
}

#[test]
fn end_of_input_at_the_terminal_lets_the_run_answer_then_exits_0() {
    use smith_local_process_world::terminal::Action;
    use std::os::unix::fs::PermissionsExt;
    let scratch = Scratch::new();
    let mut settings: toml::Value =
        toml::from_str(std::str::from_utf8(&support::fake_provider_settings(&scratch)).unwrap()).unwrap();
    settings["accounts"]["openai"] =
        toml::Value::try_from(serde_json::json!({"provider":"openai", "source":"key"})).unwrap();
    settings["endpoints"]["openai"].as_table_mut().unwrap().insert("preset".into(), "openai".into());
    let _file = support::user_layer(&scratch, toml::to_string(&settings).unwrap().as_bytes());
    let token: serde_json::Value =
        serde_json::from_slice(&std::fs::read(scratch.path().join("auth.json")).unwrap()).unwrap();
    let key = scratch.path().join("credentials/keys/openai");
    std::fs::create_dir_all(key.parent().unwrap()).unwrap();
    std::fs::write(&key, token["tokens"]["access_token"].as_str().unwrap()).unwrap();
    std::fs::set_permissions(&key, std::fs::Permissions::from_mode(0o600)).unwrap();
    let ran = support::key_chat(
        &scratch,
        vec![Action::Wait(b"> ".as_slice().into()), Action::Send(b"Ask first\n".as_slice().into()), Action::Eof],
    );
    assert_eq!(ran.code, 0, "{}", String::from_utf8_lossy(&ran.stderr));
    assert!(String::from_utf8_lossy(&ran.stdout).contains("API key"));
    assert!(skein_lib::bytes::find(&ran.stdout, b"First answer").is_some());
}

#[test]
fn a_window_size_change_reaches_the_status_line() {
    use smith_local_process_world::terminal::Action;
    let scratch = Scratch::new();
    let _file = support::user_layer(&scratch, &support::fake_provider_settings(&scratch));
    let (ran, queries) = support::chat_resized(
        &scratch,
        vec![
            Action::Wait(b"> ".as_slice().into()),
            Action::Send(b"Ask first\n".as_slice().into()),
            Action::Wait(b"openai/gpt-6-luna; API key: in ".as_slice().into()),
            Action::Wait(b"\r\nFinishing now\r\n".as_slice().into()),
            Action::Send(b"Again\n".as_slice().into()),
            Action::Eof,
        ],
    );
    assert_eq!(ran.code, 0, "{}", String::from_utf8_lossy(&ran.stderr));
    assert_eq!(queries.len(), 2);
    let widths: Vec<_> = ran
        .stdout
        .split(|byte| *byte == b'\n')
        .map(|line| line.strip_suffix(b"\r").unwrap_or(line))
        .filter(|line| line.starts_with(b"openai/gpt-6-luna;"))
        .map(<[u8]>::len)
        .collect();
    assert_eq!(widths, [80, 20]);
}

#[test]
fn the_shipped_local_and_agent_answer_on_a_terminal() {
    let scratch = Scratch::new();
    let scenario = World::new(31, &scratch, Placement::Spawned, b"First answer").scenario;
    let seen = support::run(&scratch, scenario);
    assert_eq!(seen.queries.len(), 1);
}

#[test]
fn a_first_run_signs_in_and_ends_with_a_commit_in_place() {
    let scratch = Scratch::new();
    let mut scenario = World::changed(32, &scratch, Placement::Spawned).scenario;
    scenario.launch.authenticated = true;
    scenario.authentication = Some(smith_local_process_world::world::Authentication::SignIn);
    std::fs::remove_file(scenario.launch.token_directory.join("0.json")).expect("first sign-in has no token");
    let seen = support::run(&scratch, scenario);
    let oauth = seen.oauth.expect("issuer and browser observations");
    assert_eq!(oauth.posts, 1);
    assert_eq!(oauth.pages, 1);
    assert!(oauth.browser_replied && oauth.saved_before_query);
    assert_delivered(&scratch);
}

#[test]
fn an_interrupt_cancels_the_run() {
    use smith_local_process_world::terminal::Action;
    let scratch = Scratch::new();
    let _file = support::user_layer(&scratch, &support::fake_provider_settings(&scratch));
    let ran = support::chat_waiting(
        &scratch,
        vec![
            Action::Send(b"hello\n".as_slice().into()),
            Action::Wait(b"Starting now".as_slice().into()),
            Action::Send(Box::new([3])),
            Action::Wait(b"interrupted: the run was cancelled".as_slice().into()),
            Action::Eof,
        ],
    );
    assert_eq!(ran.code, 0, "{}", String::from_utf8_lossy(&ran.stderr));
    assert!(skein_lib::bytes::find(&ran.stdout, b"interrupted: the run was cancelled").is_some());
}

#[test]
fn an_agent_configuration_metadata_refusal_reaches_stderr() {
    let scratch = Scratch::new();
    let agent = skein_scratch::paths::binary("smith-agent");
    let errors = support::refusal_program(&agent, &scratch, vec!["".into()]);
    assert!(String::from_utf8_lossy(&errors).contains("configuration metadata"));
}

#[test]
fn a_product_settings_metadata_refusal_reaches_stderr() {
    let scratch = Scratch::new();
    let config = scratch.path().join("config/smith/config.toml");
    std::fs::create_dir_all(&config).expect("settings metadata refusal");
    let errors = support::refusal_code(&scratch, Vec::new(), 2);
    assert!(String::from_utf8_lossy(&errors).contains("regular file"));
}

fn agent_document(address: &str) -> serde_json::Value {
    serde_json::json!({
        "profile":{"name":"standard","declared":{"memory":1_099_511_627_776_u64,"conversations":1,"calls_per_response":2,"tool_payload":256,"read_window":256},"policy":{"group_stop":10}},
        "endpoints":[{"name":"fake","number":0,"dialect":3,"provider":"openai","address":address,"transport":"plaintext","connect":1000,"handshake":1000,
            "limits": {"window":65536,"output":512,"reasoning_item":64,"head":1000,"idle":1000}}],
        "environment":[]
    })
}

fn agent_refusal(document: &serde_json::Value) -> Vec<u8> {
    let scratch = Scratch::new();
    let path = scratch.path().join("agent-config.json");
    std::fs::write(&path, serde_json::to_vec(document).expect("agent configuration")).expect("configuration fixture");
    support::refusal_program(&skein_scratch::paths::binary("smith-agent"), &scratch, vec![path.into()])
}

#[test]
fn an_agent_channel_end_is_reported_to_stderr() {
    let errors = agent_refusal(&agent_document("127.0.0.1:8080"));
    assert_eq!(
        String::from_utf8_lossy(&errors).lines().last(),
        Some("smith: the run could not answer: the channel ended before the answer")
    );
}

#[test]
fn local_host_io_failure_keeps_exit_1() {
    let scratch = Scratch::new();
    let _file = support::user_layer(&scratch, &support::fake_provider_settings(&scratch));
    let state = scratch.path().join("state");
    std::fs::write(&state, b"a file cannot be the state directory").expect("block state directory");
    let ran = support::smith(&scratch, &["exec", "hello", "--chat", "refused"], b"");
    assert_eq!(ran.code, 1);
    assert!(String::from_utf8_lossy(&ran.stderr).contains("Not a directory"));
    assert_eq!(std::fs::read(state).expect("unchanged state file"), b"a file cannot be the state directory");
}

#[test]
fn smith_agent_spawned_by_the_sample_host_answers() {
    support::sample_host::run();
}

#[cfg(target_os = "linux")] // Landlock is Linux's.
#[test]
fn smith_agent_shell_is_denied_outside_its_reach_and_the_run_answers() {
    use skein_fake_llm_domain::api::{Line, Part, Query, Script};
    use skein_io::kernel::{Reach, Rights, Rule};
    use std::path::Path;

    fn parts(query: &Query) -> impl Iterator<Item = &Part> {
        query.messages.iter().flat_map(|message| message.parts.iter())
    }

    const PRIOR: &[u8] = b"{\"prior\":true}\n";
    const OUTSIDE_TEXT: &[u8] = b"the ungranted file's own text";
    let scratch = Scratch::new();
    let workspace = scratch.path().join("work");
    let temporary = scratch.path().join("run-scratch");
    let outside = scratch.path().join("outside.txt");
    let trace = scratch.path().join("trace.jsonl");
    let destination = scratch.path().join("events.jsonl");
    std::os::unix::fs::symlink("trace.jsonl", &destination).expect("append follows a relative link within the anchor");
    std::fs::write(&trace, PRIOR).expect("worker precreates the trace before confining the agent");
    std::fs::create_dir(&workspace).expect("writable workspace");
    std::fs::create_dir(&temporary).expect("writable run scratch");
    std::fs::write(&outside, OUTSIDE_TEXT).expect("file beside the workspace, outside the reach");

    let quoted = outside.to_str().expect("UTF-8 test path").replace('\'', "'\\''");
    let arguments = serde_json::json!({"command": format!("cat '{quoted}'")});
    let calls = |name: &[u8], arguments: &[u8]| {
        smith_agent_world::fixture::calls(Box::new([Line::Call { name: name.into(), arguments: arguments.into() }]), 1)
    };
    let script = Script {
        pace: None,
        cue: Box::new([]),
        turns: Box::new([
            calls(b"shell", arguments.to_string().as_bytes()),
            calls(b"finish", br#"{"form":"report","text":"Continued after the command","fields":{}}"#),
        ]),
    };
    let queries =
        support::sample_host::run_reached(&scratch, &workspace, script, &destination, |root, agent, document| {
            let rule = |path: &Path, rights| {
                // RESOLVE_BENEATH cannot follow absolute links; grant the resolved target.
                let path = path.canonicalize().unwrap_or_else(|error| panic!("reach path {}: {error}", path.display()));
                Rule {
                    root,
                    path: path.strip_prefix("/").expect("absolute grant").as_os_str().as_encoded_bytes().into(),
                    rights,
                }
            };
            let mut rules = vec![
                rule(&workspace, Rights::FULL),                            // The shell's working tree.
                rule(&temporary, Rights::FULL), // The run's private writable scratch, not its parent.
                rule(agent, Rights::READ_FILE.union(Rights::EXECUTE)), // The shipped agent, not its build directory.
                rule(document, Rights::READ_FILE), // The agent's startup configuration.
                rule(&trace, Rights::READ_WRITE_FILE), // The parent has no grant.
                rule(&scratch.path().join("root.der"), Rights::READ_FILE), // Trust the fake HTTPS provider.
                rule(Path::new("/proc"), Rights::READ), // Process bookkeeping.
                rule(Path::new("/usr"), Rights::READ_EXECUTE), // System programs and libraries.
            ];
            // Shell and dynamic loader paths, including on split-/usr machines.
            for path in ["/bin", "/lib", "/lib64", "/usr/lib"] {
                if Path::new(path).exists() {
                    rules.push(rule(Path::new(path), Rights::READ_EXECUTE));
                }
            }
            for device in ["/dev/null", "/dev/zero", "/dev/full", "/dev/random", "/dev/urandom"] {
                rules.push(rule(Path::new(device), Rights::READ_WRITE_FILE));
            }
            Reach { abi: Reach::ABI, rules: rules.into_boxed_slice() }
        });

    check_reached_trace(&trace, PRIOR);

    for query in &queries {
        let mut contents = parts(query).map(|part| match part {
            Part::Opaque { bytes } => bytes,
            Part::Text { text } => text,
            Part::ToolCall { arguments, .. } => arguments,
            Part::ToolOutput { output, .. } => output,
        });
        assert!(
            skein_lib::bytes::find(&query.system, OUTSIDE_TEXT).is_none()
                && contents.all(|bytes| skein_lib::bytes::find(bytes, OUTSIDE_TEXT).is_none()),
            "the outside file's contents must never reach the provider"
        );
    }
    let [_, later] = queries.as_slice() else { panic!("shell and finish need two requests, saw {}", queries.len()) };
    let call = parts(later)
        .find_map(|part| match part {
            Part::ToolCall { id, name, .. } if name.as_ref() == b"shell" => Some(id),
            Part::Opaque { .. } | Part::Text { .. } | Part::ToolCall { .. } | Part::ToolOutput { .. } => None,
        })
        .expect("the next request repeats the shell call");
    let output = parts(later)
        .find_map(|part| match part {
            Part::ToolOutput { id, output, .. } if id == call => Some(output),
            Part::Opaque { .. } | Part::Text { .. } | Part::ToolCall { .. } | Part::ToolOutput { .. } => None,
        })
        .expect("the next request carries the shell result");
    let output = std::str::from_utf8(output).expect("shell result text");
    let exit = output.lines().next().and_then(|line| line.strip_prefix("Error: exit code "));
    assert!(
        exit.and_then(|code| code.parse::<u8>().ok()).is_some_and(|code| code != 0),
        "nonzero command exit: {output}"
    );
    // The head and tail of the command output can split a long absolute path.
    assert!(
        output.contains("cat: ") && output.contains("outside.txt") && output.contains(": Permission denied"),
        "cat was denied the outside file: {output}"
    );
}

#[cfg(target_os = "linux")]
fn check_reached_trace(trace: &std::path::Path, prior: &[u8]) {
    let recorded = std::fs::read(trace).expect("read the settled trace");
    let appended = recorded.strip_prefix(prior).expect("startup opens the trace without truncating it");
    let first = appended.split(|byte| *byte == b'\n').next().expect("first appended event");
    let event: serde_json::Value = serde_json::from_slice(first).expect("appended event record");
    assert_eq!(
        event.get("type").and_then(serde_json::Value::as_str),
        Some("session.started"),
        "the file-only grant admits the agent's startup trace"
    );
}

#[test]
fn smith_check_json_shows_each_value_with_its_layer() {
    let scratch = Scratch::new();
    let _file = support::user_layer(&scratch, b"model='openai/gpt-6-luna'\neffort='low'\n[accounts.openai]\nprovider='openai'\nsource='env'\nvariable='SMITH_FIXTURE_TOKEN'\n[endpoints.openai]\naddress='127.0.0.1:443'\n");
    let directory = scratch.path().join(".smith");
    std::fs::create_dir(&directory).expect("repository layer");
    std::fs::write(directory.join("config.toml"), b"[environment.set]\nREPO='repository-value'\n")
        .expect("repository environment");
    let ran = support::smith(&scratch, &["check", "--json", "-c", "effort='high'"], b"");
    assert_eq!(ran.code, 3, "{}", String::from_utf8_lossy(&ran.stderr));
    let report: serde_json::Value = serde_json::from_slice(&ran.stdout).expect("one check document");
    assert_eq!(report["version"], 2);
    assert_eq!(report["outside_models"]["anthropic/claude-opus-5-5"], "sub_agents is off");
    assert_eq!(report["settings"]["values"]["model"]["origin"]["layer"], "user");
    assert_eq!(report["settings"]["values"]["effort"]["value"], "high");
    assert_eq!(report["settings"]["values"]["effort"]["origin"]["kind"], "override");
    assert_eq!(report["settings"]["values"]["environment.set.REPO"]["origin"]["layer"], "repository");
    assert!(!String::from_utf8_lossy(&ran.stdout).contains("repository-value"));
    assert_eq!(
        report["formats"],
        serde_json::json!({"channel":14,"charter":5,"transcript":8,"events":4,"chat_store":1,"check":2})
    );
    for tool in ["sh", "rg", "git"] {
        assert!(report["tools"][tool].as_str().expect("tool path").starts_with('/'));
    }
    assert_eq!(report["agent"], serde_json::json!({"name":"smith", "version":env!("CARGO_PKG_VERSION")}));
    assert!(report.get("build").is_none(), "check reports the agent name and version");
}

#[test]
fn smith_exec_json_ends_accepted_with_its_events_and_exit_0() {
    let scratch = Scratch::new();
    let _file = support::user_layer(&scratch, &support::fake_provider_settings(&scratch));
    let ran = support::exec_with_provider(&scratch, &["exec", "--json", "-"], b"Ask first\n", support::Reply::Accepted);
    assert_eq!(ran.code, 0, "{}", String::from_utf8_lossy(&ran.stderr));
    let records: Vec<serde_json::Value> = ran
        .stdout
        .split(|byte| *byte == b'\n')
        .filter(|line| !line.is_empty())
        .map(|line| serde_json::from_slice(line).expect("event record"))
        .collect();
    assert_eq!(records.first().unwrap()["type"], "session.started");
    assert_eq!(records.first().unwrap()["mode"], "exec");
    assert_eq!(records.first().unwrap()["versions"]["chat_store"], 1);
    assert_eq!(records.last().unwrap()["type"], "session.ended");
    assert_eq!(records.last().unwrap()["exit"], 0);
    assert!(records.iter().any(|r| r["type"] == "run.completed"));
    assert!(skein_lib::bytes::find(&ran.stderr, b"smith: accepted in").is_some());
}

#[test]
fn the_trace_file_is_read_as_it_grows() {
    let scratch = Scratch::new();
    let _file = support::user_layer(&scratch, &support::fake_provider_settings(&scratch));
    let ran = support::exec_with_provider(
        &scratch,
        &["exec", "--trace", "events.jsonl", "-"],
        b"Ask first\n",
        support::Reply::Accepted,
    );
    assert_eq!(ran.code, 0, "{}", String::from_utf8_lossy(&ran.stderr));
    assert_eq!(ran.stdout, b"First answer");
    let bytes = std::fs::read(scratch.path().join("events.jsonl")).unwrap();
    assert!(bytes.ends_with(b"\n"));
    for line in bytes.split(|byte| *byte == b'\n').filter(|line| !line.is_empty()) {
        let _record: serde_json::Value = serde_json::from_slice(line).unwrap();
    }
}

#[test]
fn smith_exec_json_writes_its_result_file_beside_the_event_stream() {
    let scratch = Scratch::new();
    let _file = support::user_layer(&scratch, &support::fake_provider_settings(&scratch));
    let ran = support::exec_with_provider(
        &scratch,
        &["exec", "--json", "-o", "answer.txt", "-"],
        b"Ask first\n",
        support::Reply::Accepted,
    );
    assert_eq!(ran.code, 0, "{}", String::from_utf8_lossy(&ran.stderr));
    assert_eq!(std::fs::read(scratch.path().join("answer.txt")).unwrap(), b"First answer");
    let records = output_records(&ran.stdout);
    assert_eq!(records.last().unwrap()["type"], "session.ended");
    assert_eq!(records.last().unwrap()["exit"], 0);
    assert_eq!(records.iter().find(|record| record["type"] == "run.completed").unwrap()["status"], "accepted");
}

fn output_records(bytes: &[u8]) -> Vec<serde_json::Value> {
    bytes
        .split(|byte| *byte == b'\n')
        .filter(|line| !line.is_empty())
        .map(|line| serde_json::from_slice(line).expect("event record"))
        .collect()
}

#[test]
fn smith_exec_ephemeral_removes_its_private_files_after_acceptance() {
    let scratch = Scratch::new();
    let _file = support::user_layer(&scratch, &support::fake_provider_settings(&scratch));
    let ran = support::exec_with_provider(
        &scratch,
        &["exec", "--ephemeral", "-o", "answer.txt", "-"],
        b"Ask first\n",
        support::Reply::Accepted,
    );
    assert_eq!(ran.code, 0, "{}", String::from_utf8_lossy(&ran.stderr));
    assert_eq!(ran.stdout, b"First answer");
    assert_eq!(std::fs::read(scratch.path().join("answer.txt")).unwrap(), b"First answer");
    assert_eq!(ephemeral_directories(&scratch), Vec::<std::path::PathBuf>::new());
    assert!(!String::from_utf8_lossy(&ran.stderr).contains("smith: warning: ephemeral directory "));
}

/// What an ephemeral run left in the scratch runtime directory, where its
/// private directory is made; none is ever made under the state directory
/// (smith/docs/design/shell/commands.md 2).
fn ephemeral_directories(scratch: &Scratch) -> Vec<std::path::PathBuf> {
    let state = std::fs::read_dir(scratch.path().join("state")).into_iter().flatten();
    assert!(
        !state
            .map(|entry| entry.expect("scratch state entry").file_name())
            .any(|name| name.as_encoded_bytes().starts_with(b".smith-exec-")),
        "no ephemeral directory under the state directory"
    );
    std::fs::read_dir(scratch.path().join("runtime"))
        .expect("the scratch runtime directory holds the private directory")
        .map(|entry| entry.expect("scratch runtime entry").path())
        .collect()
}

fn login_settings(scratch: &Scratch, registration: &str) {
    let directory = scratch.path().join("config/smith");
    std::fs::create_dir_all(&directory).expect("scratch user layer");
    std::fs::write(
        directory.join("config.toml"),
        format!(
            "credentials='{}'\n[accounts.test]\nsource='sign_in'\n{registration}",
            scratch.path().join("credentials").display()
        ),
    )
    .expect("scratch registration");
}

#[test]
fn smith_login_signs_in_against_the_fake_issuer_and_exits_0() {
    let scratch = Scratch::new();
    login_settings(
        &scratch,
        &format!(
            "client_id='client'\nauthorization_url='http://{issuer}/authorize'\ntoken_url='http://{issuer}/token'\nredirect_uri='http://127.0.0.1:{redirect}/callback'\nscope='read'\ntoken_format='form'\n",
            issuer = smith_real_world::address(34_444),
            redirect = smith_real_world::redirect_port()
        ),
    );
    let ran = support::login::sign_in(&scratch);
    assert_eq!(ran.code, 0);
    assert!(String::from_utf8_lossy(&ran.stderr).contains("account test: signed in"));
    let file = scratch.path().join("credentials/tokens/test");
    let secret = skein_shell::read_private_file(
        &file,
        smith_local_shell::credentials::token_limits().record_bytes,
        skein_shell::effective_user(),
    )
    .expect("kept private record");
    let record = skein_oauth::decode_record(secret.expose(), &smith_local_shell::credentials::token_limits())
        .expect("native record");
    assert!(record.access_token.expose() == b"access-new", "access credential retained");
    assert!(
        record.refresh_token.as_ref().map(skein_lib::Secret::expose) == Some(b"refresh-new".as_slice()),
        "refresh credential retained"
    );
    assert!(!scratch.path().join("state/smith/tokens").exists(), "credentials kept apart from chat state");
}
