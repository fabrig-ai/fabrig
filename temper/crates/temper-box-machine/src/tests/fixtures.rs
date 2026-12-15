use crate::{
    limits,
    machine::{Input, Machine, Order},
};
use alloc::boxed::Box;
use skein_io::kernel::Exit;
use skein_lib::{Duration, List, Queue, Time, bytes};
use temper_forge_setup::{Kind, Step};
pub const PREPARE: usize = 0;
pub const FORGEJO: usize = 1;
pub const RUNNER: usize = 2;
pub const ONCE_1: usize = 3;
pub const ONCE_2: usize = 4;
pub const SERVE: usize = 5;
pub fn step(name: &[u8], kind: Kind) -> Step {
    command(name, &[], kind)
}
pub fn owned_steps() -> Box<[Step]> {
    Box::new([
        step(b"prepare", Kind::Once),
        step(b"forgejo", Kind::Long),
        step(b"runner", Kind::Long),
        step(b"once-1", Kind::Once),
        step(b"once-2", Kind::Once),
        step(b"serve", Kind::Long),
    ])
}
#[derive(Debug)]
pub struct Rig {
    pub machine: Machine,
    pub out: Queue<Order>,
    pub now: Time,
}
impl Rig {
    pub fn new(limits: &limits::Limits) -> Self {
        let machine = Machine::new(
            limits,
            &crate::layout::flatten(temper_forge_setup::Steps { always: owned_steps(), asked: Box::new([]) }),
        )
        .expect("valid limits");
        let out = Queue::uncapped();
        let mut rig = Self { machine, out, now: Time::ZERO };
        rig.machine.start(rig.now, &[], &mut rig.out);
        rig
    }
    pub fn running() -> Self {
        let mut rig = Self::new(&limits::stock());
        rig.completed(PREPARE);
        rig.started(FORGEJO);
        rig.started(RUNNER);
        rig.completed(ONCE_1);
        rig.completed(ONCE_2);
        rig.started(SERVE);
        rig.effects();
        rig
    }
    pub fn input(&mut self, input: Input) {
        self.machine.input(self.now, input, &mut self.out);
    }
    pub fn started(&mut self, step: usize) {
        self.input(Input::Started { step });
    }
    pub fn exited(&mut self, step: usize, exit: Exit) {
        self.input(Input::Exited { step, exit });
    }
    pub fn closed(&mut self, step: usize) {
        self.input(Input::Closed { step });
    }
    pub fn completed(&mut self, step: usize) {
        self.started(step);
        self.exited(step, Exit::Code(0));
        self.closed(step);
    }
    pub fn advance(&mut self, by: Duration) {
        self.now = self.now.saturating_add(by);
        self.machine.fire(self.now, &mut self.out);
    }
    pub fn terminate(&mut self) {
        self.input(Input::Terminate);
    }
    /// Policy tables inspect effects explicitly; lifecycle facts have their own
    /// full interleaved sequence tests in machine.rs.
    pub fn effects(&mut self) -> Box<[Order]> {
        take_effects(&mut self.out)
    }
    pub fn failed_long(&mut self, step: usize) {
        self.exited(step, Exit::Code(1));
        self.closed(step);
        self.effects();
    }
    pub fn restart_forgejo(&mut self) {
        self.completed(PREPARE);
        self.started(FORGEJO);
        self.effects();
    }
}

use crate::host::{Service, Settings};
use skein_fake_machine::{Machine as FakeMachine, Opened};
use skein_io::kernel::{Complete, Done, Fd, Op, ServiceSignal, Submit};
use skein_lib::{Token, Wall};
use skein_shell::Host;
use skein_sim::{Answer, Ask, Call, Config, Handle, Pid, Program, Reply, Sim};

