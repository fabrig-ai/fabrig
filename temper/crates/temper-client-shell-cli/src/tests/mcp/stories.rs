use super::{
    CHAT_DONE, CHAT_TASK, Client, Era, Exit, Frame, Value, WAIT_MOST, WAIT_MOST_SECS, WAIT_TASK, chat_call, json,
    me_call, task_wait,
};
use crate::tests::fixtures::{CHAT, LINK, kept_chat, small_store};
use skein_lib::{Writer, base64, bytes};

fn assert_first_chat_once(client: &mut Client, id: u64, exchanges: usize, text: &str) {
    let answer = client.answer(id);
    assert!(!answer.is_error, "{}", answer.text);
    assert_eq!(answer.text, text);
    // Jig replays the first decision for the same wire key on every exchange.
    let keys = client.engine.act_keys();
    assert_eq!(keys.len(), exchanges, "act exchanges: {keys:?}");
    assert!(keys.windows(2).all(|pair| pair[0] == pair[1]), "retry keys: {keys:?}");
    assert_eq!(client.engine.decided_acts(), 1);
    assert_eq!(client.next_line(), None);
    client.end();
}

#[test]
fn a_lost_answer_retries_the_same_durable_chat() {
    let mut client = Client::with_engine(Frame::act_with(small_store(&[])), WAIT_MOST);
    client.engine.retain_chat_answers(CHAT_TASK, false);
    let call = chat_call();
    client.call(Era::Modern, 1, "act", &call);
    client.drop_line();
    client.call(Era::Modern, 2, "act", &call);
    assert_first_chat_once(&mut client, 2, 2, CHAT_DONE); // First send and the client's retry.
}

#[test]
fn a_cancelled_act_retries_the_same_durable_chat() {
    let mut client = Client::with_engine(Frame::act_with(small_store(&[])), WAIT_MOST);
    client.engine.retain_chat_answers(CHAT_TASK, true);
    let call = chat_call();
    client.call(Era::Modern, 1, "act", &call);
    assert_eq!(client.engine.decided_acts(), 1, "the engine has decided before the cancel");
    assert_eq!(client.next_line(), None, "the engine's reply is still withheld");
    client.cancel(1);
    assert_eq!(client.next_line(), None);
    client.call(Era::Modern, 2, "act", &call);
    // First send, replay of the kept request, then the named retry.
    assert_first_chat_once(&mut client, 2, 3, "kept: chat, done: task 41, chat\ndone: task 41, chat\n");
}

#[test]
fn an_act_includes_the_shells_kept_line_before_its_result() {
    let mut shell = Frame::act_with(kept_chat());
    shell.answer_acts();
    shell.sign_in_then_deliver_me();
    assert_eq!(shell.exit(), Some(Exit::Code(0)));
    assert!(shell.stderr().starts_with(b"kept: chat, "));

    let mut client = Client::with_engine(Frame::act_with(kept_chat()), WAIT_MOST);
    client.engine.answer_acts();
    client.call(Era::Modern, 1, "act", &chat_call());
    let answer = client.answer(1);
    assert!(!answer.is_error, "{}", answer.text);
    assert_eq!(answer.text.as_bytes(), [shell.stderr(), shell.stdout()].concat());
    assert_eq!(client.engine.act_keys().len(), 2, "the kept chat and the new chat");
    assert_eq!(client.engine.stderr(), b"");
    client.end();
}

fn wait_record(client: &mut Client, id: u64) -> Value {
    let answer = client.answer(id);
    assert!(!answer.is_error, "{}", answer.text);
    let record = answer.structured.expect("structured wait result");
    assert_eq!(serde_json::from_str::<Value>(&answer.text).expect("JSON text block"), record);
    record
}

#[test]
fn a_timed_out_wait_resumes_from_its_digest() {
    let mut call = task_wait(WAIT_MOST_SECS);
    // MCP does not put ctl's status on the wire. Pin it at the shell's boundary.
    let mut shell = Frame::act(&[b"--call", b"-", b"--json"]);
    shell.call_input = serde_json::to_vec(&call).expect("ctl call").into();
    shell.sign_in_then_deliver_me();
    shell.advance_past(WAIT_MOST);
    assert_eq!(shell.exit(), Some(Exit::Code(3)));
    let shell_record: Value = serde_json::from_slice(shell.stdout()).expect("ctl wait record");

    call["json"] = json!(true);
    let mut client = Client::new(WAIT_MOST);
    client.call(Era::Modern, 1, "read", &call);
    assert_eq!(client.next_line(), None);
    client.advance(WAIT_MOST);
    let first = wait_record(&mut client, 1);
    assert_eq!(first["task"]["chip"]["task"], WAIT_TASK);
    assert_eq!(first["met"], false);
    assert_eq!(first["why"], "timeout");
    let digest = first["task"]["digest"].as_str().expect("digest to resume from");
    assert_eq!(first["task"]["digest"], shell_record["task"]["digest"]);

    let arguments = call["arguments"].as_object_mut().expect("wait arguments");
    arguments.remove("until"); // Ask for the next change relative to the digest, not a fresh change.
    arguments.insert("since".into(), json!(digest));
    // A changed first delivery meets the resumed wait, without a second event.
    client.engine.task_changed = true;
    client.call(Era::Modern, 2, "read", &call);
    let resumed = wait_record(&mut client, 2);
    assert_eq!(resumed["met"], true);
    assert_ne!(resumed["task"]["digest"].as_str().expect("new digest"), digest);
    client.end();
}

