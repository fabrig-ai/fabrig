//! The shipped ctl runs setup on the same simulated kernel as the native person.
use skein_io::kernel::{Complete, Done, Exit, Fd, Op, Pipe, Reason, Signal, Spawn, Submit, Target, Way};
use skein_lib::{Queue, Time, Token, Wall};
use skein_shell::Host;
use skein_world::{Inherited, StartupRoot};
use temper_client_shell_cli::{
    arguments,
    host::{Invocation, OneShot, Startup},
};
use temper_fixtures::browse;
pub const PROGRAM: &[u8] = b"/world/temper-ctl";
const OUTPUT: usize = 65_536;
const TAG: u64 = 0xfffe_0000_0000_0000;

/// The shipped native command with its pipe and connection operation provision.
pub(crate) fn program<P>(make: fn(&Spawn, &Inherited) -> P) -> skein_world::HostedProgram<P> {
    let limits = temper_client_shell_cli::limits::native();
    skein_world::HostedProgram {
        program: PROGRAM.into(),
        make,
        instances: 1,
        operations: skein_io::operations(&limits.io).expect("ctl operations") * 2 + 5,
    }
}

pub fn roots(spawn: &Spawn) -> Vec<StartupRoot> {
    let parsed =
        arguments::parse(&spawn.args[1..].iter().map(AsRef::as_ref).collect::<Vec<_>>()).expect("setup arguments");
    let mut roots = vec![StartupRoot { name: b"parent".as_slice().into(), path: b"client".as_slice().into() }];
    if let Some(path) = arguments::file_root(&parsed) {
        roots.push(StartupRoot { name: b"file_parent".as_slice().into(), path });
    }
    for (number, path) in arguments::text_files(&parsed) {
        roots.push(StartupRoot { name: format!("text-{number}").into_bytes().into(), path });
    }
    roots
}
pub fn host(spawn: &Spawn, inherited: &Inherited) -> Recorded {
    host_with_seed(spawn, inherited, crate::fixtures::SEED)
}
pub(crate) fn host_with_seed(spawn: &Spawn, inherited: &Inherited, seed: u64) -> Recorded {
    crate::m15::observer::process(crate::m15::observer::Role::Ctl, inherited, b"client");
    let parsed =
        arguments::parse(&spawn.args[1..].iter().map(AsRef::as_ref).collect::<Vec<_>>()).expect("setup arguments");
    let pipe = |number| inherited.pipes.iter().find(|(child, _)| *child == number).expect("standard pipe").1;
    let files = inherited
        .roots
        .iter()
        .filter_map(|(name, fd)| {
            name.strip_prefix(b"text-").map(|number| {
                (std::str::from_utf8(number).expect("text argument").parse().expect("text argument"), *fd)
            })
        })
        .collect();
    let host = OneShot::with_text_files(
        Invocation {
            directory: Some(
                spawn.args[0].strip_prefix(b"/client/").expect("caller directory under client root").into(),
            ),
            parsed,
        },
        Startup {
            parent: Some(inherited.roots[0].1),
            file_parent: inherited.roots.iter().find(|(name, _)| name.as_ref() == b"file_parent").map(|(_, fd)| *fd),
            stdin: pipe(0),
            stdout: pipe(1),
            stderr: pipe(2),
            signals: inherited.signal,
            user: 1000,
            seed,
        },
        files,
    )
    .expect("shipped ctl limits");
    Recorded {
        host,
        wire: if crate::m15::observer::enabled() && spawn.args.get(1).is_none_or(|word| word.as_ref() != b"sign-in") {
            crate::referee::client::Wire::capturing()
        } else {
            crate::referee::client::Wire::default()
        },
        seen: 0,
        observe: false,
        sign_in: spawn.args.get(1).is_some_and(|word| word.as_ref() == b"sign-in"),
        answer_cut: None,
    }
}

