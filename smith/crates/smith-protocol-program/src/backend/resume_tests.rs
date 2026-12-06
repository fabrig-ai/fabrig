#![expect(clippy::disallowed_methods, reason = "ordinary deterministic harness, programming-model.md 10.2")]
use super::{
    fixtures::{env, request, resumable as launchable, resume_request as history},
    *,
};
use crate::backend::fixtures::COMPLETION;
use alloc::string::ToString;

#[test]
fn resumed_activation_receives_current_charter_and_documents() {
    for old_document in ["", "\n## Document rules.md\nhead old: use COPPER."] {
        let mut backend = launchable();
        let mut request = history(&backend);
        let FromDomain::Complete { prompt, .. } = &mut request else { panic!("complete") };
        prompt.system =
            b"End every reply with the word ZINC.\n\n## Document rules.md\nhead new: use SILVER.".as_slice().into();
        prompt.messages[0].content = Box::new([llm::Block::Text {
            text: skein_lib::bytes::concat(&[b"End every reply with the word COPPER.", old_document.as_bytes()]),
            replay: None,
        }]);
        fixtures::retain_request(request, &mut backend);
        backend.launch_spec().expect("resume spawn");
        let value: serde_json::Value =
            serde_json::from_slice(backend.outgoing.as_ref().expect("resume input")).expect("one user message");
        let text = value["message"]["content"].as_str().expect("resume text");
        assert!(text.contains("End every reply with the word ZINC."), "current instructions missing: {text}");
        assert!(text.contains("head new: use SILVER."), "current document missing: {text}");
        assert!(!text.contains("COPPER"), "saved history must stay in the native session");
        assert!(text.contains("result of wait-id: wait result\nnew instruction\n"));
    }
}

#[test]
fn activation_refresh_is_measured_and_bounded_with_its_tail() {
    let backend = launchable();
    let render = |maximum, capture| {
        let FromDomain::Complete { mut prompt, .. } = history(&backend) else { panic!("complete") };
        prompt.system = b"ZINC \"quoted\"\n## Document\nnew head: caf\xc3\xa9".as_slice().into();
        tail::render_activation(
            &mut prompt,
            &backend.ledger,
            &backend.settings.translation,
            maximum,
            b"pause\n",
            capture,
        )
    };
    let rendered = render(backend.settings.input_bytes, true).expect("refresh fits");
    let value: serde_json::Value = serde_json::from_slice(&rendered.line).expect("escaped JSON");
    assert_eq!(
        value["message"]["content"].as_str().expect("text").as_bytes(),
        rendered.text.expect("observed").as_ref()
    );
    assert!(
        value["message"]["content"].as_str().expect("text").contains("ZINC \"quoted\"\n## Document\nnew head: café")
    );
    let length = u32::try_from(rendered.line.len()).expect("bounded input");
    assert!(render(length - 1, false).is_none(), "refresh shares the serialized input ceiling");
    assert!(render(length, false).is_some(), "exact ceiling fits");
}

#[test]
fn a_resume_names_the_window_s_session() {
    let mut backend = launchable();
    let id = backend.startup.session();
    let spawn = backend.launch_spec().expect("resume spawn");
    assert!(spawn.args.windows(2).any(|pair| pair[0].as_ref() == b"--resume" && pair[1].as_ref() == id));
    assert!(!spawn.args.iter().any(|argument| argument.as_ref() == b"--session-id"));
}

#[test]
fn a_resume_uses_the_new_model_and_the_saved_program_session() {
    let mut backend = launchable();
    let id = backend.startup.session();
    let mut request = history(&backend);
    let FromDomain::Complete { prompt, .. } = &mut request else { panic!("complete") };
    prompt.model = b"new-model".as_slice().into();
    fixtures::retain_request(request, &mut backend);
    let spawn = backend.launch_spec().expect("resume spawn");
    let value = |flag: &[u8]| spawn.args.iter().skip_while(|word| word.as_ref() != flag).nth(1).map(AsRef::as_ref);
    assert_eq!(value(b"--resume"), Some(id.as_slice()));
    assert_eq!(value(b"--model"), Some(b"new-model".as_slice()));
}

