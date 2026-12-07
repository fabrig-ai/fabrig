use super::fixtures::{CHAT, Frame, kept_chat, small_store, values::start};
use crate::calls::{Calls, End, Number, Value};
use skein_io::kernel::Exit;
use skein_lib::{Duration, Time};

const ME: &[u8] = br#"{"tool":"me","arguments":{}}"#;
const ACT: &[u8] = br#"{"tool":"chat start","arguments":{"project":"shop","template":"ask-temper","text":"hello","key":"start-chat"}}"#;
const WAIT: &[u8] = br#"{"tool":"task show","arguments":{"task":41,"until":"changed","timeout":1}}"#;
const SEED: u64 = 1;
const WAIT_SPAN: Duration = Duration::from_secs(1);
const STREAM_WRITES: u32 = 1; // For the stream name, before the first act's save.

#[test]
fn a_read_and_an_act_return_the_shells_two_streams() {
    for (input, act) in [(ME, false), (ACT, true)] {
        for json in [false, true] {
            let words: &[&[u8]] = if json { &[b"--call", b"-", b"--json"] } else { &[b"--call", b"-"] };
            let mut shell = Frame::act_words_with(words, kept_chat());
            shell.input = input;
            shell.answer_acts();
            shell.sign_in_then_deliver_me();
            assert_eq!(shell.exit(), Some(Exit::Code(0)));
            assert_ne!(shell.stdout(), b"");
            let kept_prefix: &[u8] = if json { b"{\"operation\":\"chat\"," } else { b"kept: chat, " };
            assert_eq!(shell.stderr().starts_with(kept_prefix), act);
            let expected = Value { status: 0, stdout: shell.stdout().into(), stderr: shell.stderr().into() };

            let mut calls = Calls::new(1, SEED);
            let number = calls.start(start(input, json)).expect("call slot");
            let mut port = Frame::act_with(kept_chat()).value_port(1);
            port.answer_acts();
            let mut ports = vec![(number, port)];
            let ends = Frame::value_story(&mut calls, &mut ports, Time::ZERO);
            assert_eq!(ends, [(number, End::Answer(expected))]);
            assert!(calls.is_empty());
        }
    }
}

fn held_act_beside_wait() -> (Calls, Vec<(Number, Frame)>) {
    let mut calls = Calls::new(2, SEED);
    let wait = calls.start(start(WAIT, false)).expect("wait slot");
    let act = calls.start(start(ACT, false)).expect("act slot");
    let mut acting = Frame::act_words_with(CHAT, small_store(&[])).value_port(2);
    acting.answer_acts();
    acting.hold_store_after(STREAM_WRITES);
    let mut ports = vec![(wait, Frame::act(&[b"task", b"show", b"41"]).value_port(1)), (act, acting)];
    assert_eq!(Frame::value_story(&mut calls, &mut ports, Time::ZERO), []);
    assert!(ports[0].1.stream_live(), "the wait is watching while the act writes");
    assert_eq!(ports[0].1.locks, 0);
    assert!(!ports[0].1.opened(b"store"));
    assert!(ports[1].1.store_in_flight());
    assert_eq!(ports[1].1.store_count(), STREAM_WRITES);
    assert_eq!(ports[1].1.locks, 1);
    assert!(!ports[1].1.act_sent(), "a save precedes its send");
    (calls, ports)
}

#[test]
fn a_wait_and_an_act_end_independently_on_one_host() {
    let (mut calls, mut ports) = held_act_beside_wait();
    let now = Time::ZERO.saturating_add(WAIT_SPAN);
    assert_eq!(calls.next_policy_deadline(), Some(now));
    let mut ends = Frame::value_story(&mut calls, &mut ports, now).into_iter();
    let (number, End::Answer(wait)) = ends.next().expect("wait timed out") else { panic!("expected wait answer") };
    assert_eq!(number, ports[0].0);
    assert_eq!(wait.status, 3);
    assert!(wait.stdout.ends_with(b"not met: timeout\n"));
    assert!(wait.stderr.is_empty());
    assert!(ends.next().is_none());
    assert!(ports[1].1.store_in_flight());
    assert_eq!(ports[1].1.released_after, None);

    ports[1].1.allow_store();
    let expected = Value { status: 0, stdout: b"done: task 41, chat\n".as_slice().into(), stderr: Box::new([]) };
    assert_eq!(Frame::value_story(&mut calls, &mut ports, now), [(ports[1].0, End::Answer(expected))]);
    assert_eq!(ports[1].1.released_after, Some(ports[1].1.store_count()));
    assert_eq!(ports[1].1.kept_records(), 1, "only the stream record remains");
    assert!(calls.is_empty());
}