pub(crate) struct Command {
    pub words: Vec<Box<[u8]>>,
    pub input: Box<[u8]>,
    invocation: Call,
}
enum Call {
    Ctl,
    Browse(usize),
    Interactive { program: &'static [u8], directory: &'static [u8] },
}
impl Command {
    pub(crate) fn browse(answer: usize) -> Self {
        Self { words: Vec::new(), input: Box::default(), invocation: Call::Browse(answer) }
    }
    pub(crate) fn new(words: &[&[u8]]) -> Self {
        Self { words: words.iter().map(|word| (*word).into()).collect(), input: Box::default(), invocation: Call::Ctl }
    }
    pub(crate) fn sign_in(link: &[u8]) -> Self {
        let mut sign_in = Self::new(&[b"sign-in", b"-"]);
        sign_in.input = link.into();
        sign_in
    }
    pub(crate) fn interactive(program: &'static [u8], directory: &'static [u8], words: Vec<Box<[u8]>>) -> Self {
        Self { words, input: Box::default(), invocation: Call::Interactive { program, directory } }
    }
}
#[derive(Debug)]
pub struct Answer {
    pub output: Vec<u8>,
    pub error: Vec<u8>,
    pub exit: Exit,
}
pub(crate) struct Caller {
    root: Fd,
    directory: Box<[u8]>,
    close_root: Option<Fd>,
    expected: Option<Exit>,
    browser: Option<browse::Browser>,
    input: Option<Box<[u8]>>,
    stdin: Option<Fd>,
    pub commands: std::collections::VecDeque<Command>,
    pub answers: Vec<Answer>,
    pub browsed: Vec<browse::Browsed>,
    // The referee consumes new answers and interactive output before the next host turn.
    observation_ready: Option<()>,
    pub closed: bool,
    started: bool,
    pidfd: Option<Fd>,
    pending: u32,
    serial: u64,
    stdout: Option<Fd>,
    exit: Option<Exit>,
    output: Vec<u8>,
    error: Vec<u8>,
    finished: bool,
    completions: Queue<Complete>,
    submissions: Queue<Submit>,
}
impl Caller {
    pub(crate) fn scripted_restartable(inherited: &Inherited) -> Self {
        Self::scripted_restartable_at(inherited, b"/client/private")
    }
    pub(crate) fn scripted_restartable_at(inherited: &Inherited, directory: &[u8]) -> Self {
        let mut caller = Self::at_directory(inherited.roots[0].1, directory);
        caller.submit(Op::Close { fd: inherited.signal });
        for (_, fd) in inherited.roots.iter().skip(1) {
            caller.submit(Op::Close { fd: *fd });
        }
        caller
    }
    pub(crate) fn restartable(inherited: &Inherited) -> Self {
        let mut caller = Self::oracle(inherited.roots[0].1);
        caller.submit(Op::Close { fd: inherited.signal });
        caller
    }