#[test]
fn the_tail_goes_as_one_user_message() {
    let mut backend = launchable();
    backend.launch_spec().expect("resume spawn");
    let value: serde_json::Value = serde_json::from_slice(backend.outgoing.as_ref().expect("tail")).expect("line");
    assert_eq!(
        value["message"]["content"],
        "(The agent paused your last turn: the run was parked and has resumed.)\nresult of wait-id: wait result\nnew instruction\n"
    );
    assert!(!value.to_string().contains("task"));
}

fn stderr_failure(backend: &mut Backend, detail: &[u8]) -> llm::Failure {
    backend.stderr = Tail::with_capacity(128);
    backend.stderr_wrapped = false;
    fixtures::attach_pipes(Pipes { errors: Some(Token::new(33)), ..backend.process.pipes() }, backend);
    backend.io_event(
        &env(0),
        io::Event::Stream { owner: Token::new(33), up: skein_lib::stream::Up::Bytes(detail.into()) },
        &mut Queue::with_capacity(32),
        &mut Queue::with_capacity(64),
    );
    backend.exit_failure()
}

#[test]
fn a_missing_session_is_gone() {
    let mut backend = launchable();
    fixtures::preparing(&mut backend);
    fixtures::exited_process(Some(1), &mut backend);
    assert_eq!(
        stderr_failure(&mut backend, b"No conversation found with session ID: example"),
        llm::Failure::SessionGone
    );
    assert_eq!(stderr_failure(&mut backend, b"Session ID is already in use"), llm::Failure::Program { exit: Some(1) });
    assert_eq!(
        stderr_failure(&mut backend, b"Other failure: No conversation found with session ID"),
        llm::Failure::Program { exit: Some(1) }
    );
    fixtures::initialized(&mut backend);
    assert_eq!(
        stderr_failure(&mut backend, b"No conversation found with session ID"),
        llm::Failure::Program { exit: Some(1) }
    );
    fixtures::preparing(&mut backend);
    fixtures::fresh_window(&mut backend);
    assert_eq!(
        stderr_failure(&mut backend, b"No conversation found with session ID"),
        llm::Failure::Program { exit: Some(1) }
    );
}

#[test]
fn a_park_while_waiting_interrupts() {
    let mut below = Queue::with_capacity(64);
    let mut backend = launchable();
    fixtures::initialized(&mut backend);
    fixtures::attach_process(Some(backend.token(Owner::Program)), &mut backend);
    fixtures::attach_pipes(Pipes::from_spawn(&[Token::new(31), Token::new(32), Token::new(33)]), &mut backend);
    fixtures::answered_completion(&mut backend); // The wait completion was delivered; its held RPC remains unanswered.
    backend.turns.result = false;
    let mut held = reply_tests::call(b"wait-id");
    held.name = b"foo".as_slice().into();
    backend.ledger.push(held).ok().expect("ledger");
    fixtures::connect_server(&mut backend);
    let server = backend.startup.server_mut().expect("server");
    server.from_io(
        env(0).now,
        io::Event::Stream {
            owner: Token::new(101),
            up: skein_lib::stream::Up::Bytes(
                br#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"foo","arguments":{}}}
"#
                .as_slice()
                .into(),
            ),
        },
        &mut backend.server_up,
        &mut below,
    );
    let call = backend.server_up.pop().expect("held RPC");
    backend.calls.push(call).expect("call room");
    backend.match_calls(&mut below);
    assert!(backend.ledger.get(0).expect("held call").rpc.is_some());
    fixtures::clear_completion(&mut backend);
    let mut up = Queue::with_capacity(32);

    backend.close(&env(0), &mut up, &mut below);
    for effect in &below {
        if let Below::Io(io::Request::Signal { signal: kernel::Signal::Interrupt, .. }) = effect {
            return;
        }
    }
    panic!("held wait must be interrupted");
}

fn no_spawn(below: &Queue<Below>) {
    for effect in below {
        if let Below::Io(io::Request::Spawn { .. }) = effect {
            panic!("spawn before the old stop settled");
        }
    }
}

