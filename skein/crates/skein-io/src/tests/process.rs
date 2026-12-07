//! Process ownership, one-way pipe streams, and the terminal order.

use alloc::boxed::Box;
use skein_lib::stream::{Down, Read, Up};

use super::{Kind, Rig, limits, owner};
use crate::kernel::{Done, Exit, Fd, Op, Pipe, Spawn, Way};
use crate::{Event, Limits, Request};

pub(super) fn command(pipes: &[(u32, Way)]) -> Spawn {
    Spawn {
        reach: None,
        program: Box::from(&b"/bin/true"[..]),
        args: Box::default(),
        env: Box::default(),
        root: Fd::new(3),
        dir: Box::from(&b"."[..]),
        pipes: {
            let mut specs = skein_lib::List::with_capacity(u32::try_from(pipes.len()).expect("small test"));
            for (child, way) in pipes {
                specs.push(Pipe { child: *child, way: *way, parent: None }).expect("room for each pipe");
            }
            specs.into_boxed()
        },
    }
}

#[test]
fn inherited_read_pipe_uses_stream_events_and_closes_once() {
    let mut rig = Rig::new(limits());
    let pipe = rig.io.adopt_read_pipe(Fd::new(40)).expect("room for an inherited pipe");
    let read = rig.next().take(Kind::PipeRead);
    let Op::PipeRead { fd, .. } = &read.kind else { panic!("readable pipe") };
    assert_eq!(*fd, Fd::new(40));
    rig.down(Request::Stream { stream: pipe, down: Down::Demand { read: Read::Fill(2), room: 0 } }).nothing();
    rig.next().nothing();
    let Op::PipeRead { fd, mut buf } = read.kind else { panic!("readable pipe") };
    for (to, from) in buf.iter_mut().zip(b"ok") {
        *to = *from;
    }
    let mut out =
        rig.complete(crate::kernel::Submit { op: read.op, kind: Op::PipeRead { fd, buf } }, Ok(Done::Count(2)));
    assert_eq!(out.events, [Event::Stream { owner: pipe, up: Up::Bytes(Box::from(&b"ok"[..])) }]);
    let read = out.take(Kind::PipeRead);
    assert_eq!(rig.complete(read, Ok(Done::Count(0))).events, [Event::Stream { owner: pipe, up: Up::End }]);
    let close = rig.down(Request::Close { entity: pipe }).take(Kind::Close);
    assert_eq!(close.kind, Op::Close { fd: Fd::new(40) });
    assert_eq!(rig.complete(close, Ok(Done::Nothing)).events, [Event::Closed { owner: pipe }]);
    rig.empty();
}

#[test]
fn inherited_write_pipe_uses_room_and_returns_descriptor_on_full_slab() {
    let mut rig = Rig::new(Limits { sockets: 1, ..limits() });
    let pipe = rig.io.adopt_write_pipe(Fd::new(41), None).expect("one slot");
    assert_eq!(rig.io.adopt_read_pipe(Fd::new(42)), Err(Fd::new(42)));
    rig.next().nothing();
    rig.down(Request::Stream { stream: pipe, down: Down::Demand { read: Read::Nothing, room: 2 } }).nothing();
    assert_eq!(rig.next().events, [Event::Stream { owner: pipe, up: Up::Room }]);
    let write =
        rig.down(Request::Stream { stream: pipe, down: Down::Send(Box::from(&b"ok"[..])) }).take(Kind::PipeWrite);
    let Op::PipeWrite { fd, .. } = &write.kind else { panic!("writable pipe") };
    assert_eq!(*fd, Fd::new(41));
    rig.complete(write, Ok(Done::Count(2))).nothing();
    let close = rig.down(Request::Stream { stream: pipe, down: Down::Finish }).take(Kind::Close);
    assert_eq!(close.kind, Op::Close { fd: Fd::new(41) });
    assert_eq!(rig.complete(close, Ok(Done::Nothing)).events, [Event::Closed { owner: pipe }]);
    rig.empty();
}

#[test]
fn inherited_write_pipe_finishes_after_an_in_flight_short_write() {
    let mut rig = Rig::new(limits());
    let pipe = rig.io.adopt_write_pipe(Fd::new(43), None).expect("room for an inherited pipe");
    rig.next().nothing();
    rig.down(Request::Stream { stream: pipe, down: Down::Demand { read: Read::Nothing, room: 3 } }).nothing();
    assert_eq!(rig.next().events, [Event::Stream { owner: pipe, up: Up::Room }]);
    let write =
        rig.down(Request::Stream { stream: pipe, down: Down::Send(Box::from(&b"end"[..])) }).take(Kind::PipeWrite);
    rig.down(Request::Stream { stream: pipe, down: Down::Finish }).nothing();
    let remaining = rig.complete(write, Ok(Done::Count(1))).take(Kind::PipeWrite);
    let Op::PipeWrite { from, .. } = &remaining.kind else { panic!("write continuation") };
    assert_eq!(*from, 1);
    let close = rig.complete(remaining, Ok(Done::Count(2))).take(Kind::Close);
    assert_eq!(close.kind, Op::Close { fd: Fd::new(43) });
    assert_eq!(rig.complete(close, Ok(Done::Nothing)).events, [Event::Closed { owner: pipe }]);
    rig.empty();
}

