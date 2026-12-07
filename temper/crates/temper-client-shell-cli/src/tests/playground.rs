//! A playground start whose answer was lost (temper/docs/design/client/ctl/areas-forges.md, 1).
use super::fixtures::Engine;
use skein_io::kernel::Exit;
use skein_lib::Duration;
use temper_client_protocol_wire::v1::PlaygroundState;

// Consume part of the call's allowance before the restart to detect any new allowance.
const BEFORE_RESTART: Duration = Duration::from_secs(10);
const ONE_TICK: Duration = Duration::from_nanos(1);

#[test]
fn playground_start_polls_starting_until_running_after_restart() {
    for (json, expected) in [(false, b"running\n".as_slice()), (true, br#"{"running":{}}"#.as_slice())] {
        let mut f = Engine::starting_playground(json);
        f.restart_playground(Some(PlaygroundState::Starting));
        let first = *f.playground_reads().first().expect("read after the unknown answer");
        assert_eq!(f.playground_reads(), &[first], "wait before polling again");
        assert_eq!(f.exit(), None);
        assert_eq!(f.stdout(), b"");
        f.playground_runs();
        let poll = crate::limits::native().root.domain.client.domain.backoff.first;
        f.advance_past(poll);
        assert_eq!(f.playground_reads(), &[first, first.saturating_add(poll)]);
        let key = *f.act_keys().first().expect("the start was sent");
        assert_eq!(f.act_keys(), &[key, key], "only the kept key was retried");
        assert_eq!(f.exit(), Some(Exit::Code(0)));
        assert_eq!(f.stdout(), expected);
        assert_eq!(f.stderr(), b"");
    }
}

#[test]
fn playground_start_reads_an_already_running_row_after_restart() {
    let mut f = Engine::starting_playground(false);
    f.restart_playground(Some(PlaygroundState::Running));
    assert_eq!(f.exit(), Some(Exit::Code(0)));
    assert_eq!(f.stdout(), b"running\n");
    assert_eq!(f.stderr(), b"");
}

#[test]
fn playground_start_reports_a_reset_after_restart() {
    let mut f = Engine::starting_playground(false);
    f.restart_playground(None);
    assert_eq!(f.exit(), Some(Exit::Code(1)));
    assert_eq!(f.stdout(), b"");
    assert_eq!(f.stderr(), b"temper ctl: the playground was reset\n");
}

#[test]
fn playground_start_keeps_its_original_deadline_after_restart() {
    let mut f = Engine::starting_playground(false);
    f.advance_live(BEFORE_RESTART);
    f.restart_playground(Some(PlaygroundState::Starting));
    let before_deadline = crate::limits::DEADLINE.as_nanos()
        - BEFORE_RESTART.as_nanos()
        - crate::limits::native().root.domain.client.domain.backoff.first.as_nanos()
        - ONE_TICK.as_nanos();
    f.advance_live(Duration::from_nanos(before_deadline));
    assert_eq!(f.exit(), None);
    f.advance_live(ONE_TICK);
    assert_eq!(f.exit(), Some(Exit::Code(1)));
    assert_eq!(f.stdout(), b"");
    assert_eq!(f.stderr(), b"temper ctl: the engine at http://127.0.0.1:4000 did not answer a read within 30 s\n");
}