pub fn once(name: &[u8], arguments: &[&[u8]]) -> Step {
    command(name, arguments, Kind::Once)
}
pub fn long(name: &[u8], arguments: &[&[u8]]) -> Step {
    command(name, arguments, Kind::Long)
}
pub fn link(name: &[u8], arguments: &[&[u8]]) -> Step {
    command(name, arguments, Kind::Link)
}
fn command(name: &[u8], arguments: &[&[u8]], kind: Kind) -> Step {
    let capacity = u32::try_from(arguments.len()).expect("small fixture").saturating_add(1);
    let mut args = List::with_capacity(capacity);
    for argument in arguments {
        args.push(bytes::copy_of(argument)).expect("argument slots");
    }
    args.push(bytes::copy_of(name)).expect("name last");
    Step::new(bytes::copy_of(name), args.into_boxed(), kind)
}
#[derive(Debug)]
pub struct Launch {
    pub program: Box<[u8]>,
    pub args: Box<[Box<[u8]>]>,
    pub name: Box<[u8]>,
    pub environment: Box<[Box<[u8]>]>,
    pub pipes: Box<[skein_io::kernel::Pipe]>,
    pub reach: Option<Box<skein_sim::machine::Reach>>,
    pub at: Time,
}
#[derive(Debug)]
pub struct Hosted {
    pub name: Box<[u8]>,
    pub stdio: [Option<Fd>; 3],
    pub parent_pipes: Box<[Fd]>,
    pub pid: Pid,
    pub descriptors: Box<[Fd]>,
    pub listeners: Box<[Fd]>,
    pub closed: bool,
    pub input: Option<Fd>,
    pub output: Option<Fd>,
}
/// Completions delayed at the shell boundary, grouped by ending endpoint.
#[derive(Debug)]
pub struct HeldEndings {
    // Four child pipes and the version probe.
    pub fds: [Option<Fd>; 5],
    pub exit: bool,
    pub completions: Queue<Complete>,
}
#[derive(Debug)]
#[expect(clippy::struct_excessive_bools, reason = "Independent faults held at the simulated shell boundary")]
pub struct Harness {
    pub sim: Sim,
    pub pid: Pid,
    pub service: Service,
    pub launches: List<Launch>,
    pub group_opens: List<(u16, core::net::SocketAddr, u32)>,
    pub open_groups: bool,
    pub machine: FakeMachine,
    pub signals: Fd,
    pub stderr: Fd,
    pub stdout: Fd,
    pub calls: Queue<Call>,
    pub answers: Queue<Answer>,
    pub stubborn: bool,
    pub script_owned: bool,
    pub hosted: List<Hosted>,
    pub pending: List<Token>,
    pub control_fds: List<Fd>,
    pub replies: List<Box<[u8]>>,
    pub hold_spawn: Option<Box<[u8]>>,
    pub held_spawn: Option<Call>,
    pub refuse_log: Option<Box<[u8]>>,
    pub refuse_remove: Option<Box<[u8]>>,
    pub hold_log_write: bool,
    pub held_log_write: Option<Call>,
    pub wall: Wall,
    pub terminal_writes: List<(Fd, Box<[u8]>)>,
    pub front_pipes: Option<[Fd; 3]>,
    pub stdout_bytes: List<u8>,
    pub stderr_bytes: List<u8>,
    pub hold_terminal_ack: bool,
    pub held_terminal_ack: Queue<Complete>,
    pub endings: HeldEndings,
}
pub struct Opening {
    pub parent: Option<u32>,
    pub ripgrep: Option<crate::host::Ripgrep>,
    pub link_form: crate::terminal::LinkForm,
    pub log_lines: Box<[Box<[u8]>]>,
    pub first_link: Option<crate::host::FirstLink>,
    pub front: Option<skein_lib::Secret>,
    pub after_block: Box<[u8]>,
}
impl Harness {
    pub fn new(steps: &[Step]) -> Self {
        Self::with_stubborn(steps, false)
    }
    pub fn with_stubborn(steps: &[Step], stubborn: bool) -> Self {
        Self::grouped(temper_forge_setup::Steps { always: Box::from(steps), asked: Box::new([]) }, &[], stubborn)
    }
    pub fn grouped(steps: temper_forge_setup::Steps, items: &[skein_fake_machine::Item], stubborn: bool) -> Self {
        Self::buffered(steps, items, stubborn, Config::calm().buffer)
    }
    pub fn buffered(
        steps: temper_forge_setup::Steps,
        items: &[skein_fake_machine::Item],
        stubborn: bool,
        buffer: u32,
    ) -> Self {
        Self::configured(steps, items, stubborn, buffer, &limits::stock())
    }
    pub fn configured(
        steps: temper_forge_setup::Steps,
        items: &[skein_fake_machine::Item],
        stubborn: bool,
        buffer: u32,
        limits: &limits::Limits,
    ) -> Self {
        Self::configured_echo(steps, items, stubborn, buffer, limits, crate::host::Echo::Steps)
    }
    pub fn configured_echo(
        steps: temper_forge_setup::Steps,
        items: &[skein_fake_machine::Item],
        stubborn: bool,
        buffer: u32,
        limits: &limits::Limits,
        echo: crate::host::Echo,
    ) -> Self {
        Self::opening(steps, items, stubborn, buffer, limits, echo, Box::new([]))
    }
    pub fn opening(
        steps: temper_forge_setup::Steps,
        items: &[skein_fake_machine::Item],
        stubborn: bool,
        buffer: u32,
        limits: &limits::Limits,
        echo: crate::host::Echo,
        log_lines: Box<[Box<[u8]>]>,
    ) -> Self {
        Self::with_terminal(
            steps,
            items,
            stubborn,
            buffer,
            limits,
            echo,
            Opening {
                ripgrep: None,
                parent: None,
                link_form: crate::terminal::LinkForm::Bare,
                log_lines,
                front: None,
                first_link: None,
                after_block: Box::new([]),
            },
        )
    }
    pub fn with_terminal(
        steps: temper_forge_setup::Steps,
        items: &[skein_fake_machine::Item],
        stubborn: bool,
        buffer: u32,
        limits: &limits::Limits,
        echo: crate::host::Echo,
        opening: Opening,
    ) -> Self {
        let mut machine = FakeMachine::new();
        let root = machine.lay(items);
        Self::on_disk(steps, (machine, root), stubborn, buffer, limits, echo, opening)
    }
    pub fn on_disk(
        steps: temper_forge_setup::Steps,
        (machine, opened): (FakeMachine, Opened),
        stubborn: bool,
        buffer: u32,
        limits: &limits::Limits,
        echo: crate::host::Echo,
        opening: Opening,
    ) -> Self {
        let mut config = Config::calm();
        config.buffer = buffer;
        let mut sim = Sim::new(0x12_02, config);
        let pid = sim.spawn_process();
        let signals = sim.open_signal_source(pid);
        let stdout = sim.open_inherited_write(pid);
        let stderr = sim.open_inherited_write(pid);
        let root = sim.root(pid, Handle::new(opened.raw()));
        let mut listeners = List::with_capacity(32);
        for step in &steps.always {
            open_step_listeners(&mut sim, pid, step, &mut listeners);
        }
        for group in &steps.asked {
            for (_, step) in &group.steps {
                open_step_listeners(&mut sim, pid, step, &mut listeners);
            }
        }
        let front_pipes = if opening.front.is_some() {
            Some([sim.open_inherited_read(pid), sim.open_inherited_write(pid), sim.open_inherited_write(pid)])
        } else {
            None
        };
        let front = match opening.front {
            Some(link) => {
                let [input, link_output, lines] = front_pipes.expect("front descriptors");
                Some(crate::host::Front { input, link_output, lines, link })
            }
            None => None,
        };
        let settings = Settings {
            word: b"temper".as_slice().into(),
            link_form: opening.link_form,
            log_lines: opening.log_lines,
            front,
            first_link: opening.first_link,
            ripgrep: opening.ripgrep,
            after_block: opening.after_block,
            echo,
            data: bytes::copy_of(b"/data"),
            parent: opening.parent,
            program: bytes::copy_of(b"process_fixture"),
            environment: Box::new([
                bytes::copy_of(b"HOME=/box"),
                bytes::copy_of(b"TOKEN=whole=value"),
                bytes::copy_of(b"LISTEN_FDS=99"),
                bytes::copy_of(b"LISTEN_PID=42"),
            ]),
            serve: bytes::copy_of(b"serve"),
            listeners: listeners.into_boxed(),
            root,
            signals,
            stdout,
            stderr,
        };
        let service = Service::new(limits, steps, settings).expect("valid limits");
        // Retaining completions cannot exceed the host's operation bound.
        let ending_operations = service.operations();
        Self {
            sim,
            pid,
            service,
            launches: List::uncapped(),
            open_groups: true,
            group_opens: List::with_capacity(128),
            machine,
            signals,
            stderr,
            stdout,
            calls: Queue::with_capacity(64),
            answers: Queue::with_capacity(64),
            stubborn,
            script_owned: false,
            hosted: List::uncapped(),
            pending: List::uncapped(),
            control_fds: List::with_capacity(64),
            replies: List::uncapped(),
            hold_spawn: None,
            held_spawn: None,
            refuse_log: None,
            refuse_remove: None,
            hold_log_write: false,
            held_log_write: None,
            wall: Wall::EPOCH,
            terminal_writes: List::with_capacity(4096),
            front_pipes,
            stdout_bytes: List::with_capacity(65_536),
            stderr_bytes: List::with_capacity(65_536),
            hold_terminal_ack: false,
            held_terminal_ack: Queue::with_capacity(2),
            endings: HeldEndings { fds: [None; 5], exit: false, completions: Queue::with_capacity(ending_operations) },
        }
    }
    fn answer(&mut self) {
        self.sim.calls(&mut self.calls);
        for _ in 0..self.calls.len() {
            let call = self.calls.pop().expect("counted call");
            if let Ask::Spawn { program, args, env, pipes, reach, .. } = &call.ask {
                self.launches
                    .push(Launch {
                        program: program.clone(),
                        args: args.clone(),
                        name: bytes::copy_of(child_name(args, self.script_owned)),
                        environment: env.clone(),
                        pipes: pipes.clone(),
                        reach: reach.clone(),
                        at: self.sim.now(),
                    })
                    .expect("bounded launches");
                if self.script_owned
                    || (self.stubborn
                        && (is_ripgrep(args) || fixture_arguments(args).first().expect("program").as_ref() == b"never"))
                {
                    let (_, token, _) = self.sim.hosted_spawn(call.ticket);
                    self.pending.push(token).expect("bounded hosted launches");
                }
            }
            if let Some(name) = &self.hold_spawn
                && let Ask::Spawn { args, .. } = &call.ask
                && child_name(args, self.script_owned) == name.as_ref()
            {
                assert!(self.held_spawn.is_none());
                self.held_spawn = Some(call);
                continue;
            }
            self.answer_call(call);
        }
    }
    fn answer_call(&mut self, mut call: Call) {
        if let Some(name) = &self.refuse_remove
            && let Ask::Remove { name: asked, .. } = &call.ask
            && name == asked
        {
            self.refuse_remove = None;
            self.answers.push(Answer { ticket: call.ticket, result: Err(skein_io::kernel::Error::Permission) });
            self.sim.answer(&mut self.answers);
            return;
        }
        if self.hold_log_write
            && let Ask::Write { .. } = &call.ask
        {
            assert!(self.held_log_write.is_none(), "one logger operation");
            self.held_log_write = Some(call);
            return;
        }

        if let Some(name) = &self.refuse_log
            && let Ask::Open { path, how: skein_io::kernel::OpenHow::CreateNoFollow { .. }, .. } = &call.ask
            && path.as_ref() == name.as_ref()
        {
            self.refuse_log = None;
            self.answers.push(Answer { ticket: call.ticket, result: Err(skein_io::kernel::Error::NoSpace) });
            self.sim.answer(&mut self.answers);
            return;
        }

        if let Ask::Spawn { args, reach, .. } = &mut call.ask {
            // The fake plays the wrapped service without applying its fence.
            // The recorded launch retains the reach for the world.
            *reach = None;
            *args = if self.script_owned || is_ripgrep(args) {
                Box::new([bytes::copy_of(b"never")])
            } else {
                Box::from(fixture_arguments(args))
            };
        }
        skein_fake_machine::step(&mut self.machine, call, &mut self.answers);
        if self.stubborn {
            let mut answer = self.answers.pop().expect("one answer");
            if let Ok(Reply::Program(Program::Never)) = &answer.result {
                answer.result = Ok(Reply::Program(Program::Service));
            }
            self.answers.push(answer);
        }
        self.sim.answer(&mut self.answers);
    }
    fn bind(&mut self) {
        for complete in self.service.completions().iter() {
            if self.pending.as_slice().contains(&complete.op)
                && let Ok(Done::Spawned { pidfd, .. }) = complete.result
            {
                let (pid, inherited) = self.sim.bind_service(self.pid, pidfd);
                let Op::Spawn { spawn } = &complete.kind else { panic!("hosted spawn") };
                let mut n = 0_u32;
                for pipe in &spawn.pipes {
                    match pipe.way {
                        skein_io::kernel::Way::Given(_) => n = n.checked_add(1).unwrap(),
                        skein_io::kernel::Way::In
                        | skein_io::kernel::Way::Out
                        | skein_io::kernel::Way::Null
                        | skein_io::kernel::Way::Inherit => {}
                    }
                }
                let control = n.checked_add(3).unwrap();
                let answer = control.checked_add(1).unwrap();
                let name = bytes::copy_of(child_name(&spawn.args, self.script_owned));
                let serve = name.as_ref() == b"serve";
                let mut descriptors =
                    List::with_capacity(u32::try_from(inherited.len()).unwrap().checked_add(1).unwrap());
                let mut listeners = List::with_capacity(n);
                let mut input = None;
                let mut output = None;
                let mut stdio = [None; 3];
                for (number, fd) in inherited {
                    if let Some(slot) = stdio.get_mut(usize::try_from(number).unwrap()) {
                        *slot = Some(fd);
                    }
                    if number >= 3 && number < control {
                        listeners.push(fd).unwrap();
                    }
                    if serve && number == control {
                        output = Some(fd);
                    }
                    if serve && number == answer {
                        input = Some(fd);
                    }
                    descriptors.push(fd).expect("four inherited pipes");
                }
                let mut parent_pipes = List::with_capacity(u32::try_from(spawn.pipes.len()).unwrap());
                if let Op::Spawn { spawn } = &complete.kind {
                    for pipe in &spawn.pipes {
                        if let Some(fd) = pipe.parent {
                            parent_pipes.push(fd).unwrap();
                        }
                        if serve && pipe.child == answer {
                            self.control_fds.push(pipe.parent.expect("parent pipe")).unwrap();
                        }
                    }
                }
                descriptors.push(self.sim.open_signal_source(pid)).expect("child signal source");
                self.hosted
                    .push(Hosted {
                        name,
                        stdio,
                        parent_pipes: parent_pipes.into_boxed(),
                        pid,
                        descriptors: descriptors.into_boxed(),
                        listeners: listeners.into_boxed(),
                        closed: false,
                        input,
                        output,
                    })
                    .expect("bounded hosted children");
            }
        }
    }
    fn settle_hosted(&mut self) {
        for index in 0..self.hosted.len() {
            let child = self.hosted.get_mut(index).expect("hosted index");
            if !child.closed && !self.sim.service_running(child.pid) {
                let mut submissions = Queue::with_capacity(u32::try_from(child.descriptors.len()).unwrap());
                for (index, fd) in child.descriptors.iter().enumerate() {
                    submissions.push(Submit {
                        op: Token::new(u64::try_from(index).expect("bounded descriptors")),
                        kind: Op::Close { fd: *fd },
                    });
                }
                self.sim.submit(child.pid, &mut submissions);
                let mut completions = Queue::<Complete>::with_capacity(u32::try_from(child.descriptors.len()).unwrap());
                self.sim.reap(child.pid, &mut completions);
                self.sim.assert_hosted_settled(child.pid);
                child.closed = true;
            }
        }
    }
    pub fn turn(&mut self) {
        self.sim.reap(self.pid, self.service.completions());
        for _ in 0..self.service.completions().len() {
            let complete = self.service.completions().pop().unwrap();
            if self.holds_ending(&complete) {
                self.endings.completions.push(complete);
                continue;
            }
            let mut terminal = false;
            if let Op::PipeWrite { fd, bytes, from } = &complete.kind
                && (*fd == self.stdout || *fd == self.stderr)
            {
                if !self.hold_terminal_ack
                    && let Ok(Done::Count(count)) = complete.result
                {
                    let start = usize::try_from(*from).unwrap();
                    let end = start.checked_add(usize::try_from(count).unwrap()).unwrap();
                    self.terminal_writes.push((*fd, Box::from(bytes.get(start..end).unwrap()))).unwrap();
                }
                terminal = true;
            }
            if terminal && self.hold_terminal_ack {
                self.held_terminal_ack.push(complete);
            } else {
                self.service.completions().push(complete);
            }
        }
        self.bind();
        // run_until_idle starts with a turn, and run_to_end can turn even
        // without a wakeup. Such a turn must never hide runnable host work:
        // check exactly where the real shell would still be asleep.
        let due = match self.service.next_deadline() {
            Some(at) => at <= self.sim.now(),
            None => false,
        };
        let would_wait = self.service.completions().is_empty() && !due && !self.service.work_pending(self.sim.now());
        self.service.iterate(self.sim.now(), self.wall);
        self.service.drain();
        while self.open_groups
            && let Some((forge, address)) = self.service.take_group_listener()
        {
            self.group_opens.push((forge, address, self.launches.len())).unwrap();
            let descriptor = try_listener(&mut self.sim, self.pid, address);
            self.service.group_listener_opened(forge, descriptor);
        }
        assert!(
            !would_wait || self.service.submissions().is_empty(),
            "box submitted work on a turn with no completion, due deadline or work_pending"
        );
        for submission in self.service.submissions().iter() {
            if let Op::PipeWrite { fd, bytes, from } = &submission.kind
                && self.control_fds.as_slice().contains(fd)
            {
                self.replies.push(Box::from(bytes.get(usize::try_from(*from).unwrap()..).unwrap())).unwrap();
            }
        }
        self.sim.submit(self.pid, self.service.submissions());
        for byte in self.sim.peer_drain(self.pid, self.stdout, 65_536) {
            self.stdout_bytes.push(byte).unwrap();
        }
        for byte in self.sim.peer_drain(self.pid, self.stderr, 65_536) {
            self.stderr_bytes.push(byte).unwrap();
        }
        self.answer();
        self.settle_hosted();
    }
    /// A process kill loses the service, in-flight work and children, not the disk's
    /// unsynced writes. A fresh simulator owns the replacement's descriptors.
    pub fn abandon(self) -> FakeMachine {
        self.machine.fork()
    }
    pub fn run_until_idle(&mut self) {
        for _ in 0..10_000_u32 {
            self.turn();
            if !self.service.work_pending(self.sim.now())
                && self.sim.next_due().is_none()
                && self.sim.ready(self.pid) == 0
                && !self.sim.deferred(self.pid)
            {
                return;
            }
        }
        unreachable!("box reaches its steady state");
    }
    pub fn run_to_end(&mut self) -> Exit {
        for _ in 0..10_000_u32 {
            self.turn();
            if let Some(exit) = self.service.exit() {
                return exit;
            }
            if !self.service.work_pending(self.sim.now()) {
                let due = match (self.sim.next_due(), self.service.next_deadline()) {
                    (Some(a), Some(b)) => Some(a.min(b)),
                    (a, None) | (None, a) => a,
                };
                if let Some(at) = due {
                    self.sim.advance_to(at);
                }
            }
        }
        unreachable!("box settles within bounded turns");
    }
    pub fn serve_index(&self) -> u32 {
        let mut found = None;
        for index in 0..self.hosted.len() {
            let child = self.hosted.get(index).unwrap();
            if child.output.is_some() && !child.closed {
                found = Some(index);
            }
        }
        found.expect("live hosted serve")
    }
    pub fn release_spawn(&mut self) {
        self.hold_spawn = None;
        let call = self.held_spawn.take().expect("held spawn");
        self.answer_call(call);
    }
    pub fn release_log_write(&mut self) {
        self.hold_log_write = false;
        let call = self.held_log_write.take().expect("held write");
        self.answer_call(call);
    }
    pub fn fail_log_write(&mut self) {
        self.hold_log_write = false;
        let call = self.held_log_write.take().expect("held write");
        self.answers.push(Answer { ticket: call.ticket, result: Err(skein_io::kernel::Error::NoSpace) });
        self.sim.answer(&mut self.answers);
    }
    pub fn fail_spawn(&mut self) {
        self.hold_spawn = None;
        let call = self.held_spawn.take().expect("held spawn");
        self.answers.push(Answer { ticket: call.ticket, result: Err(skein_io::kernel::Error::NotFound) });
        self.sim.answer(&mut self.answers);
    }
    pub fn ask(&mut self, line: &[u8]) {
        let child = self.hosted.get(self.serve_index()).expect("live serve");
        let mut submits = Queue::with_capacity(1);
        submits.push(Submit {
            op: Token::new(100),
            kind: Op::PipeWrite {
                fd: child.output.expect("serve requests pipe"),
                bytes: bytes::copy_of(line),
                from: 0,
            },
        });
        self.sim.submit(child.pid, &mut submits);
        let mut completes = Queue::with_capacity(1);
        self.sim.reap(child.pid, &mut completes);
        assert_eq!(completes.pop().unwrap().result, Ok(Done::Count(u32::try_from(line.len()).unwrap())));
    }
    pub fn close_requests(&mut self) {
        let index = self.serve_index();
        let fd = self.hosted.get_mut(index).expect("live serve").output.take().expect("serve requests pipe");
        self.close_child_fd(index, fd);
    }
    pub fn close_child_fd(&mut self, index: u32, fd: Fd) {
        let child = self.hosted.get_mut(index).expect("hosted child");
        let mut descriptors = List::with_capacity(u32::try_from(child.descriptors.len()).unwrap());
        for descriptor in &child.descriptors {
            if *descriptor != fd {
                descriptors.push(*descriptor).unwrap();
            }
        }
        child.descriptors = descriptors.into_boxed();
        assert_eq!(call(&mut self.sim, child.pid, Op::Close { fd }).result, Ok(Done::Nothing));
    }
    fn holds_ending(&self, complete: &Complete) -> bool {
        let fd = match complete.kind {
            Op::PipeRead { fd, .. }
            | Op::PipeWrite { fd, .. }
            | Op::Close { fd }
            | Op::Recv { fd, .. }
            | Op::Send { fd, .. }
            | Op::Connect { fd, .. } => Some(fd),
            Op::Wait { reap, .. } => return self.endings.exit && !reap,
            Op::ReapWithUsage { .. } => return false,
            Op::Socket { .. }
            | Op::Bind { .. }
            | Op::Listen { .. }
            | Op::Accept { .. }
            | Op::Shutdown { .. }
            | Op::Open { .. }
            | Op::Read { .. }
            | Op::Write { .. }
            | Op::Append { .. }
            | Op::Truncate { .. }
            | Op::Sync { .. }
            | Op::Lock { .. }
            | Op::Stat { .. }
            | Op::HardLink { .. }
            | Op::ReadLink { .. }
            | Op::Rename { .. }
            | Op::Remove { .. }
            | Op::MakeDirectory { .. }
            | Op::List { .. }
            | Op::Spawn { .. }
            | Op::Signal { .. }
            | Op::Usage
            | Op::Window { .. }
            | Op::ReadSignal { .. }
            | Op::Cancel { .. } => None,
        };
        if let Some(fd) = fd {
            return self.endings.fds.contains(&Some(fd));
        }
        false
    }
    pub fn release_endings(&mut self) {
        while let Some(complete) = self.endings.completions.pop() {
            self.service.completions().push(complete);
        }
    }
    pub fn read_reply(&mut self, most: u32) -> Box<[u8]> {
        let child = self.hosted.get(self.serve_index()).unwrap();
        self.read_pipe(child.pid, child.input.unwrap(), most)
    }
    pub fn child_index(&self, name: &[u8]) -> u32 {
        for index in (0..self.hosted.len()).rev() {
            let child = self.hosted.get(index).unwrap();
            if child.name.as_ref() == name && !child.closed {
                return index;
            }
        }
        panic!("live hosted child")
    }
    pub fn write_child(&mut self, index: u32, number: usize, data: &[u8]) {
        let child = self.hosted.get(index).unwrap();
        let mut submissions = Queue::with_capacity(1);
        submissions.push(Submit {
            op: Token::new(102),
            kind: Op::PipeWrite { fd: child.stdio[number].unwrap(), bytes: bytes::copy_of(data), from: 0 },
        });
        self.sim.submit(child.pid, &mut submissions);
        let mut completions = Queue::with_capacity(1);
        self.sim.reap(child.pid, &mut completions);
        assert_eq!(completions.pop().unwrap().result, Ok(Done::Count(u32::try_from(data.len()).unwrap())));
    }
    /// A script can write stdout even with the simulator's eight-byte pipe.
    pub fn write_stdout(&mut self, index: u32, line: &[u8]) {
        const CHUNK_BYTES: usize = 8;
        for chunk in line.chunks(CHUNK_BYTES) {
            self.write_child(index, 1, chunk);
            self.run_until_idle();
        }
    }
    pub fn read_stdin(&mut self, index: u32, most: u32) -> Box<[u8]> {
        let child = self.hosted.get(index).unwrap();
        self.read_pipe(child.pid, child.stdio[0].unwrap(), most)
    }
    fn read_pipe(&mut self, pid: Pid, fd: Fd, most: u32) -> Box<[u8]> {
        let mut submissions = Queue::with_capacity(1);
        submissions.push(Submit {
            op: Token::new(101),
            kind: Op::PipeRead { fd, buf: bytes::zeroed(usize::try_from(most).unwrap()) },
        });
        self.sim.submit(pid, &mut submissions);
        let mut completions = Queue::with_capacity(1);
        for _ in 0..10_000_u32 {
            self.sim.reap(pid, &mut completions);
            if let Some(complete) = completions.pop() {
                let Ok(Done::Count(count)) = complete.result else { panic!("reply read") };
                let Op::PipeRead { buf, .. } = complete.kind else { panic!("reply buffer") };
                return Box::from(buf.get(..usize::try_from(count).unwrap()).unwrap());
            }
            self.turn();
        }
        unreachable!("reply available within bounded turns");
    }
    pub fn reply_bytes(&self) -> Box<[u8]> {
        let mut got = List::with_capacity(65_536);
        for line in &self.replies {
            for byte in line {
                got.push(*byte).unwrap();
            }
        }
        got.into_boxed()
    }
    pub fn terminate(&mut self) {
        self.sim.deliver_service_signal(self.pid, self.signals, ServiceSignal::Terminate, None);
    }
    pub fn spawn_times(&self, name: &[u8]) -> Box<[Time]> {
        let mut times = List::with_capacity(128);
        for launch in &self.launches {
            if launch.name.as_ref() == name {
                times.push(launch.at).expect("bounded launches");
            }
        }
        times.into_boxed()
    }
    pub fn release_terminal_ack(&mut self) {
        self.hold_terminal_ack = false;
        for _ in 0..self.held_terminal_ack.len() {
            self.service.completions().push(self.held_terminal_ack.pop().unwrap());
        }
    }
    pub fn terminal_bytes(&self) -> Box<[u8]> {
        let mut bytes = List::with_capacity(65_536);
        for (_, piece) in &self.terminal_writes {
            for byte in piece {
                bytes.push(*byte).unwrap();
            }
        }
        bytes.into_boxed()
    }
    pub fn stdout(&mut self) -> Box<[u8]> {
        let bytes = bytes::copy_of(self.stdout_bytes.as_slice());
        self.stdout_bytes.clear();
        bytes
    }
    pub fn log(&mut self) -> Box<[u8]> {
        let root = self.machine.reopen_root(0);
        let fd = self.machine.open(root, b"box/logs/box.log", skein_fake_machine::How::ReadNoFollow).unwrap();
        let bytes = self.machine.read(fd, 0, 65_536).unwrap().into_boxed_slice();
        self.machine.close(fd);
        self.machine.close(root);
        bytes
    }
    pub fn stderr(&mut self) -> Box<[u8]> {
        let bytes = bytes::copy_of(self.stderr_bytes.as_slice());
        self.stderr_bytes.clear();
        bytes
    }
    pub fn contains(bytes: &[u8], needle: &[u8]) -> bool {
        for part in bytes.windows(needle.len()) {
            if part == needle {
                return true;
            }
        }
        false
    }
}