#[test]
fn a_childs_output_is_a_stream_and_the_child_closes_after_its_pipe() {
    let mut rig = Rig::new(Limits { sockets: 3, ..limits() });
    let mut spawn = rig.down(Request::Spawn { owner: owner(1), spawn: command(&[(9, Way::Out)]) }).take(Kind::Spawn);
    parent_ends(&mut spawn, &[Fd::new(12)]);
    let mut out = rig.complete(spawn, Ok(Done::Spawned { pidfd: Fd::new(11), sender: crate::kernel::Sender::new(1) }));
    let wait = out.take(Kind::Wait);
    assert_eq!(wait.kind, Op::Wait { pidfd: Fd::new(11), reap: false });
    let (child, pipe) = match out.events.as_slice() {
        [Event::Spawned { owner: got, child, pipes }] if *got == owner(1) && pipes.len() == 1 => (*child, pipes[0]),
        other => panic!("spawned child and pipe: {other:?}"),
    };
    let read = rig.next().take(Kind::PipeRead);
    rig.down(Request::Stream { stream: pipe, down: Down::Demand { read: Read::Fill(3), room: 0 } }).nothing();
    rig.next().nothing();
    let Op::PipeRead { fd, mut buf } = read.kind else { panic!("pipe read") };
    let first = buf.get_mut(..3).expect("the read has room");
    for (to, from) in first.iter_mut().zip(b"hey") {
        *to = *from;
    }
    let mut out =
        rig.complete(crate::kernel::Submit { op: read.op, kind: Op::PipeRead { fd, buf } }, Ok(Done::Count(3)));
    assert_eq!(out.events, [Event::Stream { owner: pipe, up: Up::Bytes(Box::from(&b"hey"[..])) }]);
    let read = out.take(Kind::PipeRead);
    assert_eq!(rig.complete(read, Ok(Done::Count(0))).events, [Event::Stream { owner: pipe, up: Up::End }]);
    assert_eq!(
        rig.complete(wait, Ok(Done::Exit(Exit::Code(7)))).events,
        [Event::Exited { owner: owner(1), exit: Exit::Code(7) }]
    );
    let close = rig.down(Request::Close { entity: pipe }).take(Kind::Close);
    let mut out = rig.complete(close, Ok(Done::Nothing));
    assert_eq!(out.events, [Event::Closed { owner: pipe }]);
    let killing = out.take(Kind::Signal);
    assert_eq!(
        killing.kind,
        Op::Signal {
            pidfd: Fd::new(11),
            signal: crate::kernel::Signal::Kill,
            to: crate::kernel::Target::Group,
            reason: crate::kernel::Reason::Closed
        }
    );
    let reaping = rig.complete(killing, Ok(Done::Nothing)).take(Kind::Wait);
    assert_eq!(reaping.kind, Op::Wait { pidfd: Fd::new(11), reap: true });
    let mut out = rig.complete(reaping, Ok(Done::Exit(Exit::Code(7))));
    assert!(out.events.is_empty(), "the reaping wait does not repeat Exited");
    let pidfd_close = out.take(Kind::Close);
    assert_eq!(pidfd_close.kind, Op::Close { fd: Fd::new(11) });
    assert_eq!(rig.complete(pidfd_close, Ok(Done::Nothing)).events, [Event::Closed { owner: owner(1) }]);
    rig.next().nothing();
    rig.empty();
    assert_ne!(child, pipe);
}

#[test]
fn a_childs_input_grants_room_continues_short_writes_and_finishes() {
    let mut rig = Rig::new(Limits { sockets: 3, ..limits() });
    let mut spawn = rig.down(Request::Spawn { owner: owner(2), spawn: command(&[(7, Way::In)]) }).take(Kind::Spawn);
    parent_ends(&mut spawn, &[Fd::new(22)]);
    let mut out = rig.complete(spawn, Ok(Done::Spawned { pidfd: Fd::new(21), sender: crate::kernel::Sender::new(1) }));
    let wait = out.take(Kind::Wait);
    assert_eq!(wait.kind, Op::Wait { pidfd: Fd::new(21), reap: false });
    let pipe = match out.events.as_slice() {
        [Event::Spawned { pipes, .. }] => pipes[0],
        other => panic!("spawned pipe: {other:?}"),
    };
    rig.next().nothing();
    rig.down(Request::Stream { stream: pipe, down: Down::Demand { read: Read::Nothing, room: 3 } }).nothing();
    assert_eq!(rig.next().events, [Event::Stream { owner: pipe, up: Up::Room }]);
    let write =
        rig.down(Request::Stream { stream: pipe, down: Down::Send(Box::from(&b"abc"[..])) }).take(Kind::PipeWrite);
    let continued = rig.complete(write, Ok(Done::Count(1))).take(Kind::PipeWrite);
    if let Op::PipeWrite { from: 1, .. } = continued.kind {
    } else {
        panic!("short write resumes at one")
    }
    rig.complete(continued, Ok(Done::Count(2))).nothing();
    let close = rig.down(Request::Stream { stream: pipe, down: Down::Finish }).take(Kind::Close);
    assert_eq!(rig.complete(close, Ok(Done::Nothing)).events, [Event::Closed { owner: pipe }]);
    let mut out = rig.complete(wait, Ok(Done::Exit(Exit::Code(0))));
    assert_eq!(out.events, [Event::Exited { owner: owner(2), exit: Exit::Code(0) }]);
    let killing = out.take(Kind::Signal);
    let reaping = rig.complete(killing, Ok(Done::Nothing)).take(Kind::Wait);
    assert_eq!(reaping.kind, Op::Wait { pidfd: Fd::new(21), reap: true });
    let close = rig.complete(reaping, Ok(Done::Exit(Exit::Code(0)))).take(Kind::Close);
    assert_eq!(rig.complete(close, Ok(Done::Nothing)).events, [Event::Closed { owner: owner(2) }]);
    rig.next().nothing();
    rig.empty();
}

