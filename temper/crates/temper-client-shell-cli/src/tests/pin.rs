use super::fixtures::{
    Frame,
    values::{location, start},
};
use crate::calls::{Calls, End, Pin, Value};
use skein_io::kernel::Error;
use skein_lib::{Duration, Time};

const ME: &[u8] = br#"{"tool":"me","arguments":{}}"#;
const ACT: &[u8] = br#"{"tool":"task message","arguments":{"task":41,"text":"hello","key":"message"}}"#;
const CHECKPOINT: &[u8] = br#"{"tool":"deployment checkpoint","arguments":{"key":"checkpoint"}}"#;
const CHANGED: &[u8] = b"temper ctl: DIRECTORY was signed in again since this server started; the person restarts it\n";
const NO_PARTY: &[u8] = b"temper ctl: DIRECTORY names no party; sign it in again to serve it over MCP\n";
const SIGNED_OUT: &[u8] = b"temper ctl: DIRECTORY is not signed in\n";
const MOST: Duration = Duration::from_secs(240);
const SEED: u64 = 1;

type Case = (fn(&mut Frame), &'static [u8]);

fn fixture() -> Frame {
    let mut frame = Frame::act(&[b"me"]).value_port(1);
    frame.party = Some(b"7\n");
    frame
}

fn check(calls: &mut Calls, frame: Frame) -> (Frame, Result<Pin, Value>) {
    let number = calls.check(location()).expect("check slot");
    let mut ports = vec![(number, frame)];
    let mut ends = Frame::value_story(calls, &mut ports, Time::ZERO).into_iter();
    let (ended, End::Checked(result)) = ends.next().expect("checked DIRECTORY") else { panic!("expected a check") };
    assert_eq!(number, ended);
    assert!(ends.next().is_none() && calls.is_empty());
    let (_, frame) = ports.pop().expect("check port");
    assert_eq!(frame.requests(), 0);
    assert_eq!(frame.first_connect, None);
    assert_eq!(frame.locks, 0);
    assert!(!frame.opened(b"store"));
    (frame, result)
}

fn failure(line: &[u8]) -> Value {
    Value { status: 1, stdout: Box::new([]), stderr: line.into() }
}

#[test]
fn directory_check_returns_the_pin_and_the_startup_refusals() {
    let mut calls = Calls::new(1, SEED);
    let frame = fixture();
    let pin = Pin { address: frame.address.strip_suffix(b"\n").expect("address line").into(), party: 7 };
    let (frame, result) = check(&mut calls, frame);
    assert_eq!(result, Ok(pin));
    assert!(frame.party_reads > 0);
    assert_eq!(frame.token_reads, 1);

    let cases: &[Case] = &[
        (|f| f.absent = true, b"temper ctl: DIRECTORY does not exist\n"),
        (|f| f.refused = true, b"temper ctl: DIRECTORY is not private: Mode(63)\n"),
        (|f| f.address = b"http://192.0.2.1:4000\n", b"temper ctl: the engine's address must be on loopback\n"),
        (|f| f.address_error = Some(Error::NotFound), SIGNED_OUT),
        (
            |f| f.address_error = Some(Error::Permission),
            b"temper ctl: DIRECTORY could not be read: address: Permission\n",
        ),
        (|f| f.token_error = Some(Error::NotFound), SIGNED_OUT),
        (|f| f.token_error = Some(Error::Permission), b"temper ctl: DIRECTORY could not be read: token: Permission\n"),
        (|f| f.token = b"", SIGNED_OUT),
        (|f| f.party = None, NO_PARTY),
        (|f| f.party = Some(b"not a party\n"), NO_PARTY),
        (|f| f.party_error = Some(Error::Permission), NO_PARTY),
    ];
    for (edit, line) in cases {
        let mut frame = fixture();
        edit(&mut frame);
        assert_eq!(check(&mut calls, frame).1, Err(failure(line)));
    }
}

#[test]
fn a_pinned_read_and_act_refuse_a_different_sign_in_before_sending() {
    let cases: &[Case] = &[
        (|f| f.address = b"http://127.0.0.1:4101\n", CHANGED),
        (|f| f.address = b"http://192.0.2.1:4000\n", CHANGED),
        (|f| f.party = Some(b"8\n"), CHANGED),
        (|f| f.party = None, CHANGED),
        (|f| f.token = b"", SIGNED_OUT),
        (
            |f| {
                f.party = None;
                f.token = b"";
            },
            SIGNED_OUT,
        ),
    ];
    for input in [ME, ACT] {
        for (edit, line) in cases {
            let mut calls = Calls::new(1, SEED);
            let (mut frame, pin) = check(&mut calls, fixture());
            edit(&mut frame);
            let number = calls
                .start(crate::calls::Start { pin: Some(pin.expect("pin")), ..start(input, false) })
                .expect("call slot");
            let mut ports = vec![(number, frame)];
            let ends = Frame::value_story(&mut calls, &mut ports, Time::ZERO);
            assert_eq!(ends, [(number, End::Answer(failure(line)))]);
            let (_, frame) = &ports[0];
            assert_eq!(frame.requests(), 0, "no request before the pin is checked");
            assert_eq!(frame.first_connect, None);
            assert!(!frame.opened(b"store"));
        }
    }
}

#[test]
fn a_pinned_read_uses_a_renewed_token_for_the_same_party() {
    let mut calls = Calls::new(1, SEED);
    let (mut frame, pin) = check(&mut calls, fixture());
    let check_reads = frame.party_reads;
    frame.token = &[b'n'; 40];
    let number =
        calls.start(crate::calls::Start { pin: Some(pin.expect("pin")), ..start(ME, false) }).expect("call slot");
    let mut ports = vec![(number, frame)];
    let mut ends = Frame::value_story(&mut calls, &mut ports, Time::ZERO).into_iter();
    let (ended, End::Answer(value)) = ends.next().expect("read answer") else { panic!("expected an answer") };
    assert_eq!(ended, number);
    assert_eq!(value.status, 0);
    assert!(ports[0].1.party_reads > check_reads);
    assert!(ports[0].1.stream_used_token());
    assert!(ends.next().is_none() && calls.is_empty());
}

#[test]
fn a_watch_wait_uses_the_smaller_of_its_timeout_and_the_most() {
    let cases: &[(&[u8], Duration)] = &[
        (br#"{"tool":"task show","arguments":{"task":41,"until":"changed","timeout":600}}"#, MOST),
        (br#"{"tool":"task show","arguments":{"task":41,"until":"changed"}}"#, MOST),
        (br#"{"tool":"task show","arguments":{"task":41,"until":"changed","timeout":1}}"#, Duration::from_secs(1)),
    ];
    for (input, span) in cases {
        let mut calls = Calls::new(1, SEED);
        let number =
            calls.start(crate::calls::Start { wait_most: Some(MOST), ..start(input, false) }).expect("call slot");
        let mut frame = fixture();
        frame.heartbeat = MOST; // No missed heartbeat before the wait's own deadline.
        let mut ports = vec![(number, frame)];
        assert_eq!(Frame::value_story(&mut calls, &mut ports, Time::ZERO), []);
        let end = Time::ZERO.saturating_add(*span);
        assert_eq!(calls.next_policy_deadline(), Some(end));
        let mut ends = Frame::value_story(&mut calls, &mut ports, end).into_iter();
        let (ended, End::Answer(value)) = ends.next().expect("timed-out wait") else { panic!("expected an answer") };
        assert_eq!(ended, number);
        assert_eq!(value.status, 3);
        assert!(value.stdout.ends_with(b"not met: timeout\n"));
        assert!(value.stderr.is_empty());
        assert!(ends.next().is_none() && calls.is_empty());
    }
}

#[test]
fn a_checkpoint_uses_the_cut_wait_in_the_timeout_it_prints() {
    let mut calls = Calls::new(1, SEED);
    let number =
        calls.start(crate::calls::Start { wait_most: Some(MOST), ..start(CHECKPOINT, false) }).expect("call slot");
    let mut frame = fixture();
    frame.heartbeat = MOST;
    frame.me_retention = Some(Duration::from_secs(3600));
    let mut ports = vec![(number, frame)];
    assert_eq!(Frame::value_story(&mut calls, &mut ports, Time::ZERO), []);
    assert!(ports[0].1.act_sent(), "the unanswered checkpoint was sent");
    let expected = Value {
        status: 3,
        stdout: Box::new([]),
        stderr: b"temper ctl: no answer within 240s; the checkpoint goes on in the engine\n".as_slice().into(),
    };
    let end = Time::ZERO.saturating_add(MOST);
    assert_eq!(Frame::value_story(&mut calls, &mut ports, end), [(number, End::Answer(expected))]);
    assert!(calls.is_empty());
}
