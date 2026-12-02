//! The background try on the simulated clock (temper/docs/design/protocol/setup/box.md, 1).
use super::fixtures::{Harness, Opening, RIPGREP, grouped_steps};
use crate::{
    host::{Echo, Ripgrep},
    limits,
    terminal::LinkForm,
};
use alloc::boxed::Box;
use skein_io::kernel::{Done, Exit, Fd, Target, Way};
use skein_lib::{Duration, List, Secret, Time, Wall, bytes};
use skein_sim::{Event, Summary};

const GROUP_STARTED: &[u8] = b"step 3 prepare\nstep 3 run\nstarted 3\n";
const VERSION: &[u8] = b"16.0.0";
const ARGS: &[&[u8]] = &[b"internal", RIPGREP, b"--data", b"/data"];
const START: &[u8] = b"00:00:00Z Fetching ripgrep 16.0.0";
const FETCHED: &[u8] = b"00:00:07Z Fetched ripgrep 16.0.0";
const END_WALL: Wall = Wall::from_nanos(7_000_000_000);
const FIRST_URL: &[u8] = b"http://local/first";
const LOCAL_URL: &[u8] = b"http://local/local";
const HTTP_NOT_FOUND: &[u8] = b"https://fabrig.ai/temper/ripgrep/16.0.0/rg-16.0.0-linux-amd64.zst: HTTP status 404";
const RETRY_1: Duration = Duration::from_secs(60);
const RETRY_2: Duration = Duration::from_secs(300);
const RETRY_3: Duration = Duration::from_secs(1800);
const JUST_BEFORE: Duration = Duration::from_nanos(1);
const TRY_RUN: Duration = Duration::from_secs(7);
const WELL_AFTER_RETRIES: Duration = Duration::from_secs(3600);
const FETCH_FAILURE: Exit = Exit::Code(1);
const FETCH_KILLED: Exit = Exit::Signal(9);
const FETCH_OK: Exit = Exit::Code(0);
const PIPE_BYTES: u32 = 16_384; // Enough for all the front's startup lines without backpressure.

fn harness(front: bool, echo: Echo, fetch: Option<Ripgrep>) -> Harness {
    Harness::with_terminal(
        grouped_steps(),
        &[],
        true,
        PIPE_BYTES,
        &limits::stock(),
        echo,
        Opening {
            parent: None,
            ripgrep: fetch,
            link_form: LinkForm::Bare,
            log_lines: Box::new([]),
            first_link: front.then_some(crate::host::FirstLink {
                url: bytes::copy_of(FIRST_URL),
                secret: Secret::new(Box::new([0x83; 32])),
                local: Some(Secret::new(Box::new([0x5c; 32]))),
            }),
            front: front.then_some(Secret::new(bytes::copy_of(LOCAL_URL))),
            after_block: Box::new([]),
        },
    )
}

fn arguments(words: &[&[u8]]) -> Box<[Box<[u8]>]> {
    let mut args = List::uncapped();
    for arg in words {
        args.push(bytes::copy_of(arg)).unwrap();
    }
    args.into_boxed()
}

fn fetch() -> Ripgrep {
    Ripgrep { args: arguments(ARGS), version: bytes::copy_of(VERSION) }
}

fn running() -> Harness {
    let mut h = harness(false, Echo::Steps, Some(fetch()));
    h.run_until_idle();
    h
}

fn pending(front: bool, echo: Echo) -> Harness {
    let mut h = harness(front, echo, Some(fetch()));
    h.hold_spawn = Some(bytes::copy_of(RIPGREP));
    h.run_until_idle();
    h
}

fn end_try(h: &mut Harness, stderr: &[u8], exit: Exit) {
    let child = h.child_index(RIPGREP);
    if !stderr.is_empty() {
        h.write_child(child, 2, stderr);
    }
    let pid = h.hosted.get(child).unwrap().pid;
    h.sim.finish_service(pid, exit);
    h.run_until_idle();
}

fn settled(h: &mut Harness) {
    assert_eq!(h.run_to_end(), Exit::Code(0), "stopping the box succeeds independently of ripgrep");
    h.sim.assert_quiescent(h.pid);
    h.sim.assert_no_open_fds(h.pid);
}