pub(super) fn parent_ends(submit: &mut crate::kernel::Submit, ends: &[Fd]) {
    let Op::Spawn { spawn } = &mut submit.kind else { panic!("spawn record") };
    assert_eq!(spawn.pipes.len(), ends.len());
    for (pipe, fd) in spawn.pipes.iter_mut().zip(ends) {
        pipe.parent = Some(*fd);
    }
}

fn child_with_input(rig: &mut Rig) -> (skein_lib::Token, skein_lib::Token, crate::kernel::Submit) {
    let mut spawning = rig.down(Request::Spawn { owner: owner(1), spawn: command(&[(0, Way::In)]) }).take(Kind::Spawn);
    parent_ends(&mut spawning, &[Fd::new(41)]);
    let mut spawned =
        rig.complete(spawning, Ok(Done::Spawned { pidfd: Fd::new(40), sender: crate::kernel::Sender::new(1) }));
    let waiting = spawned.take(Kind::Wait);
    let (child, pipe) = match spawned.events.as_slice() {
        [Event::Spawned { child, pipes, .. }] => (*child, pipes[0]),
        other => panic!("a child with input: {other:?}"),
    };
    rig.next().nothing();
    (child, pipe, waiting)
}

#[test]
fn owner_signals_target_the_child_or_group_running_and_exited() {
    use crate::kernel::{Reason, Signal, Target};
    for exited in [false, true] {
        for target in [Target::Child, Target::Group] {
            for (signal, reason) in [
                (Signal::Interrupt, Reason::Unknown),
                (Signal::Terminate, Reason::Unknown),
                (Signal::Kill, Reason::Deadline),
                (Signal::Stop, Reason::Unknown),
                (Signal::Continue, Reason::Unknown),
            ] {
                let mut rig = Rig::new(Limits { sockets: 2, ..limits() });
                let (child, pipe, waiting) = child_with_input(&mut rig);
                let waiting = if exited {
                    assert_eq!(
                        rig.complete(waiting, Ok(Done::Exit(Exit::Code(0)))).events,
                        [Event::Exited { owner: owner(1), exit: Exit::Code(0) }]
                    );
                    None
                } else {
                    Some(waiting)
                };
                let signalling = rig.down(Request::Signal { child, signal, to: target, reason }).take(Kind::Signal);
                assert_eq!(signalling.kind, Op::Signal { pidfd: Fd::new(40), signal, to: target, reason });
                rig.down(Request::Signal { child, signal: Signal::Kill, to: target, reason: Reason::Unknown })
                    .nothing();
                rig.complete(signalling, Ok(Done::Nothing)).nothing();
                if let Some(waiting) = waiting {
                    assert_eq!(
                        rig.complete(waiting, Ok(Done::Exit(Exit::Code(0)))).events,
                        [Event::Exited { owner: owner(1), exit: Exit::Code(0) }]
                    );
                }
                let closing = rig.down(Request::Close { entity: pipe }).take(Kind::Close);
                let killing = rig.complete(closing, Ok(Done::Nothing)).take(Kind::Signal);
                assert_eq!(
                    killing.kind,
                    Op::Signal { pidfd: Fd::new(40), signal: Signal::Kill, to: Target::Group, reason: Reason::Closed }
                );
                let reaping = rig.complete(killing, Ok(Done::Nothing)).take(Kind::Wait);
                let closing = rig.complete(reaping, Ok(Done::Exit(Exit::Code(0)))).take(Kind::Close);
                assert_eq!(rig.complete(closing, Ok(Done::Nothing)).events, [Event::Closed { owner: owner(1) }]);
                rig.empty();
            }
        }
    }
}

#[test]
fn a_child_close_kills_its_group_after_an_in_flight_owner_signal_settles() {
    use crate::kernel::{Signal, Target};
    for abort in [false, true] {
        for exited in [false, true] {
            for owner_signal in [false, true] {
                let mut rig = Rig::new(Limits { sockets: 2, ..limits() });
                let (child, pipe, waiting) = child_with_input(&mut rig);
                let waiting = if exited {
                    rig.complete(waiting, Ok(Done::Exit(Exit::Code(0))));
                    None
                } else {
                    Some(waiting)
                };
                let signalling = if owner_signal {
                    Some(
                        rig.down(Request::Signal {
                            child,
                            signal: Signal::Terminate,
                            to: Target::Child,
                            reason: crate::kernel::Reason::Unknown,
                        })
                        .take(Kind::Signal),
                    )
                } else {
                    None
                };
                let close = if abort { Request::Abort { entity: child } } else { Request::Close { entity: child } };
                let mut closing = rig.down(close);
                let killing = match signalling {
                    Some(signalling) => {
                        closing.nothing();
                        rig.complete(signalling, Ok(Done::Nothing)).take(Kind::Signal)
                    }
                    None => closing.take(Kind::Signal),
                };
                assert_eq!(
                    killing.kind,
                    Op::Signal {
                        pidfd: Fd::new(40),
                        signal: Signal::Kill,
                        to: Target::Group,
                        reason: crate::kernel::Reason::Closed
                    }
                );
                rig.down(Request::Signal {
                    child,
                    signal: Signal::Terminate,
                    to: Target::Group,
                    reason: crate::kernel::Reason::Unknown,
                })
                .nothing();
                rig.down(Request::Close { entity: child }).nothing();
                rig.complete(killing, Ok(Done::Nothing)).nothing();
                if let Some(waiting) = waiting {
                    rig.complete(waiting, Ok(Done::Exit(Exit::Code(0))));
                }
                let closing = rig.down(Request::Close { entity: pipe }).take(Kind::Close);
                let reaping = rig.complete(closing, Ok(Done::Nothing)).take(Kind::Wait);
                assert_eq!(reaping.kind, Op::Wait { pidfd: Fd::new(40), reap: true });
                let closing = rig.complete(reaping, Ok(Done::Exit(Exit::Code(0)))).take(Kind::Close);
                rig.complete(closing, Ok(Done::Nothing));
                rig.down(Request::Signal {
                    child,
                    signal: Signal::Kill,
                    to: Target::Group,
                    reason: crate::kernel::Reason::Unknown,
                })
                .nothing();
                rig.empty();
            }
        }
    }
}

