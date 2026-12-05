//! A numbered playground group hosted by the box peer (temper/docs/design/playground.md, 9).
use skein_io::kernel::{Complete, Done, Exit, Fd, Op, Pipe, Reason, Signal, Spawn, Submit, Target, Way};
use skein_lib::{Queue, Time, Token, Wall};
use skein_shell::Host;
use skein_sim_world::{HostedProgram, Inherited};
use temper_playground::{programs::Process, stories};

const PROGRAM: &[u8] = b"/world/box-forge";
const READY_PIPE: u32 = 3;
const READY: Token = Token::new(u64::MAX - 1);
const SIGNAL: Token = Token::new(u64::MAX);
pub(super) const GROUP: Token = Token::new(u64::MAX);

pub(crate) fn program(operations: u32) -> HostedProgram<Process<crate::Clients>> {
    HostedProgram {
        program: PROGRAM.into(),
        make: Hosted::program,
        instances: 1,
        operations: operations + 2, // the readiness pipe and signal source
    }
}

/// The box admits one child and owns its pidfd through the reap.
pub(super) struct Group {
    pub forge: u16,
    pub handover: Box<[u8]>,
    phase: Phase,
}
enum Phase {
    Spawning,
    Binding(Fd),
    Running(Fd),
    Retiring(Option<&'static str>),
}
pub(super) enum Progress {
    Submit(Op),
    Started,
    Retired(Option<&'static str>),
}
impl Group {
    pub fn spawn(forge: u16, handover: Box<[u8]>, root: Fd) -> (Self, Op) {
        let spawn = Op::Spawn {
            spawn: Box::new(Spawn {
                reach: None,
                program: PROGRAM.into(),
                args: Box::new([handover.clone()]),
                env: Box::new([]),
                root,
                dir: Box::new([]),
                pipes: Box::new([Pipe { child: READY_PIPE, way: Way::Out, parent: None }]),
            }),
        };
        (Self { forge, handover, phase: Phase::Spawning }, spawn)
    }
    pub fn running(&self) -> bool {
        matches!(self.phase, Phase::Running(_))
    }
    pub fn retire(&mut self, answer: Option<&'static str>) -> Option<Op> {
        let Phase::Running(pidfd) = self.phase else { return None };
        self.phase = Phase::Retiring(answer);
        Some(Op::Signal { pidfd, signal: Signal::Terminate, to: Target::Child, reason: Reason::Asked })
    }
    pub fn complete(&mut self, op: Op, done: Done) -> Progress {
        let op = match (&self.phase, op, done) {
            (Phase::Spawning, Op::Spawn { spawn }, Done::Spawned { pidfd, .. }) => {
                self.phase = Phase::Binding(pidfd);
                let fd = spawn.pipes.first().and_then(|pipe| pipe.parent).expect("forge readiness pipe");
                Op::PipeRead { fd, buf: Box::new([0]) }
            }
            (Phase::Binding(_), Op::PipeRead { fd, buf }, Done::Count(1)) => {
                assert_eq!(buf.as_ref(), b"1", "forge listener is ready");
                Op::Close { fd }
            }
            (Phase::Binding(pidfd), Op::Close { .. }, Done::Nothing) => {
                self.phase = Phase::Running(*pidfd);
                return Progress::Started;
            }
            (Phase::Retiring(_), Op::Signal { pidfd, .. }, Done::Nothing) => Op::Wait { pidfd, reap: false },
            (Phase::Retiring(_), Op::Wait { pidfd, reap: false }, Done::Exit(Exit::Code(0))) => {
                Op::Wait { pidfd, reap: true }
            }
            (Phase::Retiring(_), Op::Wait { pidfd, reap: true }, Done::Exit(Exit::Code(0))) => Op::Close { fd: pidfd },
            (Phase::Retiring(answer), Op::Close { .. }, Done::Nothing) => return Progress::Retired(*answer),
            (_, op, done) => panic!("forge group completion {op:?}: {done:?}"),
        };
        Progress::Submit(op)
    }
}

// A child answers readiness only after binding, and releases its sockets and
// screenplay on termination. The completed slot keeps its index, not its peer.
struct Hosted {
    peer: Option<skein_fake_peers::forge::Peer>,
    ready: Option<Fd>,
    announced: bool,
    signal: Option<Fd>,
    operations: u32,
    empty_completions: Queue<Complete>,
    empty_submissions: Queue<Submit>,
}
impl Hosted {
    fn program(spawn: &Spawn, inherited: &Inherited) -> Process<crate::Clients> {
        let [handover] = spawn.args.as_ref() else { unreachable!("numbered handover path") };
        let mut peer = stories::restart_whiteboard_forge(handover);
        peer.submissions().push(Submit { op: SIGNAL, kind: Op::ReadSignal { fd: inherited.signal } });
        let ready = inherited.pipes.iter().find(|(child, _)| *child == READY_PIPE).expect("readiness writer").1;
        Process::Other(crate::Native::Forge(Box::new(Self {
            operations: peer.operations() + 2,
            peer: Some(peer),
            ready: Some(ready),
            announced: false,
            signal: Some(inherited.signal),
            empty_completions: Queue::with_capacity(0),
            empty_submissions: Queue::with_capacity(0),
        })))
    }
}
impl Host for Hosted {
    fn iterate(&mut self, now: Time, wall: Wall) {
        let peer = self.peer.as_mut().expect("only a live child iterates");
        for _ in 0..peer.completions().len() {
            let complete = peer.completions().pop().expect("completion count");
            if complete.op != READY && complete.op != SIGNAL {
                peer.completions().push(complete);
                continue;
            }
            match (complete.op, complete.kind, complete.result.expect("forge child operation")) {
                (READY, Op::PipeWrite { fd, .. }, Done::Count(1)) => {
                    peer.submissions().push(Submit { op: READY, kind: Op::Close { fd } });
                }
                (READY, Op::Close { .. }, Done::Nothing) => self.ready = None,
                (SIGNAL, Op::ReadSignal { fd }, Done::Signalled(_)) => {
                    peer.shutdown();
                    peer.submissions().push(Submit { op: SIGNAL, kind: Op::Close { fd } });
                }
                (SIGNAL, Op::Close { .. }, Done::Nothing) => self.signal = None,
                (_, op, done) => panic!("forge child completion {op:?}: {done:?}"),
            }
        }
        peer.iterate(now, wall);
        if !self.announced && peer.address().is_some() && peer.submissions().room() > 0 {
            self.announced = true;
            let fd = self.ready.expect("readiness writer");
            peer.submissions()
                .push(Submit { op: READY, kind: Op::PipeWrite { fd, bytes: b"1".as_slice().into(), from: 0 } });
        }
        if self.ready.is_none() && self.signal.is_none() && peer.is_empty() {
            self.peer = None;
        }
    }
    fn completions(&mut self) -> &mut Queue<Complete> {
        self.peer.as_mut().map_or(&mut self.empty_completions, Host::completions)
    }
    fn submissions(&mut self) -> &mut Queue<Submit> {
        self.peer.as_mut().map_or(&mut self.empty_submissions, Host::submissions)
    }
    fn work_pending(&self, now: Time) -> bool {
        self.peer.as_ref().is_some_and(|peer| peer.work_pending(now) || (!self.announced && peer.address().is_some()))
    }
    fn next_mechanism_deadline(&self) -> Option<Time> {
        self.peer.as_ref().and_then(Host::next_mechanism_deadline)
    }
    fn next_policy_deadline(&self) -> Option<Time> {
        self.peer.as_ref().and_then(Host::next_policy_deadline)
    }
    fn is_empty(&self) -> bool {
        self.peer.is_none()
    }
    fn operations(&self) -> u32 {
        self.operations
    }
    fn exit(&self) -> Option<Exit> {
        self.is_empty().then_some(Exit::Code(0))
    }
}