fn stop(h: &mut Harness) {
    h.terminate();
    settled(h);
}

fn advance(h: &mut Harness, by: Duration) {
    h.sim.advance_to(h.sim.now().saturating_add(by));
    h.run_until_idle();
}

fn fetch_lines(log: &[u8]) -> Box<[&[u8]]> {
    let mut lines = List::uncapped();
    for line in log.split_inclusive(|byte| *byte == b'\n') {
        if Harness::contains(line, b"ripgrep") {
            lines.push(line.strip_suffix(b"\n").unwrap()).unwrap();
        }
    }
    lines.into_boxed()
}

#[test]
fn the_box_spawns_its_try_with_its_steps_environment() {
    let mut h = running();
    let mut commands = List::uncapped();
    for launch in &h.launches {
        if launch.name.as_ref() == RIPGREP {
            commands.push(launch).unwrap();
        }
    }
    let [launch] = commands.as_slice() else { panic!("one configured try spawns at startup") };
    assert_eq!(launch.program.as_ref(), b"process_fixture");
    assert_eq!(launch.args, arguments(ARGS));
    assert_eq!(launch.environment, arguments(&[b"HOME=/box", b"TOKEN=whole=value"]));
    assert_eq!(
        launch.pipes.as_ref(),
        &[
            skein_io::kernel::Pipe { child: 0, way: Way::Null, parent: None },
            skein_io::kernel::Pipe { child: 1, way: Way::Null, parent: None },
            skein_io::kernel::Pipe { child: 2, way: Way::Out, parent: None },
        ]
    );
    assert_eq!(launch.at, Time::ZERO);
    stop(&mut h);
}

#[test]
fn the_block_serve_and_other_steps_do_not_wait_for_the_try() {
    let mut h = pending(true, Echo::None);
    h.ask(b"start 3\n");
    h.run_until_idle();
    let [_, link, _] = h.front_pipes.unwrap();
    assert_eq!(h.sim.peer_drain(h.pid, link, usize::try_from(PIPE_BYTES).unwrap()).as_slice(), LOCAL_URL);
    assert!(h.held_spawn.is_some(), "the background spawn has not answered");
    assert_eq!(h.reply_bytes().as_ref(), GROUP_STARTED);
    h.release_spawn();
    stop(&mut h);
}

#[test]
fn a_success_is_logged_and_ends_the_tries() {
    for (version, lines) in [
        (VERSION, [START, FETCHED]),
        (b"16.1.0".as_slice(), [b"00:00:00Z Fetching ripgrep 16.1.0".as_slice(), b"00:00:07Z Fetched ripgrep 16.1.0"]),
    ] {
        let fetch = Ripgrep { args: arguments(ARGS), version: bytes::copy_of(version) };
        let mut h = harness(false, Echo::Steps, Some(fetch));
        h.run_until_idle();
        h.wall = END_WALL;
        end_try(&mut h, b"", FETCH_OK);
        advance(&mut h, WELL_AFTER_RETRIES);
        assert_eq!(fetch_lines(&h.log()).as_ref(), &lines);
        assert_eq!(h.spawn_times(RIPGREP).as_ref(), &[Time::ZERO]);
        stop(&mut h);
    }
}