#[test]
fn an_alone_child_close_signals_only_the_running_child_and_waits_for_its_pipe() {
    use crate::kernel::{Signal, Target};
    for abort in [false, true] {
        for exited in [false, true] {
            for owner_signal in [false, true] {
                let mut rig = Rig::new(Limits { sockets: 2, ..limits() });
                let mut spawning = rig
                    .down(Request::SpawnAlone { owner: owner(1), spawn: command(&[(0, Way::In)]) })
                    .take(Kind::Spawn);
                parent_ends(&mut spawning, &[Fd::new(41)]);
                let mut spawned = rig.complete(
                    spawning,
                    Ok(Done::Spawned { pidfd: Fd::new(40), sender: crate::kernel::Sender::new(1) }),
                );
                let waiting = spawned.take(Kind::Wait);
                let [Event::Spawned { child, pipes, .. }] = spawned.events.as_slice() else { panic!("spawned") };
                let (child, pipe) = (*child, pipes[0]);
                rig.next().nothing();
                let waiting = if exited {
                    let out = rig.complete(waiting, Ok(Done::Exit(Exit::Code(0))));
                    assert_eq!(out.events, [Event::Exited { owner: owner(1), exit: Exit::Code(0) }]);
                    assert!(out.subs.is_empty(), "an open pipe delays release");
                    None
                } else {
                    Some(waiting)
                };
                let signalling = if owner_signal {
                    let signal = rig
                        .down(Request::Signal {
                            child,
                            signal: Signal::Terminate,
                            to: Target::Group,
                            reason: crate::kernel::Reason::Unknown,
                        })
                        .take(Kind::Signal);
                    assert_eq!(
                        signal.kind,
                        Op::Signal {
                            pidfd: Fd::new(40),
                            signal: Signal::Terminate,
                            to: Target::Group,
                            reason: crate::kernel::Reason::Unknown
                        }
                    );
                    Some(signal)
                } else {
                    None
                };
                let close = if abort { Request::Abort { entity: child } } else { Request::Close { entity: child } };
                let mut closing = rig.down(close);
                if let Some(signalling) = signalling {
                    closing.nothing();
                    closing = rig.complete(signalling, Ok(Done::Nothing));
                }
                if exited {
                    closing.nothing();
                } else {
                    let killing = closing.take(Kind::Signal);
                    assert!(closing.subs.is_empty(), "only one close signal");
                    assert_eq!(
                        killing.kind,
                        Op::Signal {
                            pidfd: Fd::new(40),
                            signal: Signal::Kill,
                            to: Target::Child,
                            reason: crate::kernel::Reason::Closed
                        }
                    );
                    rig.complete(killing, Ok(Done::Nothing)).nothing();
                }
                rig.down(Request::Close { entity: child }).nothing();
                if let Some(waiting) = waiting {
                    let out = rig.complete(waiting, Ok(Done::Exit(Exit::Code(0))));
                    assert_eq!(out.events, [Event::Exited { owner: owner(1), exit: Exit::Code(0) }]);
                    assert!(out.subs.is_empty(), "the pipe settles before reaping");
                }
                let closing = rig.down(Request::Close { entity: pipe }).take(Kind::Close);
                let mut out = rig.complete(closing, Ok(Done::Nothing));
                assert_eq!(out.events, [Event::Closed { owner: pipe }]);
                let reaping = out.take(Kind::Wait);
                assert!(out.subs.is_empty(), "release submits no signal");
                assert_eq!(reaping.kind, Op::Wait { pidfd: Fd::new(40), reap: true });
                let mut out = rig.complete(reaping, Ok(Done::Exit(Exit::Code(0))));
                assert!(out.events.is_empty(), "Exited is told once");
                let closing = out.take(Kind::Close);
                assert_eq!(rig.complete(closing, Ok(Done::Nothing)).events, [Event::Closed { owner: owner(1) }]);
                rig.next().nothing();
                rig.empty();
            }
        }
    }
}

#[test]
fn an_alone_child_exiting_without_close_is_reaped_without_a_signal() {
    let mut rig = Rig::new(limits());
    let spawning = rig.down(Request::SpawnAlone { owner: owner(1), spawn: command(&[]) }).take(Kind::Spawn);
    let mut out =
        rig.complete(spawning, Ok(Done::Spawned { pidfd: Fd::new(40), sender: crate::kernel::Sender::new(1) }));
    let waiting = out.take(Kind::Wait);
    let mut out = rig.complete(waiting, Ok(Done::Exit(Exit::Code(0))));
    assert_eq!(out.events, [Event::Exited { owner: owner(1), exit: Exit::Code(0) }]);
    let reaping = out.take(Kind::Wait);
    assert!(out.subs.is_empty(), "no release signal");
    assert_eq!(reaping.kind, Op::Wait { pidfd: Fd::new(40), reap: true });
    let closing = rig.complete(reaping, Ok(Done::Exit(Exit::Code(0)))).take(Kind::Close);
    assert_eq!(rig.complete(closing, Ok(Done::Nothing)).events, [Event::Closed { owner: owner(1) }]);
    rig.next().nothing();
    rig.empty();
}

