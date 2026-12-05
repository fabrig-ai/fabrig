//! Open stream boundaries (protocol/programs-claude-code.md 1.9).
#![expect(clippy::disallowed_methods, reason = "ordinary Rust step harness, programming-model.md 10.2")]
use super::*;
use crate::backend::fixtures::COMPLETION;
use fixtures::{active as running, env, request};

fn running_with_queues() -> (Backend, Queue<ToDomain>, Queue<Below>) {
    (running(), Queue::with_capacity(32), Queue::with_capacity(64))
}

fn assistant(backend: &mut Backend, up: &mut Queue<ToDomain>, below: &mut Queue<Below>) {
    backend.line(&env(0), br#"{"type":"assistant","message":{"id":"reply","content":[{"type":"text","text":"Hello."}],"usage":{"input_tokens":10,"output_tokens":5}}}"#, up, below);
}

fn reply(backend: &mut Backend, up: &mut Queue<ToDomain>, below: &mut Queue<Below>) {
    assistant(backend, up, below);
    result(backend, up, below);
}

fn result(backend: &mut Backend, up: &mut Queue<ToDomain>, below: &mut Queue<Below>) {
    backend.line(&env(0), br#"{"type":"result","is_error":false}"#, up, below);
}

fn interrupt_sent(below: &Queue<Below>) -> bool {
    below
        .iter()
        .filter_map(|effect| {
            if let Below::Io(io::Request::Output { down: skein_lib::stream::OutputDown::Room { right, .. }, .. }) =
                effect
            {
                Some(*right)
            } else {
                None
            }
        })
        .any(|right| right == Token::new(2))
}

fn user(text: &[u8]) -> llm::Message {
    llm::Message { role: llm::Role::User, content: Box::new([llm::Block::Text { text: text.into(), replay: None }]) }
}

fn completed(up: &Queue<ToDomain>) -> &llm::Completion {
    up.iter()
        .find_map(|event| if let ToDomain::Completed { completion, .. } = event { Some(completion) } else { None })
        .expect("completion")
}

#[test]
fn an_open_result_completes_text_and_keeps_input_open() {
    let (mut backend, mut up, mut below) = running_with_queues();
    reply(&mut backend, &mut up, &mut below);
    let completion = completed(&up);
    assert_eq!(completion.stop, llm::Stop::EndTurn);
    let llm::Said::Text { text, .. } = &completion.content[0] else { panic!("text reply") };
    assert_eq!(text.as_ref(), b"Hello.");
    assert_eq!(backend.process.pipes().input, Some(Token::new(31)));
    assert_eq!(
        below
            .iter()
            .filter_map(|effect| {
                if let Below::Io(io::Request::Close { entity }) = effect { Some(entity) } else { None }
            })
            .count(),
        0
    );
    assert_eq!(backend.startup.phase(), State::Running);
}

#[test]
fn a_listening_message_writes_one_new_user_line() {
    let (mut backend, mut up, mut below) = running_with_queues();
    reply(&mut backend, &mut up, &mut below);
    let mut next = request(&backend);
    let FromDomain::Complete { prompt, .. } = &mut next else { panic!("complete") };
    prompt.messages = Box::new([
        user(b"old input"),
        llm::Message { role: llm::Role::Assistant, content: Box::default() },
        user(b"new host message"),
    ]);
    backend.resume(&env(0), Complete::from_request(next), &mut up, &mut below);
    let line = backend.outgoing.as_ref().expect("new user line");
    let message: serde_json::Value = serde_json::from_slice(line).expect("stream JSON");
    assert_eq!(message["message"]["content"], "new host message\n");
    assert_eq!(line.iter().position(|byte| *byte == b'\n'), line.len().checked_sub(1));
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
    let written: Box<[_]> = below
        .iter()
        .filter_map(|effect| {
            if let Below::Io(io::Request::Output { down: skein_lib::stream::OutputDown::Send { bytes, .. }, .. }) =
                effect
            {
                Some(bytes)
            } else {
                None
            }
        })
        .collect();
    assert_eq!(written.len(), 1);
    let message: serde_json::Value = serde_json::from_slice(written[0]).expect("written user line");
    assert_eq!(message["message"]["content"], "new host message\n");
}

#[test]
fn an_interrupted_open_turn_yields_without_failure() {
    let (mut backend, mut up, mut below) = running_with_queues();
    backend.yield_for_wind_down(&env(0), &mut up, &mut below);
    backend.line(&env(0), br#"{"type":"result","is_error":true,"subtype":"error_during_execution","terminal_reason":"aborted_streaming"}"#, &mut up, &mut below);
    assert_eq!(completed(&up).stop, llm::Stop::EndTurn);
    assert!(completed(&up).content.is_empty());
    assert!(backend.pending_failure.is_none());
    assert_eq!(backend.startup.phase(), State::Running);
    assert!(interrupt_sent(&below));
}

#[test]
fn an_open_final_request_enters_the_wind_down() {
    let mut backend = running();
    backend.turns.result = true;
    let mut next = request(&backend);
    let FromDomain::Complete { prompt, .. } = &mut next else { panic!("complete") };
    prompt.choice = llm::ToolChoice::None;
    prompt.messages = Box::new([user(b"Reply now with what you have")]);
    backend.resume(&env(0), Complete::from_request(next), &mut Queue::with_capacity(32), &mut Queue::with_capacity(64));
    assert_eq!(backend.stopping.intent(), stopping::Intent::Finishing);
    assert_eq!(backend.startup.phase(), State::Running);
    let line: serde_json::Value =
        serde_json::from_slice(backend.outgoing.as_ref().expect("finishing input")).expect("user line");
    assert_eq!(line["message"]["content"], "Reply now with what you have\n");
}

#[test]
fn an_open_launch_has_no_result_schema() {
    let arguments =
        start::arguments(b"fake", None, None, b"instructions", b"mcp", b"", 8, b"session", b"", false, false)
            .expect("argv");
    assert!(!arguments.iter().any(|argument| argument.as_ref() == b"--json-schema"));
}

#[test]
fn a_host_message_uses_input_room_not_tool_reply_room() {
    let mut backend = running();
    backend.settings.translation.rendered_result = 4;
    let mut up = Queue::with_capacity(32);
    let mut below = Queue::with_capacity(64);
    reply(&mut backend, &mut up, &mut below);
    let mut next = request(&backend);
    let FromDomain::Complete { prompt, .. } = &mut next else { panic!("complete") };
    prompt.messages = Box::new([user(b"a longer host message")]);
    backend.resume(&env(0), Complete::from_request(next), &mut up, &mut below);
    let line: serde_json::Value =
        serde_json::from_slice(backend.outgoing.as_ref().expect("host input fits")).expect("user line");
    assert_eq!(line["message"]["content"], "a longer host message\n");
}

#[test]
fn a_yield_interrupts_and_returns_the_held_completion() {
    let (mut backend, mut up, mut below) = running_with_queues();
    assistant(&mut backend, &mut up, &mut below);
    backend.from_domain(&env(0), FromDomain::Yield { owner: COMPLETION }, &mut up, &mut below);
    assert!(interrupt_sent(&below));
    result(&mut backend, &mut up, &mut below);
    let completions: Box<[_]> = up
        .iter()
        .filter_map(|event| match event {
            ToDomain::Completed { owner, completion } => Some((*owner, completion)),
            ToDomain::BuiltinResult { .. }
            | ToDomain::ProgramBackgroundEnded { .. }
            | ToDomain::ReadVersion { .. }
            | ToDomain::Usage { .. }
            | ToDomain::Failed { .. }
            | ToDomain::Cancelled { .. }
            | ToDomain::Text { .. } => None,
        })
        .collect();
    assert_eq!(completions.len(), 1);
    assert_eq!(completions[0].0, COMPLETION);
    let llm::Said::Text { text, .. } = &completions[0].1.content[0] else { panic!("held text") };
    assert_eq!(text.as_ref(), b"Hello.");
}

#[test]
fn a_yield_explains_the_next_finishing_note() {
    let (mut backend, mut up, mut below) = running_with_queues();
    backend.yield_for_wind_down(&env(0), &mut up, &mut below);
    result(&mut backend, &mut up, &mut below);
    while backend.pop_measure().is_some() {}
    let mut next = request(&backend);
    let FromDomain::Complete { prompt, .. } = &mut next else { panic!("complete") };
    prompt.choice = llm::ToolChoice::None;
    prompt.messages = Box::new([user(b"Reply now with what you have")]);
    backend.resume(&env(0), Complete::from_request(next), &mut up, &mut below);
    let note: serde_json::Value =
        serde_json::from_slice(backend.outgoing.as_ref().expect("finishing input")).expect("user line");
    assert_eq!(
        note["message"]["content"],
        "(The agent paused your last turn to send the finishing note.)\nReply now with what you have\n"
    );
}

#[test]
fn a_yield_without_an_outstanding_completion_is_ignored() {
    let (mut backend, mut up, mut below) = running_with_queues();
    fixtures::answered_completion(&mut backend);
    fixtures::clear_completion(&mut backend);
    backend.from_domain(&env(0), FromDomain::Yield { owner: COMPLETION }, &mut up, &mut below);
    assert!(up.is_empty());
    assert!(below.is_empty());
    assert!(!backend.stopping.waiting());
}

#[test]
fn a_yield_during_startup_waits_for_the_running_boundary() {
    let (mut backend, mut up, mut below) = running_with_queues();
    fixtures::preparing(&mut backend);
    backend.from_domain(&env(0), FromDomain::Yield { owner: COMPLETION }, &mut up, &mut below);
    assert!(!interrupt_sent(&below));
    fixtures::initialized(&mut backend);
    backend.fire(&env(0), &mut up, &mut below);
    assert!(interrupt_sent(&below));
    assert!(up.is_empty());
}

fn conversation_request(backend: &Backend, messages: Box<[llm::Message]>) -> FromDomain {
    use smith_domain::run::outcome::{ChangeSpec, TextSpec};
    let mut complete = request(backend);
    let FromDomain::Complete { prompt, outcome, deliver, .. } = &mut complete else { panic!("complete") };
    prompt.served = Box::new([
        llm::Served::Finish,
        llm::Served::Deliver,
        llm::Served::Save,
        llm::Served::Wait,
        llm::Served::InspectAgent,
    ]);
    prompt.messages = messages;
    outcome.report = Some(TextSpec { max: 128, fields: Box::new([]) });
    *deliver = Some(ChangeSpec { fields: Box::new([]), checks_must_pass: true });
    complete
}

#[test]
fn a_conversing_finite_program_keeps_its_contract_across_text_turns() {
    use smith_domain::run::outcome::{Declared, Report};
    let mut launch = fixtures::resumable();
    fixtures::fresh_window(&mut launch);
    fixtures::retain_request(conversation_request(&launch, Box::default()), &mut launch);
    let spawn = launch.launch_spec().expect("Finite launch");
    assert!(spawn.args.iter().any(|argument| argument.as_ref() == b"--json-schema"));
    let served = launch.tools();
    for name in [b"deliver".as_slice(), b"save", b"wait"] {
        assert!(served.iter().any(|tool| tool.name.as_ref() == name), "missing {name:?}");
    }
    let child = served.iter().find(|tool| tool.name.as_ref() == b"sub_agent").expect("child tool");
    assert!(skein_lib::bytes::find(&child.input_schema, br#""enum":["inspect"]"#).is_some());

    for finishes in [false, true] {
        let (mut backend, mut up, mut below) = running_with_queues();
        fixtures::retain_request(conversation_request(&backend, Box::default()), &mut backend);
        reply(&mut backend, &mut up, &mut below);
        assert!(!up.is_empty(), "first completion");
        assert_eq!(completed(&up).stop, llm::Stop::EndTurn);
        while up.pop().is_some() {}
        while backend.pop_measure().is_some() {}
        let next = conversation_request(&backend, Box::new([user(b"a second message")]));
        backend.resume(&env(1), Complete::from_request(next), &mut up, &mut below);
        let line: serde_json::Value =
            serde_json::from_slice(backend.outgoing.as_ref().expect("second turn's input")).expect("user line");
        assert_eq!(line["message"]["content"], "a second message\n");
        settle_input(1, &mut backend, &mut up, &mut below);
        backend.line(&env(1), br#"{"type":"assistant","message":{"id":"second","content":[{"type":"text","text":"Another reply."}],"usage":{"input_tokens":16,"output_tokens":5}}}"#, &mut up, &mut below);
        result(&mut backend, &mut up, &mut below);
        assert!(!up.is_empty(), "second completion");
        let [llm::Said::Text { text, .. }] = completed(&up).content.as_ref() else { panic!("second text reply") };
        assert_eq!(text.as_ref(), b"Another reply.");
        assert_eq!(backend.process.child(), Some(Token::new(30)));
        assert_eq!(backend.process.pipes().input, Some(Token::new(31)));
        assert!(!interrupt_sent(&below));
        if !finishes {
            // The run's waiting interval has passed; close the idle program's input without interrupting.
            backend.close(&env(31), &mut up, &mut below);
            assert!(below.iter().any(|effect| {
                if let Below::Io(io::Request::Close { entity }) = effect { *entity == Token::new(31) } else { false }
            }));
            assert!(!interrupt_sent(&below));
            continue;
        }
        while up.pop().is_some() {}
        while backend.pop_measure().is_some() {}
        let next = conversation_request(&backend, Box::new([user(b"please finish")]));
        backend.resume(&env(2), Complete::from_request(next), &mut up, &mut below);
        settle_input(2, &mut backend, &mut up, &mut below);
        backend.line(&env(2), br#"{"type":"assistant","message":{"id":"final","content":[{"type":"tool_use","id":"s","name":"StructuredOutput","input":{"outcome":{"form":"report","text":"done","fields":{}}}}],"usage":{"input_tokens":18,"output_tokens":5}}}"#, &mut up, &mut below);
        backend.line(&env(2), br#"{"type":"result","subtype":"success","is_error":false,"structured_output":{"outcome":{"form":"report","text":"done","fields":{}}}}"#, &mut up, &mut below);
        assert!(!up.is_empty(), "structured completion");
        let [llm::Said::ToolCall { name, call, .. }] = completed(&up).content.as_ref() else { panic!("finish call") };
        assert_eq!(name.as_ref(), b"finish");
        assert_eq!(
            *call,
            llm::Decoded::Served {
                ask: smith_domain::run::Ask::Finish {
                    outcome: Declared::Report(Report { text: b"done".as_slice().into(), fields: Box::new([]) })
                }
            }
        );
    }
}

fn settle_input(seconds: u64, backend: &mut Backend, up: &mut Queue<ToDomain>, below: &mut Queue<Below>) {
    backend.from_io(
        &env(seconds),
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
}