#[test]
fn failures_use_the_last_line_and_retry_three_times() {
    // 7 s of execution per try before each of the 60, 300 and 1800 s waits.
    const SPAWN_TIMES: [Time; 4] = [
        Time::ZERO,
        Time::from_nanos(67_000_000_000),
        Time::from_nanos(374_000_000_000),
        Time::from_nanos(2_181_000_000_000),
    ];
    let mut h = running();
    let failures = [
        (RETRY_1, b"; trying again in 1 min".as_slice()),
        (RETRY_2, b"; trying again in 5 min".as_slice()),
        (RETRY_3, b"; trying again in 30 min".as_slice()),
        (WELL_AFTER_RETRIES, b"; trying again at the next start".as_slice()),
    ];
    let mut lines = List::uncapped();
    let mut before_deadlines = List::uncapped();
    let stderr = crate::lines::joined(&[b"earlier stderr line\n", HTTP_NOT_FOUND]);
    for (after, suffix) in failures {
        advance(&mut h, TRY_RUN);
        end_try(&mut h, &stderr, FETCH_FAILURE);
        lines.push(bytes::copy_of(START)).unwrap();
        lines.push(crate::lines::joined(&[b"00:00:00Z ripgrep 16.0.0 not fetched: ", HTTP_NOT_FOUND, suffix])).unwrap();
        advance(&mut h, Duration::from_nanos(after.as_nanos().checked_sub(JUST_BEFORE.as_nanos()).unwrap()));
        before_deadlines.push(h.spawn_times(RIPGREP).len()).unwrap();
        advance(&mut h, JUST_BEFORE);
    }
    assert_eq!(before_deadlines.as_slice(), &[1, 2, 3, 4], "no try starts before its deadline");
    let mut expected = List::uncapped();
    for line in &lines {
        expected.push(line.as_ref()).unwrap();
    }
    assert_eq!(h.spawn_times(RIPGREP).as_ref(), &SPAWN_TIMES);
    assert_eq!(fetch_lines(&h.log()).as_ref(), expected.as_slice());
    stop(&mut h);
}

#[test]
fn a_silent_exit_falls_back_to_the_status() {
    for (exit, reason) in [
        (FETCH_FAILURE, b"fetch-ripgrep exited 1".as_slice()),
        (FETCH_KILLED, b"fetch-ripgrep killed by signal 9".as_slice()),
    ] {
        let mut h = running();
        end_try(&mut h, b"", exit);
        assert!(h.log().ends_with(&first_failure(reason)));
        stop(&mut h);
    }
}

fn first_failure(why: &[u8]) -> Box<[u8]> {
    crate::lines::joined(&[b"00:00:00Z ripgrep 16.0.0 not fetched: ", why, b"; trying again in 1 min\n"])
}

#[test]
fn the_last_stderr_line_keeps_a_bounded_prefix() {
    // One diagnostic piece (host::LINE_BYTES), with stock box.log room.
    const LINE: usize = 4096;
    let prefix = [b'x'; LINE];
    for suffix in [b"\n".as_slice(), b"y\n"] {
        let mut h = running();
        let stderr = crate::lines::joined(&[&prefix, suffix]);
        end_try(&mut h, &stderr, FETCH_FAILURE);
        assert!(h.log().ends_with(&first_failure(&prefix)));
        stop(&mut h);
    }
}

#[test]
fn a_refused_spawn_has_its_own_fallback_reason() {
    let mut h = pending(false, Echo::Steps);
    h.fail_spawn();
    h.run_until_idle();
    assert!(h.log().ends_with(&first_failure(b"fetch-ripgrep did not start")));
    stop(&mut h);
}

#[test]
fn the_front_keeps_its_normal_lines_but_no_try_lines() {
    let mut h = harness(true, Echo::None, Some(fetch()));
    h.run_until_idle();
    end_try(&mut h, HTTP_NOT_FOUND, FETCH_FAILURE);
    advance(&mut h, RETRY_1);
    end_try(&mut h, b"", FETCH_OK);
    let [_, _, front] = h.front_pipes.unwrap();
    let lines = h.sim.peer_drain(h.pid, front, usize::try_from(PIPE_BYTES).unwrap());
    let startup = concat!(
        "link http://local/first\n",
        "log 00:00:00Z Logs: /data/box/logs/\n",
        "log 00:00:00Z Ctrl-C stops temper.\n",
        "log 00:00:00Z Open this link in a browser on this machine.\n",
        "log 00:00:00Z It signs you in as this temper's owner, once, within 2 hours.\n",
        "log 00:00:00Z Opened after that, it prints a fresh one here.\n",
        "log 00:00:00Z In a terminal: temper http://local\n",
        "log 00:00:00Z Starting serve\n",
    );
    assert_eq!(lines.as_slice(), startup.as_bytes());
    stop(&mut h);
}