    pub(crate) fn owns(token: Token) -> bool {
        token.raw() & TAG == TAG
    }
    pub(crate) fn new(root: Fd, link: &[u8], hooked: bool) -> Self {
        let mut caller = Self::scripted(root);
        caller.setup(link, hooked);
        caller.closed = true;
        caller.close_root = None;
        caller.expected = Some(Exit::Code(0));
        caller
    }
    /// Ask the walk's change directly, on the sign-in the person's client already saved.
    pub(crate) fn start_change(root: Fd, words: &[u8]) -> Self {
        let mut caller = Self::scripted(root);
        caller.commands.push_back(Command::new(&[
            b"work",
            b"start",
            b"--project",
            b"1",
            b"--way",
            b"change",
            b"--as-allowed",
            b"--key",
            b"walk-change",
            words,
            b"--json",
        ]));
        caller.closed = true;
        caller.close_root = None;
        caller.expected = Some(Exit::Code(0));
        caller
    }
    pub(crate) fn setup_forge(&mut self, link: &[u8], adopt: bool) {
        self.setup(link, !adopt);
        if adopt {
            self.commands.push_back(Command::new(&[
                b"repository",
                b"adopt",
                b"--project",
                b"1",
                b"--owner",
                b"acme",
                b"--name",
                b"app",
                b"--landing",
                b"main",
                b"--key",
                b"adopt-app",
            ]));
        }
        self.closed = true;
    }
    fn setup(&mut self, link: &[u8], hooked: bool) {
        let words: &[&[u8]] = if crate::stories::held_change() && !crate::stories::first_start() {
            &[b"settings", b"show", b"--json"]
        } else {
            &[b"settings", b"apply", b"/setup/settings.json", b"--against", b"1", b"--key", b"world-settings"]
        };
        if crate::stories::held_change() && !crate::stories::first_start() {
            self.commands.push_back(Command::new(&[b"sign-out"]));
        }
        self.commands.push_back(Command::sign_in(link));
        if crate::stories::held_change() && crate::stories::first_start() {
            self.commands.push_back(Command::new(&[b"deployment", b"budgets", b"on", b"--key", b"world-budgets"]));
        }
        if crate::stories::first_start() {
            let (kind, file): (&[u8], &[u8]) =
                if hooked { (b"forgejo", b"/setup/forge.tokens") } else { (b"forgejo-admin", b"/setup/admin.token") };
            self.commands.push_back(Command::new(&[
                b"forge",
                b"connect",
                kind,
                file,
                b"--api",
                b"127.0.0.1:3000",
                b"--git",
                b"http://127.0.0.1:3000",
                b"--key",
                b"world-forge",
            ]));
            self.commands.push_back(Command::new(&[b"forge", b"list", b"--until", b"connected:1"]));
        }
        // The first start's forge list above already waited for the connection.
        if crate::stories::needs_settings() || crate::stories::held_change() && !crate::stories::first_start() {
            self.commands.push_back(Command::new(words));
        }
    }
    pub(crate) fn oracle(root: Fd) -> Self {
        let mut caller = Self::scripted(root);
        caller.directory = b"/client/oracle-private".as_slice().into();
        caller
    }
    pub(crate) fn scripted(root: Fd) -> Self {
        Self {
            root,
            directory: b"/client/private".as_slice().into(),
            close_root: Some(root),
            expected: None,
            browser: None,
            input: None,
            stdin: None,
            commands: std::collections::VecDeque::new(),
            answers: Vec::new(),
            browsed: Vec::new(),
            observation_ready: None,
            closed: false,
            started: false,
            pidfd: None,
            pending: 0,
            serial: 0,
            stdout: None,
            exit: None,
            output: Vec::with_capacity(OUTPUT),
            error: Vec::with_capacity(OUTPUT),
            finished: false,
            completions: Queue::with_capacity(32),
            submissions: Queue::with_capacity(32),
        }
    }
    fn submit(&mut self, kind: Op) {
        self.serial += 1;
        self.pending += 1;
        self.submissions.push(Submit { op: Token::new(TAG | self.serial), kind });
    }
    fn read(&mut self, fd: Fd) {
        self.submit(Op::PipeRead { fd, buf: vec![0; 4096].into_boxed_slice() });
    }
    fn write(&mut self, fd: Fd, bytes: Box<[u8]>, from: u32) {
        if from as usize == bytes.len() {
            if self.stdin != Some(fd) {
                self.submit(Op::Close { fd });
            }
        } else {
            self.submit(Op::PipeWrite { fd, bytes, from });
        }
    }
}
impl Caller {
    fn launch(&mut self, command: Command) {
        let (program, directory, pipes) = match command.invocation {
            Call::Ctl => {
                self.input = Some(command.input);
                (PROGRAM, self.directory.clone(), &[(0, Way::In), (1, Way::Out), (2, Way::Out)][..])
            }
            Call::Interactive { program, directory } => (program, directory.into(), &[(0, Way::In), (1, Way::Out)][..]),
            Call::Browse(answer) => {
                let browser = browse::Browser::new(answer, &self.answers[answer].output);
                assert_eq!(browser.seen.call, answer, "browser follows its named call");
                let kind = browser.start();
                self.browser = Some(browser);
                self.started = true;
                self.submit(kind);
                return;
            }
        };
        let mut words = vec![directory];
        words.extend(command.words);
        self.started = true;
        self.submit(Op::Spawn {
            spawn: Box::new(Spawn {
                reach: None,
                program: program.into(),
                args: words.into_boxed_slice(),
                env: Box::new([]),
                root: self.root,
                dir: Box::new([]),
                pipes: pipes.iter().map(|&(child, way)| Pipe { child, way, parent: None }).collect(),
            }),
        });
    }

    pub(crate) fn output(&self) -> &[u8] {
        &self.output
    }

    /// Type into the interactive child; keep its input open until it has exited.
    pub(crate) fn type_line(&mut self, line: &[u8]) -> Result<(), String> {
        let fd = self.stdin.ok_or_else(|| String::from("interactive stdin is not open"))?;
        self.write(fd, line.into(), 0);
        Ok(())
    }
}

