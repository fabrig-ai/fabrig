use super::fixtures::{
    CHAT, Frame, TOKEN_BYTES,
    box_call::Bound,
    box_session::{At, Change, LINK_SECRET, ME, Script},
    kept_chat,
    recovery::KEPT_KEY,
};
use crate::{arguments::Class, box_session};
use jig_client_protocol_wire as w;
use skein_io::kernel::Exit;
use skein_lib::{Duration, Time};
use skein_shell::{Host, Turns};
use std::fs;

const PARTY: u64 = 7;
const CALL: &[&[u8]] = &[b"--call", b"-"];
const CHAT_CALL: &[u8] = br#"{"tool":"chat start","arguments":{"project":"shop","template":"ask-temper","text":"hello","key":"start-chat"}}"#;
const EXPORT: &[&[u8]] = &[b"account", b"export", b"7", b"record"];
const READ: &[u8] = b"/jig/v1/read";
const WATCH: &[u8] = b"/jig/v1/watch";
const ACT: &[u8] = b"/jig/v1/request";
const SIGN_OUT: &[u8] = b"/jig/v1/sign-out";

fn run(script: &mut Script<'_>) -> Result<Exit, String> {
    let mut host = script.take_host();
    let exit = box_session::drive_bound_with(script, &mut host);
    assert!(host.is_empty(), "the invocation settled");
    script.frame.host = host;
    for secret in [TOKEN_BYTES, LINK_SECRET.as_slice()] {
        for output in
            [script.frame.stdout(), script.frame.stderr(), exit.as_ref().err().map_or(&[], |why| why.as_bytes())]
        {
            assert!(!output.windows(secret.len()).any(|bytes| bytes == secret), "a diagnostic exposed a credential");
        }
    }
    exit
}

fn has(words: &[u8], part: &str) {
    let words = String::from_utf8_lossy(words);
    assert!(words.contains(part), "{words:?} should say {part:?}");
}

fn never_touched_store(script: &Script<'_>) {
    let frame = &script.frame;
    for name in [b"box-store".as_slice(), b"store", b"address", b"token"] {
        assert!(!frame.opened(name), "opened {name:?}");
    }
    assert_eq!(frame.store_count(), 0);
    assert_eq!(frame.act_keys(), &[] as &[[u8; 16]]);
}

#[test]
fn a_bound_act_cannot_prepare_output_or_replay_before_the_matching_owner() {
    for (party, role, tool, why) in [
        (PARTY + 1, Some(w::HeldRole::Owner), CALL, "different party"),
        (PARTY, Some(w::HeldRole::Maintainer), CHAT, "person with deployment owner access"),
        (PARTY, None, EXPORT, "person with deployment owner access"),
    ] {
        let (bound, _publication) = Bound::live(party);
        let kept = kept_chat();
        bound.keep_requests(&kept);
        let mut script = bound.replay(tool);
        script.frame.input = CHAT_CALL;
        script.owner(w::PartyKind::Person, role);
        assert_eq!(run(&mut script), Ok(Exit::Code(1)));
        assert_eq!(script.routes(), &[ME]);
        has(script.frame.stderr(), why);
        never_touched_store(&script);
        assert_eq!(script.frame.file_mutations, 0, "even act output preparation waits for proof");
        assert_eq!(fs::read(bound.path.join("box-store")).unwrap(), kept.as_ref());
    }
}

#[test]
fn a_checked_call_replays_then_dispatches_once_in_the_bound_store() {
    let (bound, _publication) = Bound::live(PARTY);
    bound.keep_requests(&kept_chat());
    let mut script = bound.replay(CALL);
    script.frame.input = CHAT_CALL;
    assert_eq!(run(&mut script), Ok(Exit::Code(0)));
    assert_eq!(script.routes(), &[ME, ME, ACT, ACT]);
    let keys = script.frame.act_keys();
    assert_eq!(keys.len(), 2);
    assert_eq!(keys[0], KEPT_KEY);
    assert_ne!(keys[1], KEPT_KEY);
    assert!(script.frame.opened(b"box-store"));
    assert!(script.frame.stored(b"box-store").is_some());
    assert!(!script.frame.opened(b"store") && !script.frame.opened(b"token"));
    assert!(script.frame.stored(b"token").is_none());
    assert_eq!(script.frame.token_reads, 0);
    let _next_call_lock = bound.lock();
}