pub fn call(sim: &mut Sim, pid: Pid, op: Op) -> Complete {
    let mut submissions = Queue::with_capacity(1);
    submissions.push(Submit { op: Token::new(100), kind: op });
    sim.submit(pid, &mut submissions);
    let mut completions = Queue::with_capacity(1);
    sim.reap(pid, &mut completions);
    completions.pop().expect("calm operation completes")
}
pub fn socket(sim: &mut Sim, pid: Pid) -> Fd {
    let Ok(Done::Fd(fd)) = call(sim, pid, Op::Socket { family: skein_io::kernel::Family::Ipv4 }).result else {
        panic!("calm socket succeeds")
    };
    fd
}
fn open_step_listeners(sim: &mut Sim, pid: Pid, step: &Step, held: &mut List<(Fd, core::net::SocketAddr)>) {
    for address in step.listeners() {
        let fd = open_listener(sim, pid, *address);
        held.push((fd, *address)).unwrap();
    }
}
pub fn try_listener(sim: &mut Sim, pid: Pid, address: core::net::SocketAddr) -> Option<Fd> {
    let fd = socket(sim, pid);
    if call(sim, pid, Op::Bind { fd, addr: address }).result != Ok(Done::Bound(address)) {
        assert_eq!(call(sim, pid, Op::Close { fd }).result, Ok(Done::Nothing));
        return None;
    }
    assert_eq!(call(sim, pid, Op::Listen { fd, backlog: 4 }).result, Ok(Done::Nothing));
    Some(fd)
}
fn open_listener(sim: &mut Sim, pid: Pid, address: core::net::SocketAddr) -> Fd {
    let fd = socket(sim, pid);
    assert_eq!(call(sim, pid, Op::Bind { fd, addr: address }).result, Ok(Done::Bound(address)));
    assert_eq!(call(sim, pid, Op::Listen { fd, backlog: 4 }).result, Ok(Done::Nothing));
    fd
}