impl Host for Caller {
    fn iterate(&mut self, _now: Time, _wall: Wall) {
        self.observation_ready = None;
        while let Some(complete) = self.completions.pop() {
            self.pending -= 1;
            if let Some(browser) = &mut self.browser {
                let next = browser.complete(complete);
                if browser.done {
                    let seen = self.browser.take().expect("finished visit").seen;
                    self.output.clone_from(&seen.body);
                    self.browsed.push(seen);
                    self.exit = Some(Exit::Code(0));
                }
                if let Some(kind) = next {
                    self.submit(kind);
                }
                continue;
            }
            match (complete.kind, complete.result.expect("ctl setup operation")) {
                (Op::Spawn { spawn }, Done::Spawned { pidfd, .. }) => {
                    self.pidfd = Some(pidfd);
                    for pipe in spawn.pipes {
                        let fd = pipe.parent.expect("parent pipe");
                        match pipe.child {
                            0 => {
                                if let Some(bytes) = self.input.take() {
                                    self.write(fd, bytes, 0);
                                } else {
                                    self.stdin = Some(fd);
                                }
                            }
                            1 => {
                                self.stdout = Some(fd);
                                self.read(fd);
                            }
                            2 => self.read(fd),
                            _ => panic!("standard setup pipe"),
                        }
                    }
                }
                (Op::PipeWrite { fd, bytes, from }, Done::Count(count)) => self.write(fd, bytes, from + count),
                (Op::PipeRead { fd, buf }, Done::Count(count)) => {
                    if count == 0 {
                        self.submit(Op::Close { fd });
                    } else {
                        let bytes = if self.stdout == Some(fd) { &mut self.output } else { &mut self.error };
                        assert!(bytes.len() + count as usize <= OUTPUT, "bounded ctl setup output");
                        bytes.extend_from_slice(&buf[..count as usize]);
                        if self.stdin.is_some() {
                            self.observation_ready = Some(());
                        }
                        self.read(fd);
                    }
                }
                (Op::Wait { pidfd, reap: false }, Done::Exit(_)) => self.submit(Op::Wait { pidfd, reap: true }),
                (Op::Wait { pidfd, reap: true }, Done::Exit(exit)) => {
                    self.exit = Some(exit);
                    self.submit(Op::Close { fd: pidfd });
                    if let Some(fd) = self.stdin.take() {
                        self.submit(Op::Close { fd });
                    }
                }
                (Op::Close { .. } | Op::Signal { .. }, Done::Nothing) => {}
                (op, done) => panic!("setup completion {op:?}: {done:?}"),
            }
        }
        if self.pending != 0 || self.finished {
            return;
        }
        if let Some(pidfd) = self.pidfd.take() {
            self.submit(Op::Wait { pidfd, reap: false });
            return;
        }
        if self.started {
            self.answers.push(Answer {
                output: std::mem::take(&mut self.output),
                error: std::mem::take(&mut self.error),
                exit: self.exit.take().expect("ctl exit"),
            });
            self.started = false;
            self.observation_ready = Some(());
        }
        let Some(command) = self.commands.pop_front() else {
            if self.closed
                && let Some(fd) = self.close_root.take()
            {
                self.submit(Op::Close { fd });
            } else {
                self.finished = self.closed;
            }
            return;
        };
        self.launch(command);
    }
    fn completions(&mut self) -> &mut Queue<Complete> {
        &mut self.completions
    }
    fn submissions(&mut self) -> &mut Queue<Submit> {
        &mut self.submissions
    }
    fn work_pending(&self, _now: Time) -> bool {
        self.observation_ready.is_some()
            || !self.completions.is_empty()
            || !self.submissions.is_empty()
            || (!self.finished && self.pending == 0 && (self.started || self.closed || !self.commands.is_empty()))
    }
    fn next_mechanism_deadline(&self) -> Option<Time> {
        None
    }
    fn next_policy_deadline(&self) -> Option<Time> {
        None
    }
    fn is_empty(&self) -> bool {
        if self.finished
            && let Some(expected) = self.expected
        {
            assert!(
                self.answers.iter().all(|answer| answer.exit == expected),
                "ctl setup accepted: {:?}",
                self.answers
            );
        }
        self.finished && self.submissions.is_empty() && self.completions.is_empty()
    }
    fn operations(&self) -> u32 {
        32
    }
}

/// Observe the sign-in bytes on the wire before starting the native person on its saved token.
pub(crate) struct Recorded {
    host: OneShot,
    wire: crate::referee::client::Wire,
    seen: usize,
    observe: bool,
    sign_in: bool,
    answer_cut: Option<AnswerCut>,
}