fn launch_from_listener(
    backend: &mut Backend,
    seconds: u64,
    up: &mut Queue<ToDomain>,
    below: &mut Queue<Below>,
) -> kernel::Spawn {
    backend.from_io(
        &env(seconds),
        BelowEvent::Io(io::Event::Listening {
            owner: backend.first,
            listener: backend.first,
            addr: io::Addr::Ip(core::net::SocketAddr::from(([127, 0, 0, 1], 47100))),
        }),
        up,
        below,
    );
    for _ in 0_u32..3 {
        backend.from_io(
            &env(seconds),
            BelowEvent::File {
                event: file::Event::Stored {
                    owner: backend.token(Owner::Files),
                    digest: io::digest::digest(b"fixture"),
                },
                descriptor: None,
            },
            up,
            below,
        );
    }
    let mut spawn = None;
    while let Some(effect) = below.pop() {
        if let Below::Io(io::Request::Spawn { spawn: found, .. }) = effect {
            assert!(spawn.replace(found).is_none(), "one launch");
        }
    }
    spawn.expect("backend emitted the spawn")
}

const RESUME_INIT: &[u8] = br#"{"type":"system","subtype":"init","mcp_servers":[{"name":"smith","status":"connected"}],"tools":["mcp__smith__permission_prompt"]}"#;

fn running_history(up: &mut Queue<ToDomain>, below: &mut Queue<Below>) -> (Backend, [u8; 16]) {
    let mut backend = launchable();
    fixtures::preparing(&mut backend);
    fixtures::claim_completion(COMPLETION, &mut backend);
    backend.open_runs(env(0).now, below);
    for (file, descriptor) in [(Token::new(42), kernel::Fd::new(43)), (Token::new(44), kernel::Fd::new(45))] {
        backend.from_io(
            &env(0),
            BelowEvent::File {
                event: file::Event::Opened { owner: backend.token(Owner::Files), file, len: 0 },
                descriptor: Some(descriptor),
            },
            up,
            below,
        );
    }
    backend.from_io(
        &env(0),
        BelowEvent::File { event: file::Event::Made { owner: backend.token(Owner::Files) }, descriptor: None },
        up,
        below,
    );
    let first = launch_from_listener(&mut backend, 0, up, below);
    let id = backend.startup.running_session().expect("window ID");
    assert!(first.args.windows(2).any(|pair| pair[0].as_ref() == b"--resume" && pair[1].as_ref() == session::uuid(id)));
    backend.from_io(
        &env(0),
        BelowEvent::Io(io::Event::Spawned {
            owner: backend.token(Owner::Program),
            child: backend.token(Owner::Program),
            pipes: Box::new([Token::new(31), Token::new(32), Token::new(33)]),
        }),
        up,
        below,
    );
    backend.from_io(
        &env(0),
        BelowEvent::Io(io::Event::Output {
            owner: Token::new(31),
            up: skein_lib::stream::OutputUp::Settled {
                right: Token::new(1),
                outcome: skein_lib::stream::OutputOutcome::Granted,
            },
        }),
        up,
        below,
    );
    backend.line(&env(0), RESUME_INIT, up, below);
    (backend, id)
}

fn settle_stopped_process(backend: &mut Backend, up: &mut Queue<ToDomain>, below: &mut Queue<Below>) {
    no_spawn(below);
    backend.from_io(
        &env(1),
        BelowEvent::Io(io::Event::Stream {
            owner: Token::new(32),
            up: skein_lib::stream::Up::Bytes(b"{\"type\":\"result\",\"is_error\":true}\n".as_slice().into()),
        }),
        up,
        below,
    );
    backend.from_io(
        &env(1),
        BelowEvent::Io(io::Event::Exited { owner: backend.token(Owner::Program), exit: kernel::Exit::Code(0) }),
        up,
        below,
    );
    for owner in [Token::new(31), Token::new(32), Token::new(33), backend.token(Owner::Program)] {
        backend.from_io(&env(1), BelowEvent::Io(io::Event::Closed { owner }), up, below);
        no_spawn(below);
    }
    assert!(backend.startup.switching(), "the MCP listener still belongs to the old process");
    backend.from_io(&env(1), BelowEvent::Io(io::Event::Closed { owner: backend.first }), up, below);
    no_spawn(below);
}