/// Effect-only view for existing policy tables, deliberately named at each use.
pub fn pop_effect(out: &mut Queue<Order>) -> Option<Order> {
    while let Some(order) = out.pop() {
        if is_effect(&order) {
            return Some(order);
        }
    }
    None
}
pub fn effects_empty(out: &Queue<Order>) -> bool {
    for order in out {
        if is_effect(order) {
            return false;
        }
    }
    true
}
pub fn take_effects(out: &mut Queue<Order>) -> Box<[Order]> {
    let mut effects = List::with_capacity(out.len());
    while let Some(order) = pop_effect(out) {
        effects.push(order).expect("counted effects");
    }
    effects.into_boxed()
}
/// Fact-only view for tests that assert lifecycle without policy effects.
pub fn take_facts(out: &mut Queue<Order>) -> Box<[crate::terminal::Fact]> {
    let mut facts = List::with_capacity(out.len());
    while let Some(order) = out.pop() {
        if let Order::Terminal { fact } = order {
            facts.push(fact).expect("counted facts");
        }
    }
    facts.into_boxed()
}

// The unchanged child read/legacy payload cap, shared by both boundary suites.
pub fn line_cap() -> Box<[u8]> {
    let mut bytes = List::with_capacity(crate::host::LINE_BYTES);
    for _ in 0..crate::host::LINE_BYTES {
        bytes.push(b'x').unwrap();
    }
    bytes.into_boxed()
}