#[test]
fn cancel_during_store_sync_drains_the_write_and_unlocks() {
    const STREAM_WRITES: u32 = 1; // Save the stream predecessor before the act's save.
    let mut client = Client::with_engine(Frame::act_with(small_store(&[])), WAIT_MOST);
    client.engine.hold_store_after(STREAM_WRITES);
    client.call(Era::Modern, 1, "act", &chat_call());
    assert!(client.engine.store_in_flight());
    assert_eq!(client.engine.store_count(), STREAM_WRITES);
    assert_eq!(client.engine.locks, 1);
    assert_eq!(client.next_line(), None);

    client.cancel(1);
    assert!(client.engine.store_in_flight());
    assert_eq!(client.engine.released_after, None, "lock stays held until the write drains");
    assert_eq!(client.next_line(), None);
    client.engine.allow_store();
    client.run();
    assert_eq!(client.engine.store_count(), STREAM_WRITES + 1);
    assert_eq!(client.engine.released_after, Some(STREAM_WRITES + 1));
    assert_eq!(client.engine.kept_records(), 2, "stream and unsent act are durable");
    assert_eq!(client.engine.act_keys(), &[] as &[[u8; 16]]);
    client.end();
    assert_eq!(client.engine.stdout(), b"", "the cancelled call got no reply bytes");
}

#[test]
fn the_pin_refuses_after_a_shell_sign_in_as_another_party() {
    const OTHER_PARTY: u64 = 8;
    const CHANGED: &str =
        "temper ctl: DIRECTORY was signed in again since this server started; the person restarts it\n";
    let mut client = Client::new(WAIT_MOST);
    client.run(); // Fix the pin before the shell's sign-in.

    // The shell signs in after sign-out; the party file is still the old one.
    let mut shell = Frame::sign_in(LINK);
    shell.party = client.engine.party;
    shell.me_party = Some(OTHER_PARTY);
    shell.answer_sign_in_then_me();
    shell.store_token_with_address();
    assert_eq!(shell.exit(), Some(Exit::Code(0)), "{}", String::from_utf8_lossy(shell.stderr()));
    assert_eq!(shell.stored(b"address"), Some(client.engine.address));
    assert_eq!(shell.stored(b"party"), Some(b"8\n".as_slice()));
    client.install_shell_party(&shell);

    for (id, read) in [(1, me_call()), (2, json!({"tool": "pending", "arguments": {}}))] {
        client.call(Era::Modern, id, "read", &read);
        let refused = client.answer(id);
        assert!(refused.is_error);
        assert_eq!(refused.text, CHANGED);
        assert_eq!(refused.structured, None);
    }
    assert_eq!(client.engine.requests(), 0);
    assert_eq!(client.engine.first_connect, None);
    assert_eq!(client.engine.stderr(), b"");
    client.end();
}

#[test]
fn no_stdio_byte_contains_the_token_or_answer_credential() {
    const SECRET: &[u8; 40] = b"mcp-fake-private-credential-only-0000000";
    const SERVICE_PARTY: u64 = 9;
    let mut client = Client::with_engine(Frame::act_words_with(CHAT, small_store(&[])), WAIT_MOST);
    client.engine.token = SECRET;
    // A native record can carry a credential even though the act has no place to put it.
    client.engine.answer_with_service_credential(SERVICE_PARTY, SECRET);
    let mut call = chat_call();
    call["json"] = json!(true);
    client.call(Era::Modern, 1, "act", &call);
    let answer = client.answer(1);
    assert!(!answer.is_error, "{}", answer.text);
    assert!(answer.text.contains("\"party\":9"), "the public part of the engine outcome is visible: {}", answer.text);
    assert_eq!(client.engine.act_attempts.len(), 1);
    assert!(client.engine.stream_used_token());
    client.end();
    let size = base64::encoded_len(base64::Alphabet::Url, 40).expect("encoded credential size");
    let mut encoded = Writer::new(usize::try_from(size).expect("credential size fits"));
    base64::encode(base64::Alphabet::Url, SECRET, &mut encoded).expect("encode fixture credential");
    let encoded = encoded.finish();
    for output in [client.engine.stdout(), client.engine.stderr()] {
        assert!(bytes::find(output, SECRET).is_none());
        assert!(bytes::find(output, &encoded).is_none());
    }
}