#[test]
fn a_childs_output_is_read_as_it_arrives() {
    let mut rig = Rig::new(Limits { sockets: 3, ..limits() });
    let mut spawn = rig.down(Request::Spawn { owner: owner(1), spawn: command(&[(1, Way::Out)]) }).take(Kind::Spawn);
    parent_ends(&mut spawn, &[Fd::new(12)]);
    let out = rig.complete(spawn, Ok(Done::Spawned { pidfd: Fd::new(11), sender: crate::kernel::Sender::new(1) }));
    let pipe = match out.events.as_slice() {
        [Event::Spawned { pipes, .. }] => pipes[0],
        other => panic!("spawned pipe: {other:?}"),
    };
    let read = rig.next().take(Kind::PipeRead);
    rig.down(Request::Stream { stream: pipe, down: Down::Demand { read: Read::Arrived { max: 64 }, room: 0 } })
        .nothing();
    rig.next().nothing();
    let Op::PipeRead { fd, mut buf } = read.kind else { panic!("pipe read") };
    for (to, from) in buf.iter_mut().zip(b"hey") {
        *to = *from;
    }
    let mut out =
        rig.complete(crate::kernel::Submit { op: read.op, kind: Op::PipeRead { fd, buf } }, Ok(Done::Count(3)));
    assert_eq!(out.events, [Event::Stream { owner: pipe, up: Up::Bytes(Box::from(&b"hey"[..])) }]);
    let read = out.take(Kind::PipeRead);
    rig.down(Request::Stream { stream: pipe, down: Down::Demand { read: Read::Arrived { max: 64 }, room: 0 } })
        .nothing();
    rig.next().nothing();
    assert_eq!(rig.complete(read, Ok(Done::Count(0))).events, [Event::Stream { owner: pipe, up: Up::End }]);
}

#[test]
#[expect(clippy::disallowed_macros, reason = "verify Debug redacts environment values")]
fn spawn_debug_prints_env_names_without_values() {
    let mut spawn = command(&[]);
    spawn.env = Box::new([Box::from(&b"NAME=secret-value"[..]), Box::from(&b"NO_EQUALS"[..])]);
    for debug in [alloc::format!("{spawn:?}"), alloc::format!("{:?}", Request::Spawn { owner: owner(1), spawn })] {
        assert!(debug.contains(&alloc::format!("{:?}", b"NAME".as_slice())));
        assert!(debug.contains(&alloc::format!("{:?}", b"NO_EQUALS".as_slice())));
        assert!(!debug.contains("secret-value"));
        assert!(!debug.contains(&alloc::format!("{:?}", b"NAME=secret-value".as_slice())));
        assert!(!debug.contains("115, 101, 99, 114, 101, 116"));
    }
}

#[test]
fn given_entries_resolve_without_pipe_entities_and_preserve_pipe_order() {
    let mut rig = Rig::new(Limits { sockets: 4, ..limits() });
    let held = rig.io.adopt_listener(Fd::new(50), super::local(8000)).expect("held listener");
    let mut spawning = rig
        .down(Request::Spawn { owner: owner(1), spawn: command(&[(7, Way::In), (3, Way::Given(held)), (9, Way::Out)]) })
        .take(Kind::Spawn);
    assert_eq!(rig.io.entities.len(), 4, "listener, child and two pipes fill the slab");
    let Op::Spawn { spawn } = &mut spawning.kind else { panic!("spawn") };
    assert_eq!(spawn.pipes[1].parent, Some(Fd::new(50)));
    assert!(spawning.kind.is_valid(), "resolved Given is a valid backend submission");
    let Op::Spawn { spawn } = &mut spawning.kind else { panic!("spawn") };
    spawn.pipes[0].parent = Some(Fd::new(51));
    spawn.pipes[2].parent = Some(Fd::new(52));
    let out = rig.complete(spawning, Ok(Done::Spawned { pidfd: Fd::new(53), sender: crate::kernel::Sender::new(1) }));
    let [Event::Spawned { pipes, .. }] = out.events.as_slice() else { panic!("spawned") };
    assert_eq!(pipes.len(), 2);
    let (input, output) = (pipes[0], pipes[1]);
    let read = rig.next().take(Kind::PipeRead);
    let Op::PipeRead { fd, .. } = &read.kind else { panic!("output pipe") };
    assert_eq!(*fd, Fd::new(52));
    rig.down(Request::Stream { stream: input, down: Down::Demand { read: Read::Nothing, room: 1 } }).nothing();
    assert_eq!(rig.next().events, [Event::Stream { owner: input, up: Up::Room }]);
    let write =
        rig.down(Request::Stream { stream: input, down: Down::Send(Box::from(&b"x"[..])) }).take(Kind::PipeWrite);
    let Op::PipeWrite { fd, .. } = &write.kind else { panic!("input pipe") };
    assert_eq!(*fd, Fd::new(51));
    rig.complete(write, Ok(Done::Count(1))).nothing();
    rig.down(Request::Stream { stream: output, down: Down::Demand { read: Read::Fill(1), room: 0 } }).nothing();
    rig.next().nothing();
    assert_eq!(rig.complete(read, Ok(Done::Count(0))).events, [Event::Stream { owner: output, up: Up::End }]);
    assert_eq!(rig.io.tables.held.get(&super::local(8000)).copied(), Some(skein_lib::Id::from_token(held)));
}