fn is_effect(order: &Order) -> bool {
    match order {
        Order::Terminal { .. } => false,
        Order::Spawn { .. }
        | Order::Withdraw { .. }
        | Order::Hold { .. }
        | Order::Wait { .. }
        | Order::Signal { .. }
        | Order::Close { .. }
        | Order::Record { .. }
        | Order::WriteGroup { .. }
        | Order::RunRemover { .. }
        | Order::Unlink { .. }
        | Order::Say { .. }
        | Order::Source { .. } => true,
    }
}

pub fn grouped_steps() -> temper_forge_setup::Steps {
    use temper_forge_setup::{Group, Stage, Steps};
    Steps {
        always: Box::new([long(b"serve", &[b"never"])]),
        asked: Box::new([Group {
            kind: None,
            remover: None,
            label: bytes::copy_of(b"Forge 3 (Forgejo)"),
            recorded: true,
            forge: 3,
            before: 0,
            steps: Box::new([
                (Stage::Prepare, once(b"prepare 3", &[b"exit", b"0"])),
                (Stage::Run, long(b"forgejo 3", &[b"never"])),
            ]),
        }]),
    }
}

/// An asked fetch stays running until the test supplies its exit.
pub fn fetching_steps() -> temper_forge_setup::Steps {
    use temper_forge_setup::Stage;
    let mut steps = grouped_steps();
    steps.asked.get_mut(0).unwrap().steps = Box::new([
        (Stage::Fetch, once(b"fetch 3", &[b"never"])),
        (Stage::Prepare, once(b"prepare 3", &[b"exit", b"0"])),
        (Stage::Run, long(b"forgejo 3", &[b"never"])),
    ]);
    steps
}