#[test]
fn cancelling_an_act_drains_its_save_without_sending_or_stopping_a_wait() {
    let (mut calls, mut ports) = held_act_beside_wait();
    let act_requests = ports[1].1.requests();
    calls.cancel(ports[1].0);
    assert_eq!(Frame::value_story(&mut calls, &mut ports, Time::ZERO), []);
    assert_eq!(ports[1].1.released_after, None, "no unlock while the write is in flight");
    assert!(ports[0].1.stream_live());

    ports[0].1.next_task();
    let mut ends = Frame::value_story(&mut calls, &mut ports, Time::ZERO).into_iter();
    let (number, End::Answer(wait)) = ends.next().expect("wait saw the change") else { panic!("expected wait answer") };
    assert_eq!(number, ports[0].0);
    assert_eq!(wait.status, 0);
    assert!(ends.next().is_none());

    ports[1].1.allow_store();
    assert_eq!(Frame::value_story(&mut calls, &mut ports, Time::ZERO), [(ports[1].0, End::Cancelled)]);
    assert_eq!(ports[1].1.requests(), act_requests, "no send after the cut");
    assert_eq!(ports[1].1.released_after, Some(STREAM_WRITES + 1));
    assert_eq!(ports[1].1.kept_records(), 2, "the stream and the act are kept");
    assert!(calls.is_empty());

    let retry = Frame::act_words_with(CHAT, ports[1].1.store_snapshot()).value_port(3);
    let records = retry.initial_records();
    let kept_key = records.iter().find(|r| r.key.as_ref() != jig_client::STREAM_KEY).expect("kept act").key.as_ref();
    let number = calls.start(start(ACT, false)).expect("retry slot");
    let mut port = vec![(number, retry)];
    assert_eq!(Frame::value_story(&mut calls, &mut port, Time::ZERO), []);
    assert_eq!(port[0].1.act_keys().len(), 1);
    assert_eq!(port[0].1.act_keys()[0].as_slice(), kept_key, "the same named call uses the kept key");
    port[0].1.answer_replay();
    let mut ends = Frame::value_story(&mut calls, &mut port, Time::ZERO).into_iter();
    let (_, End::Answer(retried)) = ends.next().expect("retry answered") else { panic!("expected retry answer") };
    assert_eq!(retried.status, 0);
    assert!(ends.next().is_none());
    assert!(calls.is_empty());
}

#[test]
fn cancelling_a_wait_closes_its_stream_and_leaves_an_act_running() {
    let (mut calls, mut ports) = held_act_beside_wait();
    let requests = ports[0].1.requests();
    calls.cancel(ports[0].0);
    assert_eq!(Frame::value_story(&mut calls, &mut ports, Time::ZERO), [(ports[0].0, End::Cancelled)]);
    assert!(!ports[0].1.stream_live());
    assert_eq!(ports[0].1.requests(), requests, "the cancelled wait sends nothing more");
    assert!(ports[1].1.store_in_flight());
    assert_eq!(ports[1].1.released_after, None);

    ports[1].1.allow_store();
    let expected = Value { status: 0, stdout: b"done: task 41, chat\n".as_slice().into(), stderr: Box::new([]) };
    assert_eq!(Frame::value_story(&mut calls, &mut ports, Time::ZERO), [(ports[1].0, End::Answer(expected))]);
    assert!(calls.is_empty());
}

#[test]
fn a_call_needing_an_external_file_is_refused_before_any_io() {
    use temper_client_tools::{
        jig::{call::Source, json},
        limits, table,
    };

    let input = br#"{"tool":"push add","arguments":{"file":"subscription.json"}}"#;
    let mut shell = Frame::act(&[b"--call", b"-"]);
    shell.input = input;
    shell.run();
    assert_eq!(shell.exit(), Some(Exit::Code(1)));
    assert!(!shell.opened(b"directory"));
    assert_eq!(shell.stdout(), b"");
    let line =
        b"temper ctl: usage: temper ctl DIR GROUP VERB [ARGUMENT...]; temper ctl help GROUP VERB prints one tool\n";
    assert_eq!(shell.stderr(), line);
    let expected = || Value { status: 1, stdout: Box::new([]), stderr: line.as_slice().into() };
    assert_eq!(crate::arguments::decode_call(input, Source::Stdin).err(), Some(expected()));

    let call = json::call(table::TOOLS, input, Source::Stdin, &limits::tools()).expect("typed file argument");
    let mut calls = Calls::new(1, SEED);
    let number = calls.start(crate::calls::Start { call, ..start(ME, false) }).expect("call slot");
    assert_eq!(Frame::value_story(&mut calls, &mut [], Time::ZERO), [(number, End::Answer(expected()))]);
    assert!(calls.is_empty());
}