#[test]
fn null_and_inherited_entries_have_no_tokens_among_given_entries_and_ordered_pipes() {
    for way in [Way::Null, Way::Inherit] {
        let mut rig = Rig::new(Limits { sockets: 4, ..limits() });
        let held = rig.io.adopt_listener(Fd::new(50), super::local(8000)).expect("held listener");
        let mut spawning = rig
            .down(Request::Spawn {
                owner: owner(1),
                spawn: command(&[(0, way), (7, Way::In), (3, Way::Given(held)), (2, way), (9, Way::Out), (1, way)]),
            })
            .take(Kind::Spawn);
        assert_eq!(rig.io.entities.len(), 4, "listener, child and two pipes fill the slab");
        let Op::Spawn { spawn } = &mut spawning.kind else { panic!("spawn") };
        assert_eq!(spawn.pipes[2].parent, Some(Fd::new(50)));
        assert!(spawning.kind.is_valid(), "resolved Given is a valid backend submission");
        let Op::Spawn { spawn } = &mut spawning.kind else { panic!("spawn") };
        spawn.pipes[1].parent = Some(Fd::new(51));
        spawn.pipes[4].parent = Some(Fd::new(52));
        let out =
            rig.complete(spawning, Ok(Done::Spawned { pidfd: Fd::new(53), sender: crate::kernel::Sender::new(1) }));
        let [Event::Spawned { pipes, .. }] = out.events.as_slice() else { panic!("spawned") };
        assert_eq!(pipes.len(), 2);
        let (input, output) = (pipes[0], pipes[1]);
        let read = rig.next().take(Kind::PipeRead);
        let Op::PipeRead { fd, .. } = &read.kind else { panic!("output pipe") };
        assert_eq!(*fd, Fd::new(52));
        rig.down(Request::Stream { stream: input, down: Down::Demand { read: Read::Nothing, room: 1 } }).nothing();
        assert_eq!(rig.next().events, [Event::Stream { owner: input, up: Up::Room }]);
        let write =
            rig.down(Request::Stream { stream: input, down: Down::Send(Box::from(&b"x"[..])) }).take(Kind::PipeWrite);
        let Op::PipeWrite { fd, .. } = &write.kind else { panic!("input pipe") };
        assert_eq!(*fd, Fd::new(51));
        rig.complete(write, Ok(Done::Count(1))).nothing();
        rig.down(Request::Stream { stream: output, down: Down::Demand { read: Read::Fill(1), room: 0 } }).nothing();
        rig.next().nothing();
        assert_eq!(rig.complete(read, Ok(Done::Count(0))).events, [Event::Stream { owner: output, up: Up::End }]);
        assert_eq!(rig.io.tables.held.get(&super::local(8000)).copied(), Some(skein_lib::Id::from_token(held)));
    }
}

#[test]
fn a_given_listener_stays_held_after_exit_and_can_be_given_again() {
    let mut rig = Rig::new(Limits { sockets: 2, ..limits() });
    let held = rig.io.adopt_listener(Fd::new(50), super::local(8000)).expect("held listener");
    for pidfd in [Fd::new(51), Fd::new(52)] {
        let spawning =
            rig.down(Request::Spawn { owner: owner(1), spawn: command(&[(3, Way::Given(held))]) }).take(Kind::Spawn);
        let Op::Spawn { spawn } = &spawning.kind else { panic!("spawn") };
        assert_eq!(spawn.pipes[0].parent, Some(Fd::new(50)));
        let mut out = rig.complete(spawning, Ok(Done::Spawned { pidfd, sender: crate::kernel::Sender::new(1) }));
        let [Event::Spawned { pipes, .. }] = out.events.as_slice() else { panic!("spawned") };
        assert!(pipes.is_empty());
        let waiting = out.take(Kind::Wait);
        rig.next().nothing();
        let mut out = rig.complete(waiting, Ok(Done::Exit(Exit::Code(0))));
        assert_eq!(out.events, [Event::Exited { owner: owner(1), exit: Exit::Code(0) }]);
        let killing = out.take(Kind::Signal);
        let reaping = rig.complete(killing, Ok(Done::Nothing)).take(Kind::Wait);
        let closing = rig.complete(reaping, Ok(Done::Exit(Exit::Code(0)))).take(Kind::Close);
        assert_eq!(closing.kind, Op::Close { fd: pidfd });
        assert_eq!(rig.complete(closing, Ok(Done::Nothing)).events, [Event::Closed { owner: owner(1) }]);
        rig.next().nothing();
        assert_eq!(rig.io.entities.len(), 1);
    }
    let closing = rig.down(Request::Close { entity: held }).take(Kind::Close);
    assert_eq!(closing.kind, Op::Close { fd: Fd::new(50) });
    assert_eq!(rig.complete(closing, Ok(Done::Nothing)).events, [Event::Closed { owner: held }]);
    rig.empty();
}

fn refused_spawn(rig: &mut Rig, specs: &[(u32, Way)]) {
    let entities = rig.io.entities.len();
    rig.down(Request::Spawn { owner: owner(99), spawn: command(specs) }).nothing();
    assert_eq!(rig.io.entities.len(), entities, "refused before making anything");
    assert_eq!(
        rig.next().events,
        [Event::Failed { owner: owner(99), error: crate::Error::Busy }, Event::Closed { owner: owner(99) }]
    );
}