/// One kind slot with a one-shot remover and a separate serve process.
pub fn kind_steps() -> temper_forge_setup::Steps {
    use temper_forge_setup::{FORGE_ARGUMENT, Group, Stage, Steps, machine::BoxKind};
    Steps {
        always: Box::new([long(b"serve", &[b"never"])]),
        asked: Box::new([Group {
            kind: Some(BoxKind::Fake),
            remover: Some(once(b"remove", &[b"exit", b"0", FORGE_ARGUMENT])),
            label: b"Fake".as_slice().into(),
            recorded: true,
            forge: 0,
            before: 0,
            steps: Box::new([(Stage::Run, long(b"fake-forge", &[b"never", FORGE_ARGUMENT]).listening_group())]),
        }]),
    }
}

pub const RIPGREP: &[u8] = b"fetch-ripgrep";
fn is_ripgrep(args: &[Box<[u8]>]) -> bool {
    match args {
        [command, action, ..] => command.as_ref() == b"internal" && action.as_ref() == RIPGREP,
        _ => false,
    }
}

fn child_name(args: &[Box<[u8]>], script_owned: bool) -> &[u8] {
    if is_ripgrep(args) {
        return RIPGREP;
    }
    if script_owned {
        match args {
            [command, action, ..] if command.as_ref() == b"internal" && action.as_ref() == b"serve" => action,
            [command, action, rest @ ..] if command.as_ref() == b"forge" => match action.as_ref() {
                b"fetch" | b"prepare" | b"remove" => action,
                b"run" => rest.last().expect("run target"),
                _ => panic!("unexpected owned box command: {args:?}"),
            },
            _ => panic!("unexpected owned box command: {args:?}"),
        }
    } else {
        args.last().expect("step name last")
    }
}