#[test]
fn a_retry_after_a_stopped_process_resumes() {
    let mut up = Queue::with_capacity(32);
    let mut below = Queue::with_capacity(64);
    let (mut backend, id) = running_history(&mut up, &mut below);
    let run_directory = skein_lib::bytes::concat(&[&backend.run_relative(), b"/work"]);
    let run_root = backend.settings.directory.expect("private directory root").descriptor;
    below = Queue::with_capacity(64);
    backend.fire(&env(1), &mut up, &mut below);
    let Some(ToDomain::Failed { failure, .. }) = up.pop() else { panic!("head failure") };
    assert_eq!(failure, llm::Failure::TimedOut { phase: llm::CompletionPhase::Head });
    while backend.pop_measure().is_some() {}
    let mut retry = history(&backend);
    let FromDomain::Complete { owner, prompt, .. } = &mut retry else { panic!("retry") };
    *owner = Token::new(81);
    prompt.system = b"A consumed retry must not repeat the activation refresh.".as_slice().into();
    backend.from_domain(&env(1), retry, &mut up, &mut below);
    settle_stopped_process(&mut backend, &mut up, &mut below);
    assert!(up.is_empty(), "the old result has no terminal for the retry");
    assert!(backend.startup.resuming());
    assert!(!backend.closed());
    let spawn = launch_from_listener(&mut backend, 1, &mut up, &mut below);
    assert_eq!(spawn.root, run_root);
    assert_eq!(spawn.dir, run_directory, "resume reuses the private work directory");
    assert!(spawn.args.windows(2).any(|pair| pair[0].as_ref() == b"--resume" && pair[1].as_ref() == session::uuid(id)));
    assert!(!spawn.args.iter().any(|argument| argument.as_ref() == b"--session-id"));
    backend.from_io(
        &env(1),
        BelowEvent::Io(io::Event::Spawned {
            owner: backend.token(Owner::Program),
            child: backend.token(Owner::Program),
            pipes: Box::new([Token::new(51), Token::new(52), Token::new(53)]),
        }),
        &mut up,
        &mut below,
    );
    backend.from_io(
        &env(1),
        BelowEvent::Io(io::Event::Output {
            owner: Token::new(51),
            up: skein_lib::stream::OutputUp::Settled {
                right: Token::new(1),
                outcome: skein_lib::stream::OutputOutcome::Granted,
            },
        }),
        &mut up,
        &mut below,
    );
    let sent = below
        .iter()
        .find_map(|effect| {
            if let Below::Io(io::Request::Output { stream, down: skein_lib::stream::OutputDown::Send { bytes, .. } }) =
                effect
            {
                assert_eq!(*stream, Token::new(51));
                Some(bytes)
            } else {
                None
            }
        })
        .expect("published input");
    let value: serde_json::Value = serde_json::from_slice(sent).expect("one user message");
    assert_eq!(value["message"]["content"], "result of wait-id: wait result\nnew instruction\n");
    assert!(backend.outgoing.is_none());

    let until = backend.startup.startup_deadline().expect("startup deadline");
    backend.from_io(
        &env(2),
        BelowEvent::Io(io::Event::Stream {
            owner: Token::new(52),
            up: skein_lib::stream::Up::Bytes(b"{\"type\":\"system\",\"subtype\":\"status\"}\n".as_slice().into()),
        }),
        &mut up,
        &mut below,
    );
    assert!(up.is_empty(), "the notice must not fail the retry: {:?}", up.pop());
    assert_eq!(backend.startup.phase(), State::Starting);
    assert_eq!(backend.startup.startup_deadline(), Some(until));
    backend.from_io(
        &env(2),
        BelowEvent::Io(io::Event::Stream {
            owner: Token::new(52),
            up: skein_lib::stream::Up::Bytes(skein_lib::bytes::concat(&[RESUME_INIT, b"\n"])),
        }),
        &mut up,
        &mut below,
    );
    assert!(up.is_empty());
    assert_eq!(backend.startup.phase(), State::Running);
    assert_eq!(backend.startup.startup_deadline(), None);
}

#[test]
fn the_tool_timeout_is_the_run_s_time() {
    let mut backend = launchable();
    backend.run_time(Duration::from_secs(3));
    let spawn = backend.launch_spec().expect("spawn");
    assert_eq!(spawn.env.iter().filter(|entry| entry.starts_with(b"MCP_TOOL_TIMEOUT=")).count(), 1);
    assert!(spawn.env.iter().any(|entry| entry.as_ref() == b"MCP_TOOL_TIMEOUT=3000"));
}

fn first_request(backend: &Backend) -> FromDomain {
    let mut request = request(backend);
    let FromDomain::Complete { prompt, .. } = &mut request else { panic!("complete") };
    prompt.messages = Box::new([llm::Message {
        role: llm::Role::User,
        content: Box::new([llm::Block::Text { text: b"first task".as_slice().into(), replay: None }]),
    }]);
    request
}