#[test]
fn a_definite_signed_out_probe_requests_setup_without_minting_or_clearing() {
    let (bound, _publication) = Bound::live(PARTY);
    let mut script = bound.replay(CHAT);
    script.frame.refuse_token = true;
    assert_eq!(run(&mut script), Ok(Exit::Code(1)));
    assert_eq!(script.routes(), &[ME]);
    has(script.frame.stderr(), "rerun temper box connect PROGRAM");
    never_touched_store(&script);
    assert!(bound.authorization().bearer.is_some(), "normal calls never discard or renew authorization");
}

#[test]
fn the_decoded_act_class_takes_the_writer_lock_before_probing() {
    let (bound, _publication) = Bound::live(PARTY);
    let _other_writer = bound.lock();
    let mut script = bound.replay(CALL);
    script.frame.input = CHAT_CALL;
    assert_eq!(run(&mut script), Ok(Exit::Code(1)));
    has(script.frame.stderr(), "busy with another call");
    assert_eq!(script.connections, 0);
    never_touched_store(&script);
}

#[test]
fn a_bound_read_from_a_call_file_uses_no_kept_store() {
    let (bound, _publication) = Bound::live(PARTY);
    bound.keep_requests(&kept_chat());
    let _other_writer = bound.lock();
    let mut script = bound.script_for(&[b"--call", b"call.json", b"--json"]);
    script.frame.link = br#"{"tool":"task show","arguments":{"task":41}}"#;
    assert_eq!(run(&mut script), Ok(Exit::Code(0)));
    assert_eq!(script.routes(), &[ME, ME, READ, READ]);
    assert!(script.frame.input_reads > 0);
    assert_ne!(script.frame.stdout(), b"");
    never_touched_store(&script);
}

#[test]
fn a_bound_wait_ends_on_withdrawal_even_without_another_socket_send() {
    let (bound, _publication) = Bound::live(PARTY);
    let mut script = bound.script_for(CALL);
    script.frame.input = br#"{"tool":"task show","arguments":{"task":41,"until":"changed"}}"#;
    script.change_at(At::WatchSent, Change::Replace(&bound.files));
    let error = run(&mut script).unwrap_err();
    assert!(error.contains("publication is no longer live"));
    assert_eq!(script.routes(), &[ME, ME, WATCH]);
    assert!(
        script.now().now < Time::ZERO.saturating_add(Duration::from_secs(1)),
        "the idle guard does not wait for a watch timeout"
    );
    assert_eq!(script.frame.stdout(), b"");
    never_touched_store(&script);
}

#[test]
fn lease_replacement_blocks_the_connected_read_and_replay_transports() {
    for (tool, connects, prior_sends) in [(&[b"me".as_slice()][..], 2, 1), (CHAT, 3, 2)] {
        let (bound, _publication) = Bound::live(PARTY);
        bound.keep_requests(&kept_chat());
        let mut script = bound.replay(tool);
        script.change_at(At::Connect(connects), Change::Replace(&bound.files));
        let error = run(&mut script).unwrap_err();
        assert!(error.contains("publication is no longer live"));
        assert_eq!((script.connections, script.sends), (connects, prior_sends));
        assert_eq!(script.routes(), vec![ME; prior_sends as usize]);
        assert_eq!(script.frame.act_keys(), &[] as &[[u8; 16]]);
        if let Some(bytes) = script.frame.stored(b"box-store") {
            let records = jig_client_shell_native::store_records(bytes).expect("valid kept store");
            // Replay may keep a new stream predecessor after admission. The
            // original request must not be erased without a real act answer.
            assert!(records.iter().any(|record| record.key.as_ref() == KEPT_KEY), "the unanswered act remains kept");
        }
        let _next_call_lock = bound.lock();
    }
}

#[test]
fn a_new_call_follows_a_successor_only_for_the_same_deployment() {
    let (bound, initial) = Bound::live(PARTY);
    let same_box = bound.files.publish();
    drop(initial);
    let mut script = bound.script_for(&[b"me"]);
    assert_eq!(run(&mut script), Ok(Exit::Code(0)));
    assert_eq!(script.routes(), &[ME, ME]);
    let _new_box = bound.files.publish_id([4; 16]);
    drop(same_box);
    let mut script = bound.script_for(&[b"me"]);
    assert_eq!(run(&mut script), Ok(Exit::Code(1)));
    assert_eq!((script.connections, script.sends), (0, 0));
    has(script.frame.stderr(), "does not match this ctl directory's deployment");
}