fn fixture_arguments(args: &[Box<[u8]>]) -> &[Box<[u8]>] {
    match args.first() {
        Some(argument) if argument.as_ref() == b"internal" => {
            args.get(8..).expect("forge-child prefix checked by the host test")
        }
        Some(_) | None => args,
    }
}

/// The world supplies each kept setup, not an application document's place.
pub fn setup_items(forge: u16, port: u16) -> Box<[skein_fake_machine::Item]> {
    with_setup(&[], temper_forge_setup::machine::BoxKind::Fake, forge, port)
}

pub fn with_setup(
    items: &[skein_fake_machine::Item],
    kind: temper_forge_setup::machine::BoxKind,
    forge: u16,
    port: u16,
) -> Box<[skein_fake_machine::Item]> {
    use temper_forge_setup::{machine, setup_file};
    let dirs = jig_protocol_config::Directories::given(b"/config", b"/data", b"/cache").unwrap();
    let setup = setup_file::chosen(kind, port, b"ada", false, &dirs).unwrap();
    let mut found = List::uncapped();
    for item in items {
        found.push(item.clone()).unwrap();
    }
    found.push(skein_fake_machine::Item::directory(&machine::directory(forge, kind))).unwrap();
    found.push(skein_fake_machine::Item::file(&setup_file::path(forge, kind), &setup_file::encode(&setup))).unwrap();
    found.into_boxed()
}