/// Hold the response to this ctl's named POST at its receive boundary. The
/// referee kills the child rather than returning the held bytes to the tools.
#[derive(Default)]
struct AnswerCut {
    socket: Option<Fd>,
    held: Option<Complete>,
}
impl AnswerCut {
    fn hold(&mut self, completions: &mut Queue<Complete>) {
        let count = completions.len();
        for _ in 0..count {
            let complete = completions.pop().expect("completion in batch");
            match (&complete.kind, &complete.result) {
                (Op::Send { fd, bytes, from: 0 }, Ok(Done::Count(_)))
                    if bytes.starts_with(b"POST /jig/v1/request ") =>
                {
                    assert!(self.socket.replace(*fd).is_none(), "one named request on the cut caller");
                }
                (Op::Recv { fd, .. }, Ok(Done::Count(n))) if self.socket == Some(*fd) && *n > 0 => {
                    assert!(self.held.replace(complete).is_none(), "receive remains held until the child is killed");
                    continue;
                }
                _ => {}
            }
            completions.push(complete);
        }
    }
}
impl Host for Recorded {
    fn iterate(&mut self, now: Time, wall: Wall) {
        if let Some(cut) = &mut self.answer_cut {
            cut.hold(self.host.completions());
        }
        for complete in self.host.completions().iter() {
            if self.sign_in || self.observe || crate::m15::observer::enabled() {
                self.wire.complete(complete);
            }
        }
        for event in &self.wire.received[self.seen..] {
            if let crate::referee::client::Received::SignedIn(party) = event {
                crate::world::setup_signed(*party);
            }
        }
        self.seen = self.wire.received.len();
        self.host.iterate(now, wall);
    }
    fn completions(&mut self) -> &mut Queue<Complete> {
        self.host.completions()
    }
    fn submissions(&mut self) -> &mut Queue<Submit> {
        self.host.submissions()
    }
    fn work_pending(&self, now: Time) -> bool {
        self.host.work_pending(now)
    }
    fn next_mechanism_deadline(&self) -> Option<Time> {
        self.host.next_mechanism_deadline()
    }
    fn next_policy_deadline(&self) -> Option<Time> {
        self.host.next_policy_deadline()
    }
    fn is_empty(&self) -> bool {
        self.host.is_empty()
    }
    fn operations(&self) -> u32 {
        self.host.operations()
    }
    fn exit(&self) -> Option<Exit> {
        self.host.exit()
    }
}

impl Caller {
    /// A new client's own sign-in directory on the same simulated disk.
    pub(crate) fn at_directory(root: Fd, directory: &[u8]) -> Self {
        let mut caller = Self::scripted(root);
        caller.directory = directory.into();
        caller
    }
}

impl Caller {
    pub(crate) fn sign_in(&mut self, link: &[u8]) {
        self.commands.push_back(Command::sign_in(link));
    }

    pub(crate) fn kill_child(&mut self) {
        let pidfd = self.pidfd.expect("active ctl before the answer");
        self.submit(Op::Signal { pidfd, signal: Signal::Kill, to: Target::Child, reason: Reason::Asked });
    }

    pub(crate) fn pending_answer(&self) -> String {
        format!(
            "exit={:?}, pending={}, stdout={}, stderr={}",
            self.exit,
            self.pending,
            String::from_utf8_lossy(&self.output),
            String::from_utf8_lossy(&self.error)
        )
    }
}

impl Recorded {
    pub(crate) fn with_answer_cut(mut self) -> Self {
        self.answer_cut = Some(AnswerCut::default());
        self
    }

    pub(crate) fn answer_held(&self) -> bool {
        self.answer_cut.as_ref().is_some_and(|cut| cut.held.is_some())
    }

    pub(crate) fn signed_party(&self) -> Option<u64> {
        self.wire.received.iter().find_map(|event| match event {
            crate::referee::client::Received::SignedIn(party) => Some(*party),
            _ => None,
        })
    }

    /// Decode this call's wire receipts for the story's referee, not the capture log.
    pub(crate) fn observing(mut self) -> Self {
        self.wire = crate::referee::client::Wire::default();
        self.observe = true;
        self
    }

    pub(crate) fn receipts(&self) -> Option<&crate::referee::client::Wire> {
        self.observe.then_some(&self.wire)
    }

    /// Keep wire bytes while the incident's referee checks terminal answers.
    pub(crate) fn capturing(mut self) -> Self {
        self.wire = crate::referee::client::Wire::capturing();
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_wakes_the_referee_without_waiting_for_a_timer() {
        let mut caller = Caller::scripted(Fd::new(3));
        // The command's pipes and pidfd have all closed in this host turn.
        caller.started = true;
        caller.exit = Some(Exit::Code(0));
        caller.iterate(Time::ZERO, Wall::EPOCH);
        assert_eq!(caller.answers.len(), 1);
        assert!(caller.work_pending(Time::ZERO), "publishing an answer owes the referee a turn");
        caller.iterate(Time::ZERO, Wall::EPOCH);
        assert!(!caller.work_pending(Time::ZERO), "one referee turn does not become a busy loop");
    }
}