#[test]
fn a_first_call_retry_resumes_the_recorded_session() {
    for init_first in [false, true] {
        let mut backend = launchable();
        let request = first_request(&backend);
        let FromDomain::Complete { prompt, .. } = &request else { panic!("complete") };
        let session::Opening::New { id } = session::opening(prompt, None, None) else { panic!("new") };
        fixtures::retain_request(request, &mut backend);
        fixtures::new_window(id, &mut backend);
        fixtures::fresh_window(&mut backend);
        fixtures::claim_completion(COMPLETION, &mut backend);
        fixtures::preparing(&mut backend);
        fixtures::attach_process(Some(backend.token(Owner::Program)), &mut backend);
        fixtures::attach_pipes(Pipes::from_spawn(&[Token::new(31), Token::new(32), Token::new(33)]), &mut backend);
        backend.launch_spec().expect("new spawn");
        let mut up = Queue::with_capacity(32);
        let mut below = Queue::with_capacity(64);
        let init = br#"{"type":"system","subtype":"init","mcp_servers":[{"name":"smith","status":"connected"}],"tools":["mcp__smith__permission_prompt"]}"#;
        if init_first {
            backend.line(&env(0), init, &mut up, &mut below);
        }
        assert_eq!(backend.startup.recorded(), None);
        backend.from_io(
            &env(0),
            BelowEvent::Io(io::Event::Output {
                owner: Token::new(31),
                up: skein_lib::stream::OutputUp::Settled {
                    right: Token::new(1),
                    outcome: skein_lib::stream::OutputOutcome::Granted,
                },
            }),
            &mut up,
            &mut below,
        );
        if !init_first {
            assert_eq!(backend.startup.recorded(), None, "input alone does not record the ID");
            backend.line(&env(0), init, &mut up, &mut below);
        }
        assert_eq!(backend.startup.recorded(), Some(id));
        backend.fire(&env(1), &mut up, &mut below);
        let Some(ToDomain::Failed { failure, .. }) = up.pop() else { panic!("head timeout") };
        assert_eq!(failure, llm::Failure::TimedOut { phase: llm::CompletionPhase::Head });
        let retry = first_request(&backend);
        backend.from_domain(&env(1), retry, &mut up, &mut below);
        assert!(backend.startup.switching());
        for owner in [backend.token(Owner::Program), Token::new(31), Token::new(32), Token::new(33)] {
            backend.from_io(&env(1), BelowEvent::Io(io::Event::Closed { owner }), &mut up, &mut below);
        }
        assert!(backend.startup.resuming());
        let spawn = backend.launch_spec().expect("retry spawn");
        assert!(
            spawn.args.windows(2).any(|pair| pair[0].as_ref() == b"--resume" && pair[1].as_ref() == session::uuid(id))
        );
        assert!(!spawn.args.iter().any(|argument| argument.as_ref() == b"--session-id"));
        let sent: serde_json::Value = serde_json::from_slice(backend.outgoing.as_ref().expect("tail")).expect("input");
        assert_eq!(sent["message"]["content"], "first task\n");
    }
}

#[test]
fn a_wrapped_missing_prefix_stays_a_program_error() {
    let mut backend = launchable();
    fixtures::preparing(&mut backend);
    fixtures::exited_process(Some(1), &mut backend);
    let prefix = b"No conversation found with session ID";
    backend.stderr = Tail::with_capacity(u32::try_from(prefix.len()).expect("prefix length"));
    fixtures::attach_pipes(Pipes { errors: Some(Token::new(33)), ..backend.process.pipes() }, &mut backend);
    for bytes in [[b'x'; b"No conversation found with session ID".len()].as_slice(), prefix.as_slice()] {
        backend.io_event(
            &env(0),
            io::Event::Stream { owner: Token::new(33), up: skein_lib::stream::Up::Bytes(bytes.into()) },
            &mut Queue::with_capacity(32),
            &mut Queue::with_capacity(64),
        );
    }
    assert_eq!(backend.stderr.to_boxed().as_ref(), prefix);
    assert!(backend.stderr_wrapped);
    assert_eq!(backend.exit_failure(), llm::Failure::Program { exit: Some(1) });
}