#[test]
fn a_reached_fixture_spawn_is_played_and_its_rules_are_kept() {
    use skein_io::kernel::{Reach, Rights, Rule, Spawn};
    let mut harness = Harness::new(&[]);
    let opened = harness.machine.reopen_root(0);
    let root = harness.sim.root(harness.pid, Handle::new(opened.raw()));
    let rule = Rule { root, path: b"fixture-only".as_slice().into(), rights: Rights::READ };
    let spawn = Spawn {
        program: b"process_fixture".as_slice().into(),
        args: Box::new([b"exit".as_slice().into(), b"0".as_slice().into(), b"fixture".as_slice().into()]),
        env: Box::new([]),
        root,
        dir: b".".as_slice().into(),
        pipes: Box::new([]),
        reach: Some(Box::new(Reach { abi: Reach::ABI, rules: Box::new([rule]) })),
    };
    let mut submits = Queue::with_capacity(1);
    submits.push(Submit { op: Token::new(1), kind: Op::Spawn { spawn: Box::new(spawn) } });
    harness.sim.submit(harness.pid, &mut submits);
    harness.answer();
    let launch = harness.launches.get(0).expect("recorded fixture launch");
    let reach = launch.reach.as_ref().expect("observed reach");
    let [rule] = reach.rules.as_ref() else { panic!("one rule") };
    assert_eq!(rule.path.as_ref(), b"fixture-only");
    assert_eq!(rule.rights, Rights::READ);
    assert_eq!(rule.root, Handle::new(opened.raw()));
    let mut completions = Queue::with_capacity(1);
    harness.sim.reap(harness.pid, &mut completions);
    let done = completions.pop().expect("fixture started");
    let Ok(Done::Spawned { .. }) = &done.result else { panic!("{done:?}") };
}