#[test]
fn sign_out_keeps_the_party_and_never_opens_recovery() {
    let (bound, _publication) = Bound::live(PARTY);
    bound.keep_requests(&kept_chat());
    let mut script = bound.script_for(&[b"sign-out"]);
    script.frame.quiet.push(SIGN_OUT);
    assert_eq!(run(&mut script), Ok(Exit::Code(1)));
    assert!(bound.authorization().bearer.is_some(), "lost answer preserves the saved bearer");
    let mut script = bound.script_for(&[b"sign-out"]);
    assert_eq!(run(&mut script), Ok(Exit::Code(0)));
    assert_eq!(script.routes(), &[ME, ME, SIGN_OUT]);
    never_touched_store(&script);
    let authorization = bound.authorization();
    assert_eq!(authorization.party, PARTY);
    assert!(authorization.bearer.is_none());
}

#[test]
fn pending_needs_neither_a_live_publication_nor_authorization() {
    let (bound, publication) = Bound::live(PARTY);
    drop(publication);
    bound.keep_requests(&kept_chat());
    fs::remove_file(bound.path.join("box-authorization")).unwrap();
    let _other_writer = bound.lock();
    let mut script = bound.script_for(&[b"pending", b"--json"]);
    assert_eq!(run(&mut script), Ok(Exit::Code(0)));
    assert_eq!(script.connections, 0);
    has(script.frame.stdout(), "chat");
    assert_eq!(script.frame.file_mutations, 0);
}

#[test]
fn refusing_bound_forms_precedes_manual_files_or_the_mcp_loop() {
    let (bound, _publication) = Bound::live(PARTY);
    for (class, why) in [(Class::SignIn, "manual sign-in"), (Class::Link, "asked links"), (Class::Mcp, "stdio MCP")] {
        let error = bound.classify(Some(class)).err().expect("not a manual directory");
        assert!(error.contains(why), "{error}");
    }
}

#[test]
fn a_refused_call_file_does_not_open_even_a_mixed_directory() {
    let (bound, _publication) = Bound::live(PARTY);
    fs::write(bound.path.join("address"), b"http://127.0.0.1:4000\n").unwrap();
    let mut script = bound.script_for(CALL);
    script.frame.input = br#"{"tool":"account export","arguments":{"account":7,"file":"record"}}"#;
    assert_eq!(run(&mut script), Ok(Exit::Code(1)));
    assert!(!String::from_utf8_lossy(script.frame.stderr()).contains("legacy ctl files"));
    assert_eq!(script.connections, 0);
    let mut script = bound.script_for(CALL);
    script.frame.input = br#"{"tool":"me","arguments":{}}"#;
    assert_eq!(run(&mut script), Ok(Exit::Code(1)));
    has(script.frame.stderr(), "legacy ctl files");
    assert_eq!(script.connections, 0);
}

#[test]
fn a_manual_call_file_still_uses_its_legacy_directory() {
    let manual = tempfile::tempdir().unwrap();
    let mut frame = Frame::act(CALL);
    frame.input = br#"{"tool":"me","arguments":{}}"#;
    frame.host.classify_after_decode(manual.path(), None);
    let mut script = Script::new(frame);
    assert_eq!(run(&mut script), Ok(Exit::Code(0)));
    assert_eq!(script.routes(), &[ME]);
    assert!(script.frame.opened(b"address") && script.frame.opened(b"token"));
    assert!(!script.frame.opened(b"box-store"));
}

#[test]
fn mixed_and_missing_bindings_are_not_manual_even_for_offline_or_mcp() {
    let (bound, _publication) = Bound::live(PARTY);
    for missing in [false, true] {
        let why = if missing {
            fs::remove_file(bound.path.join("box-binding")).unwrap();
            "no valid binding"
        } else {
            fs::write(bound.path.join("address"), b"http://127.0.0.1:4000\n").unwrap();
            "legacy ctl files"
        };
        for class in [None, Some(Class::Pending), Some(Class::SettingsUpgrade), Some(Class::Mcp)] {
            let error = bound.classify(class).err().expect("broken binding cannot fall back to manual");
            assert!(error.contains(why), "{error}");
        }
    }
}