#[test]
fn given_refuses_missing_pipe_stream_claimed_and_closing_tokens() {
    let mut rig = Rig::new(Limits { sockets: 8, ..limits() });
    refused_spawn(&mut rig, &[(3, Way::Given(owner(400)))]);
    let pipe = rig.io.adopt_write_pipe(Fd::new(41), None).expect("pipe");
    rig.next().nothing();
    refused_spawn(&mut rig, &[(3, Way::Given(pipe))]);
    let (stream, _) = super::connected(&mut rig, owner(1), Fd::new(42));
    refused_spawn(&mut rig, &[(3, Way::Given(stream))]);
    let held = rig.io.adopt_listener(Fd::new(43), super::local(8000)).expect("held");
    rig.down(Request::Listen { owner: owner(2), addr: super::addr(8000) }).nothing();
    rig.next().take(Kind::Accept);
    refused_spawn(&mut rig, &[(3, Way::Given(held))]);
    let held = rig.io.adopt_listener(Fd::new(44), super::local(8001)).expect("held");
    rig.down(Request::Close { entity: held }).take(Kind::Close);
    refused_spawn(&mut rig, &[(3, Way::Given(held))]);
}

#[test]
fn duplicate_child_descriptors_are_refused_for_pipes_and_given_entries() {
    let mut rig = Rig::new(Limits { sockets: 4, ..limits() });
    let held = rig.io.adopt_listener(Fd::new(50), super::local(8000)).expect("held");
    for specs in [
        [(3, Way::In), (3, Way::Out)],
        [(3, Way::Given(held)), (3, Way::Out)],
        [(3, Way::Given(held)), (3, Way::Given(held))],
    ] {
        refused_spawn(&mut rig, &specs);
    }
}

#[test]
fn duplicate_child_descriptors_with_null_entries_are_refused() {
    let mut rig = Rig::new(Limits { sockets: 4, ..limits() });
    for specs in [[(3, Way::Null), (3, Way::Out)], [(3, Way::In), (3, Way::Null)], [(3, Way::Null), (3, Way::Null)]] {
        refused_spawn(&mut rig, &specs);
    }
}

#[test]
fn inherited_entries_refuse_nonstandard_and_duplicate_descriptors_before_making_anything() {
    let mut rig = Rig::new(Limits { sockets: 4, ..limits() });
    let held = rig.io.adopt_listener(Fd::new(50), super::local(8000)).expect("held");
    for specs in [
        &[(3, Way::Inherit)][..],
        &[(7, Way::In), (u32::MAX, Way::Inherit)][..],
        &[(0, Way::Inherit), (0, Way::In)][..],
        &[(1, Way::Out), (1, Way::Inherit)][..],
        &[(2, Way::Inherit), (2, Way::Given(held))][..],
        &[(0, Way::Null), (0, Way::Inherit)][..],
        &[(1, Way::Inherit), (1, Way::Inherit)][..],
    ] {
        refused_spawn(&mut rig, specs);
    }
}

#[test]
fn a_failed_spawn_releases_only_its_pipes_and_keeps_the_given_listener() {
    let mut rig = Rig::new(Limits { sockets: 3, ..limits() });
    let held = rig.io.adopt_listener(Fd::new(50), super::local(8000)).expect("held");
    let spawning = rig
        .down(Request::Spawn { owner: owner(1), spawn: command(&[(3, Way::Given(held)), (1, Way::Out)]) })
        .take(Kind::Spawn);
    assert_eq!(
        rig.complete(spawning, Err(crate::kernel::Error::NotFound)).events,
        [Event::Failed { owner: owner(1), error: crate::Error::Other }, Event::Closed { owner: owner(1) }]
    );
    rig.next().nothing();
    assert_eq!(rig.io.entities.len(), 1);
    let spawning =
        rig.down(Request::Spawn { owner: owner(2), spawn: command(&[(3, Way::Given(held))]) }).take(Kind::Spawn);
    let Op::Spawn { spawn } = &spawning.kind else { panic!("spawn") };
    assert_eq!(spawn.pipes[0].parent, Some(Fd::new(50)));
    rig.complete(spawning, Err(crate::kernel::Error::NotFound));
    let closing = rig.down(Request::Close { entity: held }).take(Kind::Close);
    rig.complete(closing, Ok(Done::Nothing));
    rig.empty();
}

#[test]
fn a_pipe_read_error_fails_once_without_end_or_another_read() {
    let mut rig = Rig::new(limits());
    let pipe = rig.io.adopt_read_pipe(Fd::new(40)).expect("read pipe");
    let read = rig.next().take(Kind::PipeRead);
    rig.down(Request::Stream { stream: pipe, down: Down::Demand { read: Read::Fill(1), room: 0 } }).nothing();
    rig.next().nothing();
    let failed = rig.complete(read, Err(crate::kernel::Error::BrokenPipe));
    assert_eq!(failed.events, [Event::Stream { owner: pipe, up: Up::Failed(skein_lib::stream::Fault::Reset) }]);
    assert_eq!(failed.subs.len(), 0);
    rig.next().nothing();
    let close = rig.down(Request::Close { entity: pipe }).take(Kind::Close);
    assert_eq!(rig.complete(close, Ok(Done::Nothing)).events, [Event::Closed { owner: pipe }]);
    rig.empty();
}