#[test]
fn echo_steps_never_echoes_the_try_even_if_box_log_fails() {
    const SERVE_LINK: &[u8] = b"http://local/serve\n";
    let mut h = harness(false, Echo::Steps, Some(fetch()));
    h.refuse_log = Some(bytes::copy_of(b"box.log"));
    h.run_until_idle();
    h.write_stdout(h.serve_index(), SERVE_LINK);
    let try_ = h.child_index(RIPGREP);
    h.write_child(try_, 1, b"fetched unexpected stdout\n");
    end_try(&mut h, HTTP_NOT_FOUND, FETCH_FAILURE);
    assert!(!Harness::contains(&h.stderr(), b"ripgrep"), "not even failed box.log writes echo the try");
    assert_eq!(h.stdout().as_ref(), SERVE_LINK, "the box still prints only serve's URL");
    stop(&mut h);
}

#[test]
fn a_failed_try_neither_fails_a_group_nor_changes_its_pipe() {
    let mut h = running();
    h.ask(b"start 3\n");
    end_try(&mut h, HTTP_NOT_FOUND, FETCH_FAILURE);
    assert_eq!(h.reply_bytes().as_ref(), GROUP_STARTED);
    stop(&mut h);
}

#[test]
fn a_stop_at_the_retry_deadline_cancels_the_waiting_try() {
    let mut h = running();
    end_try(&mut h, b"", FETCH_FAILURE);
    h.sim.advance_to(h.sim.now().saturating_add(RETRY_1));
    stop(&mut h);
    assert_eq!(h.spawn_times(RIPGREP).as_ref(), &[Time::ZERO]);
}

fn try_pidfd(h: &Harness) -> Fd {
    // The test fixtures have exactly one always step; the second spawn is the background try.
    for record in h.sim.trace().iter().rev() {
        if record.pid == h.pid
            && let Event::Complete { result: Ok(Done::Spawned { pidfd, .. }), .. } = &record.event
        {
            return *pidfd;
        }
    }
    unreachable!("trace holds the background try's spawn")
}

fn try_signals(h: &Harness, try_: Fd) -> Box<[(u32, Target, Time)]> {
    let mut signals = List::uncapped();
    for record in h.sim.trace() {
        if record.pid == h.pid
            && let Event::Submit { kind: Summary::Signal { pidfd, signal, to }, .. } = &record.event
            && *pidfd == try_
        {
            signals.push((*signal, *to, record.at)).unwrap();
        }
    }
    signals.into_boxed()
}

#[test]
fn a_running_try_gets_two_stop_signals_then_closes() {
    // box.grace_ms is 10,000 by default (temper/docs/design/protocol/setup/box-supervision.md, 1, Stops).
    const FIRST_GRACE: Time = Time::from_nanos(10_000_000_000);
    const SECOND_GRACE: Time = Time::from_nanos(20_000_000_000);
    let mut h = running();
    let try_ = try_pidfd(&h);
    stop(&mut h);
    assert_eq!(
        try_signals(&h, try_).as_ref(),
        &[(15, Target::Child, Time::ZERO), (15, Target::Child, FIRST_GRACE), (9, Target::Group, SECOND_GRACE),]
    );
    let log = h.log();
    assert!(Harness::contains(&log, b"00:00:00Z Stopping\n"));
    assert!(log.ends_with(b"00:00:00Z Stopped\n"));
}

#[test]
fn a_second_termination_closes_a_try_that_spawns_late() {
    let mut h = pending(false, Echo::Steps);
    h.terminate();
    h.run_until_idle();
    h.terminate();
    h.run_until_idle();
    h.release_spawn();
    settled(&mut h);
    assert_eq!(try_signals(&h, try_pidfd(&h)).as_ref(), &[(9, Target::Group, Time::ZERO)]);
}

#[test]
fn absent_settings_neither_spawn_nor_log_a_try() {
    let mut h = harness(false, Echo::Steps, None);
    h.run_until_idle();
    assert!(h.spawn_times(RIPGREP).is_empty());
    assert!(fetch_lines(&h.log()).is_empty());
    stop(&mut h);
}