#[test]
fn abort_read_waits_for_the_read_and_does_not_retry_an_unsubmitted_cancel() {
    let mut rig = Rig::new(limits());
    let pipe = rig.io.adopt_read_pipe(Fd::new(40)).expect("read pipe");
    let read = rig.next().take(Kind::PipeRead);
    let mut aborted = rig.down(Request::Abort { entity: pipe });
    assert_eq!(aborted.events.len(), 0);
    let cancel = aborted.take(Kind::Cancel);
    assert_eq!(cancel.kind, Op::Cancel { target: read.op });
    rig.complete(cancel, Err(crate::kernel::Error::Other(12))).nothing();
    rig.next().nothing();
    let mut landed = rig.complete(read, Ok(Done::Count(0)));
    assert_eq!(landed.events.len(), 0);
    let close = landed.take(Kind::Close);
    assert_eq!(rig.complete(close, Ok(Done::Nothing)).events, [Event::Closed { owner: pipe }]);
    rig.empty();
}

#[test]
fn cancelling_a_pipe_read_waits_for_both_flights_and_can_read_again() {
    use crate::kernel::{Error, Submit};
    for (read_first, bytes_win) in [(false, false), (true, false), (false, true), (true, true)] {
        let mut rig = Rig::new(limits());
        let pipe = rig.io.adopt_read_pipe(Fd::new(40)).expect("read pipe");
        let read = rig.next().take(Kind::PipeRead);
        rig.down(Request::Stream { stream: pipe, down: Down::Demand { read: Read::Arrived { max: 2 }, room: 0 } })
            .nothing();
        rig.next().nothing();
        let cancel = rig.cancel_read(pipe).take(Kind::Cancel);
        assert_eq!(cancel.kind, Op::Cancel { target: read.op });
        rig.next().nothing();
        rig.cancel_read(pipe).nothing();
        rig.next().nothing();
        let cancel = if read_first {
            cancel
        } else {
            let retried = rig.complete(cancel, Err(Error::Other(11))).take(Kind::Cancel);
            assert_eq!(retried.kind, Op::Cancel { target: read.op });
            retried
        };
        let Op::PipeRead { fd, mut buf } = read.kind else { panic!("read returns its buffer") };
        for (to, from) in buf.iter_mut().zip(b"ok") {
            *to = *from;
        }
        let read = Submit { op: read.op, kind: Op::PipeRead { fd, buf } };
        let result = if bytes_win { Ok(Done::Count(2)) } else { Err(Error::Cancelled) };
        let cancel_result = if bytes_win { Err(Error::TooLate) } else { Ok(Done::Nothing) };
        let (first, last) = if read_first {
            let first = rig.complete(read, result);
            assert!(!rig.io.read_cancelled(pipe), "both flights must settle");
            let last = rig.complete(cancel, cancel_result);
            (first, last)
        } else {
            let first = rig.complete(cancel, cancel_result);
            assert!(!rig.io.read_cancelled(pipe), "both flights must settle");
            let last = rig.complete(read, result);
            (first, last)
        };
        assert!(rig.io.read_cancelled(pipe), "the cancelled read has settled");
        assert!(first.subs.is_empty() && last.subs.is_empty(), "a paused input never reads ahead");
        let mut events = first.events;
        events.extend(last.events);
        let mut expected = Vec::new();
        if bytes_win {
            expected.push(Event::Stream { owner: pipe, up: Up::Bytes(Box::from(&b"ok"[..])) });
        }
        assert_eq!(events, expected, "read first {read_first}, bytes win {bytes_win}");
        rig.cancel_read(pipe).nothing();
        rig.next().nothing();
        rig.down(Request::Stream { stream: pipe, down: Down::Demand { read: Read::Fill(1), room: 0 } }).nothing();
        let resumed = rig.next().take(Kind::PipeRead);
        let cancel = rig.down(Request::Abort { entity: pipe }).take(Kind::Cancel);
        rig.complete(cancel, Ok(Done::Nothing)).nothing();
        let close = rig.complete(resumed, Err(Error::Cancelled)).take(Kind::Close);
        assert_eq!(rig.complete(close, Ok(Done::Nothing)).events, [Event::Closed { owner: pipe }]);
        rig.empty();
    }
}

#[test]
fn a_measured_child_reports_its_resources_between_exit_and_close() {
    use crate::kernel::Resources;
    use skein_lib::Duration;

    let mut rig = Rig::new(limits());
    let pidfd = Fd::new(51);
    let spawn = rig.down(Request::SpawnMeasured { owner: owner(1), spawn: command(&[]) }).take(Kind::Spawn);
    let mut out = rig.complete(spawn, Ok(Done::Spawned { pidfd, sender: crate::kernel::Sender::new(51) }));
    let wait = out.take(Kind::Wait);
    assert_eq!(wait.kind, Op::Wait { pidfd, reap: false });
    let mut out = rig.complete(wait, Ok(Done::Exit(Exit::Code(3))));
    assert_eq!(out.events, [Event::Exited { owner: owner(1), exit: Exit::Code(3) }]);
    let kill = out.take(Kind::Signal);
    let reap = rig.complete(kill, Ok(Done::Nothing)).take(Kind::Wait);
    assert_eq!(reap.kind, Op::ReapWithUsage { pidfd });
    let usage = Resources { user: Duration::from_millis(9), system: Duration::from_millis(4), peak_rss_bytes: 4096 };
    let mut out = rig.complete(reap, Ok(Done::ChildUsage(usage)));
    assert_eq!(out.events, [Event::ChildUsage { owner: owner(1), usage }]);
    let close = out.take(Kind::Close);
    assert_eq!(close.kind, Op::Close { fd: pidfd });
    assert_eq!(rig.complete(close, Ok(Done::Nothing)).events, [Event::Closed { owner: owner(1) }]);
    rig.empty();
}
