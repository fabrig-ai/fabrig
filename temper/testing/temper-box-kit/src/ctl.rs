//! Executable calls beside serve, with every descriptor on one real ring.
//! temper/docs/design/testing/process-tier.md.
mod member;
use super::{Ended, Process, WITHIN, patience::Patience};
use skein_io::kernel::{Complete, Done, Error, Exit, Fd, Op, Pipe, Signal, Spawn, Submit, Target, Way};
use skein_lib::{Duration, Queue, Time, Token, Wall};
use skein_shell::{Clock, Host};
use skein_world::{Referee, end_to_end::Streams, real};
use std::{
    collections::VecDeque,
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
};
use temper_real_loop_world::calls::ReadCondition;

// The service's output bound also holds `temper ctl help` whole, the page ctl then the tools (11,285 bytes).
const OUTPUT: usize = 65_536;
const MEMBER: u64 = 1 << 63;
const LINK: Token = Token::new(0);
const SPAWN: Token = Token::new(2);
const WRITE: Token = Token::new(3);
const STDOUT: Token = Token::new(4);
const STDERR: Token = Token::new(5);
const WAIT: Token = Token::new(6);
const REAP: Token = Token::new(7);
const CUT: Token = Token::new(8);
const CANCEL: Token = Token::new(9);
const STARTED: u64 = 1 << 31;
const OWN_CLOSE: u64 = 1 << 32;
// Poll pending promptly without holding up the interrupted call.
const PACE: Duration = Duration::from_millis(100);
// The shared engine document gives the native person's project number one.
pub const PROJECT: &str = "1";

/// ctl's result keeps the full merge id after any pull request identity (client/ctl/results.md, 1).
#[must_use]
pub fn landed_result(task: &str) -> (&str, &str) {
    check_landed_result(task).unwrap_or_else(|why| panic!("{why}"))
}
pub fn check_landed_result(task: &str) -> Result<(&str, &str), String> {
    let line = task.lines().find(|line| line.starts_with("result: Landed · ")).ok_or("landed result line")?;
    let (_, merge) = line.split_once("merge commit ").ok_or("landed merge id")?;
    if merge.len() != 40 || !merge.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(format!("full merge id: {line}"));
    }
    Ok((line, merge))
}

#[derive(Clone)]
pub enum Stdin {
    Nothing,
    Link,
}
#[derive(Clone)]
pub struct Call {
    arguments: Vec<Box<[u8]>>,
    program: Option<PathBuf>,
    ctl_program: Option<PathBuf>,
    stdin: Stdin,
    directory: bool,
    client: Option<Box<[u8]>>,
}
impl Call {
    #[must_use]
    pub fn arguments(&self) -> &[Box<[u8]>] {
        &self.arguments
    }

    /// The executable of a direct command, rather than a ctl call.
    #[must_use]
    pub fn program(&self) -> Option<&Path> {
        self.program.as_deref()
    }

    #[must_use]
    pub fn new(arguments: &[&str]) -> Self {
        Self {
            arguments: arguments.iter().map(|word| word.as_bytes().into()).collect(),
            program: None,
            ctl_program: None,
            stdin: Stdin::Nothing,
            directory: true,
            client: None,
        }
    }
    /// Run a supervised executable with the same capture and drainage as ctl.
    #[must_use]
    pub fn command(program: &Path, arguments: &[&str]) -> Self {
        Self { program: Some(program.into()), directory: false, ..Self::new(arguments) }
    }
    /// Run the call by another binary's `ctl`, as the deployment's client runs it
    /// (protocol/binaries.md).
    #[must_use]
    pub fn by(self, program: &Path) -> Self {
        Self { ctl_program: Some(program.into()), ..self }
    }
    #[must_use]
    pub fn json(mut self) -> Self {
        self.arguments.push(b"--json".as_slice().into());
        self
    }
    #[must_use]
    pub fn bare(arguments: &[&str]) -> Self {
        Self { directory: false, ..Self::new(arguments) }
    }
    #[must_use]
    pub fn in_directory(self, name: &str) -> Self {
        Self { client: Some(name.as_bytes().into()), ..self }
    }
    /// Wait for a standing offer on a copy chat.
    #[must_use]
    pub fn wait_for_offer(chat: &str) -> Self {
        Self::new(&["task", "show", chat, "--until", "offered", "--json"])
    }
    /// Accept the first offer using the person's available budget.
    #[must_use]
    pub fn accept_first_offer(chat: &str, key: &str) -> Self {
        Self::new(&["task", "accept", chat, "1", "--as-allowed", "--key", key, "--json"])
    }
    #[must_use]
    pub fn sign_in() -> Self {
        Self { stdin: Stdin::Link, ..Self::new(&["sign-in", "-"]) }
    }
}
pub type NextCall = Box<dyn FnOnce(&[Ended]) -> Call>;
pub type MaybeCall = Box<dyn FnOnce(&[Ended]) -> Option<Call>>;
pub type BoxCall = Box<dyn FnOnce(&[u8]) -> Call>;
pub enum Step {
    Mark(&'static str),
    /// Wait for bytes in the box's captured stderr; requires a box referee.
    Stderr(&'static [u8]),
    /// Run the box's printed program-login command outside ctl, with its Model-step name.
    ProgramLogin(&'static str),
    Run(Call),
    /// Follow the previous call's printed address on the box referee's visitor.
    Visit,
    /// Form a dependent call from the completed calls' documents.
    Then(NextCall),
    /// Form a dependent call only when the completed reads require one.
    ThenIf(MaybeCall),
    /// Form an installed-box story's call from its captured opening lines.
    ThenBox(BoxCall),
    Start(Call),
    Join,
    Until(Call, &'static [u8]),
    UntilMatching(Call, ReadCondition),
    /// Establish a child's existence without recording a call in the story's results.
    TaskExists {
        project: u64,
        parent: u64,
        task: u64,
    },
    /// Resolve a project by name through ctl's me read before waiting for its child.
    TaskExistsIn {
        project: &'static str,
        parent: u64,
        task: u64,
    },
    Cut,
    Pause,
    Resume,
    NextLink,
    /// Cleanly stop the supervised engine while a started ctl remains live.
    RestartEngine,
    /// Release a scripted response after observing the pending review.
    ReleaseLlm {
        name: &'static [u8],
        cue: &'static [u8],
    },
    /// Provision a service with only a project member role through jig.
    Member {
        scratch: PathBuf,
        directory: &'static str,
    },
    /// Provision a distinct service party with the project's maintainer role.
    Maintainer {
        scratch: PathBuf,
        directory: &'static str,
        project: u32,
    },
    /// Make a project from the owner's changed policy 1 through the public client wire.
    Project {
        scratch: PathBuf,
        client: PathBuf,
        name: &'static str,
        number: u32,
    },
    Open {
        directory: &'static str,
        until: Option<&'static [u8]>,
    },
}
pub struct Story<'a> {
    scratch: &'a Path,
    steps: Vec<Step>,
    forgejo: Option<u32>,
    measured: bool,
    tokens: Vec<String>,
}
impl<'a> Story<'a> {
    /// Bound each new story step, retaining its wall-time window and token observations.
    #[must_use]
    pub fn measured(mut self, tokens: &[&str]) -> Self {
        self.measured = true;
        self.tokens = tokens.iter().map(|name| (*name).into()).collect();
        self
    }
    #[must_use]
    pub fn new(scratch: &'a Path, steps: Vec<Step>) -> Self {
        Self { scratch, steps, forgejo: None, measured: false, tokens: Vec::new() }
    }
    #[must_use]
    pub fn on(scratch: &'a Path, forgejo: &super::forgejo::Throwaway, steps: Vec<Step>) -> Self {
        Self { scratch, steps, forgejo: Some(forgejo.pid()), measured: false, tokens: Vec::new() }
    }
}
pub struct Seen {
    pub calls: Vec<Ended>,
    pub serve: Ended,
    pub mismatches: Vec<String>,
    pub spans: Vec<(Wall, Wall)>,
    /// The call that requested a replacement link through the step that waited for it.
    pub link_spans: Vec<(Wall, Wall)>,
    /// Token modes after each call, in the order passed to `Story::measured`.
    pub tokens: Vec<Vec<Option<u32>>>,
}

enum Input {
    Eof,
    Hold,
    After(&'static [u8]),
}
#[derive(PartialEq, Eq)]
enum CallKind {
    Ordinary,
    Adoption,
}
struct Child {
    kind: CallKind,
    base: u64,
    pidfd: Option<Fd>,
    pipes: [Option<Fd>; 3],
    input: Vec<u8>,
    written: usize,
    writing: bool,
    reading: [bool; 2],
    waiting: bool,
    closing: u32,
    ended: Ended,
    cancelled: bool,
    signals: u32,
    typing: Input,
}
impl Child {
    fn new(input: Vec<u8>, base: u64) -> Self {
        Self {
            kind: CallKind::Ordinary,
            base,
            pidfd: None,
            pipes: [None; 3],
            input,
            written: 0,
            writing: false,
            reading: [false; 2],
            waiting: false,
            closing: 0,
            ended: Ended { exit: None, stdout: Vec::new(), stderr: Vec::new() },
            cancelled: false,
            signals: 0,
            typing: Input::Eof,
        }
    }
    fn token(&self, token: Token) -> Token {
        Token::new(self.base + token.raw())
    }
    fn close(&mut self, fd: Fd, submit: &mut Queue<Submit>) {
        self.closing += 1;
        submit.push(Submit {
            op: self.token(Token::new(100 + u64::try_from(fd.raw()).expect("descriptor"))),
            kind: Op::Close { fd },
        });
    }
    fn completed(&mut self, complete: Complete, submit: &mut Queue<Submit>, cancelling: bool) {
        let cancelling = cancelling || self.cancelled;
        if complete.op == self.token(CANCEL) || cancelling && complete.op == self.token(CUT) {
            assert!(
                matches!(complete.result, Ok(_) | Err(Error::NotFound | Error::Other(3))),
                "ctl cancellation signal"
            );
            self.signals -= 1;
            return;
        }
        if cancelling && complete.op == self.token(WRITE) && complete.result.is_err() {
            self.writing = false;
            self.written = self.input.len();
            return;
        }
        let done = complete.result.expect("ctl operation succeeds");
        match Token::new(complete.op.raw() - self.base) {
            SPAWN => {
                let (Done::Spawned { pidfd, .. }, Op::Spawn { spawn }) = (done, complete.kind) else {
                    panic!("spawned ctl")
                };
                self.pidfd = Some(pidfd);
                for (slot, pipe) in self.pipes.iter_mut().zip(spawn.pipes) {
                    *slot = pipe.parent;
                }
            }
            op if op.raw() >= 100 => self.closing -= 1,
            WRITE => {
                let Done::Count(count) = done else { panic!("stdin write count") };
                self.writing = false;
                self.written += usize::try_from(count).expect("bounded write");
            }
            STDOUT | STDERR => {
                let index = usize::from(complete.op == self.token(STDERR));
                self.reading[index] = false;
                let (Done::Count(count), Op::PipeRead { buf, .. }) = (done, complete.kind) else {
                    panic!("ctl pipe read")
                };
                let bytes = if index == 0 { &mut self.ended.stdout } else { &mut self.ended.stderr };
                bytes.extend_from_slice(&buf[..usize::try_from(count).expect("bounded read")]);
                assert!(bytes.len() <= OUTPUT, "bounded ctl output");
                if count == 0 {
                    let fd = self.pipes[index + 1].take().expect("output pipe");
                    self.close(fd, submit);
                }
            }
            WAIT => {
                let Done::Exit(exit) = done else { panic!("ctl exit") };
                self.ended.exit = Some(exit);
                submit.push(Submit {
                    op: self.token(REAP),
                    kind: Op::Wait { pidfd: self.pidfd.expect("ctl pidfd"), reap: true },
                });
            }
            REAP => {
                let fd = self.pidfd.take().expect("reaped ctl pidfd");
                self.close(fd, submit);
            }
            CUT => self.signals -= 1,
            _ => panic!("ctl operation token"),
        }
    }
    fn drive(&mut self, submit: &mut Queue<Submit>, cancelling: bool) {
        if self.pidfd.is_none() {
            return;
        }
        if cancelling && !self.cancelled && self.ended.exit.is_none() {
            self.cancelled = true;
            self.signals += 1;
            submit.push(Submit {
                op: self.token(CANCEL),
                kind: Op::Signal {
                    pidfd: self.pidfd.expect("ctl pidfd"),
                    signal: Signal::Kill,
                    to: Target::Child,
                    reason: skein_io::kernel::Reason::Cancelled,
                },
            });
        }
        if let Input::After(words) = self.typing
            && skein_lib::bytes::find(&self.ended.stdout, words).is_some()
        {
            self.typing = Input::Eof;
            self.input = b"q\n".to_vec();
        }
        if self.pipes[1..].iter().all(Option::is_none) || cancelling {
            self.typing = Input::Eof;
        }
        if !self.writing
            && matches!(self.typing, Input::Eof)
            && let Some(fd) = self.pipes[0]
        {
            if self.written == self.input.len() {
                self.pipes[0] = None;
                self.close(fd, submit);
            } else {
                self.writing = true;
                submit.push(Submit {
                    op: self.token(WRITE),
                    kind: Op::PipeWrite { fd, bytes: self.input[self.written..].into(), from: 0 },
                });
            }
        }
        for (index, op) in [STDOUT, STDERR].into_iter().enumerate() {
            if !self.reading[index]
                && let Some(fd) = self.pipes[index + 1]
            {
                self.reading[index] = true;
                submit.push(Submit {
                    op: self.token(op),
                    kind: Op::PipeRead { fd, buf: vec![0; 4096].into_boxed_slice() },
                });
            }
        }
        if self.pipes.iter().all(Option::is_none) && !self.waiting {
            self.waiting = true;
            submit.push(Submit {
                op: self.token(WAIT),
                kind: Op::Wait { pidfd: self.pidfd.expect("ctl pidfd"), reap: false },
            });
        }
    }
    fn finished(&self) -> bool {
        self.ended.exit.is_some() && self.pidfd.is_none() && self.closing == 0 && self.signals == 0
    }
    fn check_adoption(&self, cut: bool) -> Result<(), String> {
        if self.kind != CallKind::Adoption
            || self.ended.exit == Some(Exit::Code(0))
            || cut && self.ended.exit == Some(Exit::Code(143))
        {
            return Ok(());
        }
        Err(format!(
            "adoption ended refused: exit={:?}; {}",
            self.ended.exit,
            String::from_utf8_lossy(&self.ended.stderr)
        ))
    }
}

enum Action {
    Run,
    Visit,
    Until(Call, ReadCondition),
    TaskExists(Call, u64),
    Stderr(&'static [u8]),
    ThenBox(BoxCall),
    ProgramLogin(&'static str),
    Signal,
    NextLink,
    RestartEngine,
    ReleaseLlm { name: &'static [u8], cue: &'static [u8] },
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Admission {
    Batch,
    Open,
}
enum RefereeWork {
    Ready,
    Waiting,
}
enum BoxStderr {
    Absent,
    Captured,
}
pub struct Calls {
    environment: Box<[Box<[u8]>]>,
    hosted_output: Option<super::hosted::LinkOutput>,
    serve_data: Option<PathBuf>,
    root: Option<Fd>,
    client: Box<[u8]>,
    output: Option<Fd>,
    reading: bool,
    closing: u32,
    link: Vec<u8>,
    selected: usize,
    within: Option<Duration>,
    deadline: Option<Patience>,
    began: Option<Wall>,
    wall: Wall,
    spans: Vec<(Wall, Wall)>,
    link_spans: Vec<(Wall, Wall)>,
    tokens: Vec<Vec<Option<u32>>>,
    mismatches: Vec<String>,
    steps: VecDeque<Step>,
    child: Option<Child>,
    member: Option<member::Member>,
    action: Option<Action>,
    // A newly published referee action needs one more turn before the ring may wait.
    referee_work: RefereeWork,
    box_stderr: BoxStderr,
    started: Option<(Child, usize)>,
    awaiting_started: bool,
    cancelling: bool,
    admission: Admission,
    retry: Option<Time>,
    phase: Option<Time>,
    forgejo: Option<u32>,
    ends: Vec<Ended>,
    last_unmet: Option<Ended>,
    finding: Option<String>,
    observed_at: Vec<Option<Wall>>,
    complete: Queue<Complete>,
    submit: Queue<Submit>,
}
impl Calls {
    pub(super) fn hosted(root: Fd, client_root: &Path, steps: Vec<Step>, output: super::hosted::LinkOutput) -> Self {
        assert!(steps.iter().all(|step| matches!(step, Step::Run(_) | Step::Then(_))), "serial ctl steps");
        let mut calls = Self::new(root, steps, None, None);
        calls.client = client_root.join("client").as_os_str().as_bytes().into();
        calls.hosted_output = Some(output);
        calls
    }

    /// A box's first link precedes serve; defer link sign-in until its listener is up.
    #[must_use]
    pub fn with_serve_data(mut self, data: &Path) -> Self {
        self.serve_data = Some(data.into());
        self
    }
    /// Commands with an isolated environment and no link input. The referee supplies their directories.
    #[must_use]
    pub fn unlinked(root: &Path, environment: &[(std::ffi::OsString, std::ffi::OsString)]) -> Self {
        let root = skein_shell::open_root(root).expect("command root");
        let mut calls = Self::new(root, Vec::new(), None, None);
        calls.environment = environment
            .iter()
            .map(|(name, value)| {
                skein_lib::bytes::concat(&[name.as_os_str().as_bytes(), b"=", value.as_os_str().as_bytes()])
            })
            .collect();
        calls
    }

    /// Calls against an already running engine, with its printed link on sign-in's stdin.
    #[must_use]
    pub fn linked(link: &str, client: &Path) -> Self {
        assert!(client.is_absolute(), "absolute client directory");
        let root = skein_shell::open_root(client.parent().expect("client parent")).expect("client root");
        let mut calls = Self::new(root, Vec::new(), None, None);
        calls.client = client.as_os_str().as_bytes().into();
        calls.link = format!("{link}\n").into_bytes();
        calls
    }
    /// Descriptors this scripted host owns at startup.
    #[must_use]
    pub fn descriptors(&self) -> Vec<Fd> {
        self.root.into_iter().collect()
    }
    /// Keep the root available between a live referee's read batches.
    pub fn hold(&mut self) {
        self.admission = Admission::Open;
    }
    pub fn release(&mut self) {
        self.admission = Admission::Batch;
    }
    #[must_use]
    pub fn link(&self) -> &[u8] {
        super::printed_link(&self.link[self.selected..]).expect("serve printed its link")
    }
    #[must_use]
    pub fn foreground_idle(&self) -> bool {
        self.steps.is_empty() && self.child.is_none() && self.action.is_none() && !self.awaiting_started
    }
    #[must_use]
    pub fn idle(&self) -> bool {
        self.done()
    }
    pub(super) fn last_unmet(&self) -> Option<&Ended> {
        self.last_unmet.as_ref()
    }
    pub(super) fn restarting_engine(&self) -> bool {
        matches!(self.action, Some(Action::RestartEngine))
    }
    pub(super) fn engine_restarting(&mut self) -> usize {
        let (child, index) = self.started.as_ref().expect("live change wait");
        assert!(child.pidfd.is_some() && child.ended.exit.is_none(), "wait is running before restart");
        self.action = None;
        self.referee_work = RefereeWork::Waiting;
        *index
    }
    pub(super) fn llm_release(&self) -> Option<(&'static [u8], &'static [u8])> {
        match self.action {
            Some(Action::ReleaseLlm { name, cue }) => Some((name, cue)),
            _ => None,
        }
    }
    pub(super) fn llm_released(&mut self) {
        assert!(self.llm_release().is_some());
        self.action = None;
        self.referee_work = RefereeWork::Waiting;
    }
    pub(super) fn visiting(&self) -> bool {
        matches!(self.action, Some(Action::Visit))
    }
    pub(super) fn visit_handed(&mut self) {
        assert!(self.visiting(), "visit requested");
        self.referee_work = RefereeWork::Waiting;
    }
    pub(super) fn visited(&mut self, status: u16) {
        self.visit_handed();
        assert_eq!(status, 200, "the sign-in returns to the box page");
        self.action = None;
    }
    /// Queue another step before this batch runs.
    pub fn push(&mut self, step: Step) {
        if !self.cancelling {
            self.steps.push_back(step);
        }
    }
    /// An owner abandoning these calls must cancel: stop admission and retries;
    /// kill in-flight children once their spawn
    /// completes, tolerating natural exit. Drain pipes, wait, reap and close as
    /// usual: `is_empty` remains false until every child and descriptor settles.
    /// Repeated cancellation has the same effect as one request. A future
    /// per-call Binary tree could also make abandonment without cancellation safe.
    pub fn cancel(&mut self) {
        self.cancelling = true;
        self.referee_work = RefereeWork::Waiting;
        self.steps.clear();
        if let Some(member) = &mut self.member {
            member.close();
        }
        self.retry = None;
        self.awaiting_started = false;
        self.action = self.child.as_ref().map(|_| Action::Run);
    }
    /// The first ctl check's finding, kept for the owning judge's next watch.
    pub(super) fn check(&self) -> Result<(), String> {
        self.finding.clone().map_or(Ok(()), Err)
    }
    /// Completed calls, in the order their steps ran.
    #[must_use]
    pub fn ends(&self) -> &[Ended] {
        &self.ends
    }
    pub(super) fn into_ends(self) -> Vec<Ended> {
        self.ends
    }
    /// Wall input at completed response observation, parallel to ends (not server sample time).
    #[must_use]
    pub fn observed_at(&self) -> &[Option<Wall>] {
        &self.observed_at
    }
    /// All bytes read from the box's stdout, including an incomplete link on failure.
    pub(super) fn stdout(&self) -> &[u8] {
        &self.link
    }
    pub(super) fn pending(&self) -> Option<&Ended> {
        self.child.as_ref().map(|child| &child.ended)
    }
    #[must_use]
    pub(super) fn with_box_stderr(mut self) -> Self {
        self.box_stderr = BoxStderr::Captured;
        self
    }
    /// The box referee checks after each ring wake, including stderr reads.
    pub(super) fn observe_box_stderr(&mut self, stderr: &[u8], now: Time) {
        if matches!(self.action, Some(Action::ThenBox(_))) {
            let Some(Action::ThenBox(next)) = self.action.take() else { unreachable!() };
            self.referee_work = RefereeWork::Waiting;
            let call = next(stderr);
            self.action = Some(Action::Run);
            self.start(call, false);
        }
        if matches!(self.action, Some(Action::Stderr(_) | Action::ProgramLogin(_))) {
            self.referee_work = RefereeWork::Waiting;
        }
        if let Some(Action::ProgramLogin(name)) = self.action
            && let Some(command) = super::program_login::printed(stderr, name)
        {
            self.action = Some(Action::Run);
            self.spawn(b"/bin/sh".as_slice().into(), vec![b"-c".as_slice().into(), command], Vec::new(), false);
        }
        while let Some(Action::Stderr(bytes)) = &self.action {
            if !stderr.windows(bytes.len()).any(|window| window == *bytes) {
                break;
            }
            self.action = None;
            self.advance(now);
        }
    }
    pub(super) fn new(root: Fd, steps: Vec<Step>, streams: Option<&Streams>, forgejo: Option<u32>) -> Self {
        let mut calls = Self {
            environment: Box::default(),
            hosted_output: None,
            serve_data: None,
            root: Some(root),
            client: b"client".as_slice().into(),
            output: None,
            reading: false,
            closing: 0,
            link: Vec::new(),
            selected: 0,
            within: None,
            deadline: None,
            began: None,
            wall: Wall::from_nanos(0),
            spans: Vec::new(),
            link_spans: Vec::new(),
            tokens: Vec::new(),
            mismatches: Vec::new(),
            steps: steps.into(),
            child: None,
            member: None,
            action: None,
            referee_work: RefereeWork::Waiting,
            box_stderr: BoxStderr::Absent,
            started: None,
            awaiting_started: false,
            cancelling: false,
            admission: Admission::Batch,
            retry: None,
            phase: None,
            forgejo,
            ends: Vec::new(),
            last_unmet: None,
            finding: None,
            observed_at: Vec::new(),
            complete: Queue::with_capacity(32),
            submit: Queue::with_capacity(32),
        };
        if let Some(Streams::Pipes { input, output }) = streams {
            calls.output = Some(*output);
            calls.close(*input);
        }
        calls
    }
    fn close(&mut self, fd: Fd) {
        self.closing += 1;
        self.submit.push(Submit {
            op: Token::new(OWN_CLOSE + u64::try_from(fd.raw()).expect("descriptor")),
            kind: Op::Close { fd },
        });
    }
    fn done(&self) -> bool {
        self.steps.is_empty()
            && self.child.is_none()
            && self.member.is_none()
            && self.started.is_none()
            && self.action.is_none()
    }
    fn spawn(&mut self, program: Box<[u8]>, args: Vec<Box<[u8]>>, input: Vec<u8>, started: bool) {
        let child = Child::new(input, if started { STARTED } else { 0 });
        self.submit.push(Submit {
            op: child.token(SPAWN),
            kind: Op::Spawn {
                spawn: Box::new(Spawn {
                    reach: None,
                    program,
                    args: args.into_boxed_slice(),
                    env: self.environment.clone(),
                    root: self.root.expect("scratch root"),
                    dir: Box::new([]),
                    pipes: [Way::In, Way::Out, Way::Out]
                        .into_iter()
                        .enumerate()
                        .map(|(child, way)| Pipe {
                            child: u32::try_from(child).expect("standard descriptor"),
                            way,
                            parent: None,
                        })
                        .collect(),
                }),
            },
        });
        if started {
            assert!(self.started.is_none(), "only one started call");
            let index = self.ends.len();
            self.ends.push(Ended { exit: None, stdout: Vec::new(), stderr: Vec::new() });
            self.observed_at.push(None);
            self.started = Some((child, index));
        } else {
            self.child = Some(child);
        }
    }
    fn start(&mut self, call: Call, started: bool) {
        let kind = if call.arguments.first().is_some_and(|word| word.as_ref() == b"repository")
            && call.arguments.get(1).is_some_and(|word| word.as_ref() == b"adopt")
        {
            CallKind::Adoption
        } else {
            CallKind::Ordinary
        };
        let mut args: Vec<Box<[u8]>> = if call.program.is_some() { Vec::new() } else { vec![b"ctl".as_slice().into()] };
        if call.directory {
            args.push(call.client.unwrap_or_else(|| self.client.clone()));
        }
        args.extend(call.arguments);
        let input = match call.stdin {
            Stdin::Nothing => Vec::new(),
            Stdin::Link => {
                let mut bytes = self.link().to_vec();
                bytes.push(b'\n');
                bytes
            }
        };
        let program = if self.hosted_output.is_some() {
            assert!(call.program.is_none() && call.ctl_program.is_none() && call.directory, "hosted ctl invocation");
            super::hosted::CTL.into()
        } else {
            call.program
                .or(call.ctl_program)
                .unwrap_or_else(|| skein_scratch::paths::built("temper-box", "temper-box"))
                .as_os_str()
                .as_bytes()
                .into()
        };
        self.spawn(program, args, input, started);
        if started {
            self.started.as_mut().expect("started call").0.kind = kind;
        } else {
            self.child.as_mut().expect("running call").kind = kind;
        }
    }
    #[expect(
        clippy::too_many_lines,
        reason = "Each completed action returns its prerequisite finding before any retry."
    )]
    fn finish(&mut self, now: Time) -> Result<(), String> {
        if self.started.as_ref().is_some_and(|(child, _)| child.finished()) {
            let (child, index) = self.started.take().expect("finished started call");
            if !self.cancelling {
                child.check_adoption(self.awaiting_started)?;
            }
            self.ends[index] = child.ended;
            self.observed_at[index] = Some(self.wall);
            self.awaiting_started = false;
        }
        if !self.child.as_ref().is_some_and(Child::finished) {
            return Ok(());
        }
        let child = self.child.take().expect("finished ctl");
        let ended = child.ended;
        self.finish_step(true);
        match self.action.take().expect("current action") {
            Action::Run => {
                if self.hosted_output.is_some() && ended.exit != Some(Exit::Code(0)) {
                    // No dependent call may see a refused prerequisite.
                    self.steps.clear();
                }
                self.ends.push(ended);
                self.observed_at.push(Some(self.wall));
            }
            Action::Until(mut call, condition) => {
                if !self.cancelling && ended.exit != Some(Exit::Code(0)) {
                    return Err(format!(
                        "assertion `left == right` failed: poll prerequisite argv={:?}: stdout {}; stderr {}\n  left: {:?}\n right: {:?}",
                        call.arguments.iter().map(|word| String::from_utf8_lossy(word)).collect::<Vec<_>>(),
                        String::from_utf8_lossy(&ended.stdout),
                        String::from_utf8_lossy(&ended.stderr),
                        ended.exit,
                        Some(Exit::Code(0))
                    ));
                }
                if condition.matches(&ended.stdout) {
                    self.ends.push(ended);
                    self.observed_at.push(Some(self.wall));
                } else {
                    let next = if let Some(watch) = condition.watch_after(&ended.stdout) {
                        call.arguments = watch;
                        now
                    } else {
                        now.saturating_add(PACE)
                    };
                    self.last_unmet = Some(ended);
                    self.action = Some(Action::Until(call, condition));
                    self.retry = Some(next);
                }
            }
            Action::TaskExists(mut call, task) => {
                if !self.cancelling {
                    if ended.exit != Some(Exit::Code(0)) {
                        return Err(format!(
                            "assertion `left == right` failed: task-list prerequisite: stdout {}; stderr {}\n  left: {:?}\n right: {:?}",
                            String::from_utf8_lossy(&ended.stdout),
                            String::from_utf8_lossy(&ended.stderr),
                            ended.exit,
                            Some(Exit::Code(0))
                        ));
                    }
                    let document = json(&ended);
                    let rows = if call.arguments.iter().any(|word| word.as_ref() == b"--ended") {
                        &document["ended"]["rows"]["rows"]
                    } else {
                        document.get("tasks").map_or(&document["live"], |tasks| &tasks["rows"])
                    };
                    if !rows.as_array().expect("task-list rows").iter().any(|row| row["chip"]["task"] == task) {
                        let next = if let Some(read_on) = document["read_on"].as_str() {
                            call = Call::new(&read_on.split_ascii_whitespace().collect::<Vec<_>>()).json();
                            now
                        } else {
                            if let Some(after) = call.arguments.iter().position(|word| word.as_ref() == b"--after") {
                                call.arguments.truncate(after);
                                call = call.json();
                            }
                            if let Some(ended) = call.arguments.iter().position(|word| word.as_ref() == b"--ended") {
                                call.arguments.remove(ended);
                                now.saturating_add(PACE)
                            } else {
                                call.arguments.pop().expect("JSON option");
                                call.arguments.push(b"--ended".as_slice().into());
                                call = call.json();
                                now
                            }
                        };
                        self.last_unmet = Some(ended);
                        self.action = Some(Action::TaskExists(call, task));
                        self.retry = Some(next);
                    }
                }
            }
            Action::Visit => panic!("a visit has no child"),
            Action::Stderr(_) | Action::ThenBox(_) | Action::ProgramLogin(_) => panic!("a stderr gate has no child"),
            Action::NextLink | Action::RestartEngine | Action::ReleaseLlm { .. } => {
                unreachable!("referee action has no child")
            }
            Action::Signal => {
                if ended.exit != Some(Exit::Code(0)) {
                    return Err(format!(
                        "assertion `left == right` failed: Forgejo signal: {}\n  left: {:?}\n right: {:?}",
                        String::from_utf8_lossy(&ended.stderr),
                        ended.exit,
                        Some(Exit::Code(0))
                    ));
                }
            }
        }
        Ok(())
    }
    fn finish_step(&mut self, call: bool) {
        if let Some(wall) = self.began.take()
            && call
        {
            self.spans.push((wall, self.wall));
        }
        self.deadline = None;
    }
    fn bound(&mut self, _now: Time) {
        if matches!(self.action, Some(Action::NextLink)) {
            let after =
                self.selected + self.link[self.selected..].iter().position(|b| *b == b'\n').map_or(0, |n| n + 1);
            if super::printed_link(&self.link[after..]).is_some() {
                self.selected = after;
                // Select the newest complete line; an incomplete line is never a link.
                while let Some(end) = self.link[self.selected..].iter().position(|b| *b == b'\n') {
                    let next = self.selected + end + 1;
                    if super::printed_link(&self.link[next..]).is_none() {
                        break;
                    }
                    self.selected = next;
                }
                self.action = None;
                if let Some((began, _)) = self.spans.last() {
                    self.link_spans.push((*began, self.wall));
                }
                self.finish_step(false);
            }
        }
        if let Some(figures) = self.deadline.as_mut().and_then(Patience::failed) {
            let name = self
                .steps
                .iter()
                .find_map(|step| {
                    if let Step::Mark(name) = step { Some(name.strip_prefix("pool ").unwrap_or(name)) } else { None }
                })
                .unwrap_or("story step");
            self.mismatches.push(format!("{name}: timed out after WITHIN; {figures}"));
            self.deadline = None;
            if let Some(child) = &mut self.child {
                child.drive(&mut self.submit, true);
            } else {
                if super::printed_link(&self.link).is_none() {
                    // No dependent call can be formed without the initial printed link.
                    self.steps.clear();
                }
                self.action = None;
                self.finish_step(false);
            }
        }
    }
    fn waiting(&self, now: Time) -> bool {
        self.cancelling
            || self.child.is_some()
            || self.member.is_some()
            || self.awaiting_started
            || matches!(
                self.action,
                Some(
                    Action::Stderr(_)
                        | Action::ThenBox(_)
                        | Action::ProgramLogin(_)
                        | Action::NextLink
                        | Action::RestartEngine
                        | Action::Visit
                        | Action::ReleaseLlm { .. }
                )
            )
            || self.retry.is_some_and(|retry| retry > now)
    }
    fn await_box(&mut self, action: Action) {
        assert!(matches!(self.box_stderr, BoxStderr::Captured), "box action needs captured stderr");
        if let Action::Stderr(bytes) = &action {
            assert!(!bytes.is_empty(), "Step::Stderr requires nonempty bytes");
        }
        self.action = Some(action);
        self.referee_work = RefereeWork::Ready;
    }
    fn make_member(&mut self, scratch: &Path, directory: &'static str) {
        let root = skein_shell::open_root(scratch).expect("member fixture root");
        self.member = Some(member::Member::new(root, scratch, &scratch.join("client"), directory));
    }
    fn make_project(&mut self, scratch: &Path, client: &Path, name: &'static str, number: u32) {
        let root = skein_shell::open_root(scratch).expect("project fixture root");
        self.member = Some(member::Member::project(root, scratch, client, name, number));
    }
    fn cut_started(&mut self) {
        let (child, _) = self.started.as_mut().expect("call still running at cut");
        child.signals += 1;
        self.awaiting_started = true;
        self.submit.push(Submit {
            op: child.token(CUT),
            kind: Op::Signal {
                pidfd: child.pidfd.expect("started call pidfd"),
                signal: Signal::Terminate,
                to: Target::Child,
                reason: skein_io::kernel::Reason::Unknown,
            },
        });
    }
    fn wait_for_task(&mut self, project: &str, parent: u64, task: u64) {
        let call = Call::new(&["task", "list", "--project", project, "--parent", &parent.to_string()]).json();
        self.action = Some(Action::TaskExists(call.clone(), task));
        self.start(call, false);
    }
    fn advance(&mut self, now: Time) {
        self.advance_with(now, &super::boxed::serve_listening, &Patience::arm);
    }

    #[expect(clippy::too_many_lines, reason = "Keeps ctl's step dispatch together.")]
    fn advance_with(
        &mut self,
        now: Time,
        listening: &impl Fn(&Path) -> bool,
        arm: &impl Fn(&'static str, Duration) -> Patience,
    ) {
        // A box that exits before printing its link must be diagnosed by
        // its referee, rather than panicking while constructing sign-in stdin.
        if matches!(
            self.steps.front(),
            Some(Step::Run(Call { stdin: Stdin::Link, .. }) | Step::Start(Call { stdin: Stdin::Link, .. }))
        ) && (super::printed_link(&self.link).is_none()
            || self.serve_data.as_deref().is_some_and(|data| !listening(data)))
        {
            self.retry = Some(now.saturating_add(PACE));
            return;
        }
        if self.waiting(now) {
            return;
        }
        self.retry = None;
        if let Some(Action::Until(call, _) | Action::TaskExists(call, _)) = &self.action {
            self.start(call.clone(), false);
            self.retry = None;
            return;
        }
        if let Some(within) = self.within
            && self.began.is_none()
            && !self.steps.is_empty()
            && !matches!(self.steps.front(), Some(Step::Mark(_)))
        {
            self.began = Some(self.wall);
            self.deadline = Some(arm("the measured ctl step", within));
        }
        match self.steps.pop_front() {
            Some(Step::Mark(name)) => {
                if let Some(began) = self.phase.replace(now) {
                    eprintln!("{name}: {} ms", now.saturating_since(began).as_nanos() / 1_000_000);
                }
                self.advance_with(now, listening, arm);
            }
            Some(Step::RestartEngine) => self.await_box(Action::RestartEngine),
            Some(Step::Stderr(bytes)) => self.await_box(Action::Stderr(bytes)),
            Some(Step::ThenBox(next)) => self.await_box(Action::ThenBox(next)),
            Some(Step::ProgramLogin(name)) => self.await_box(Action::ProgramLogin(name)),
            Some(Step::NextLink) => {
                self.action = Some(Action::NextLink);
                self.bound(now);
                if self.action.is_none() {
                    self.advance_with(now, listening, arm);
                }
            }
            Some(Step::Member { scratch, directory }) => self.make_member(&scratch, directory),
            Some(Step::Maintainer { scratch, directory, project }) => {
                let root = skein_shell::open_root(&scratch).expect("maintainer fixture root");
                self.member =
                    Some(member::Member::maintainer(root, &scratch, &scratch.join("client"), directory, project));
            }
            Some(Step::Project { scratch, client, name, number }) => self.make_project(&scratch, &client, name, number),
            Some(Step::Open { directory, until }) => {
                self.action = Some(Action::Run);
                let args = super::terminal::open_arguments(Path::new(directory), self.link());
                self.spawn(
                    skein_scratch::paths::built("temper-box", "temper-box").as_os_str().as_bytes().into(),
                    args,
                    Vec::new(),
                    false,
                );
                self.child.as_mut().expect("open child").typing = until.map_or(Input::Hold, Input::After);
            }
            Some(Step::ReleaseLlm { name, cue }) => {
                self.action = Some(Action::ReleaseLlm { name, cue });
                self.referee_work = RefereeWork::Ready;
            }
            Some(Step::Visit) => {
                self.action = Some(Action::Visit);
                self.referee_work = RefereeWork::Ready;
            }
            Some(Step::Run(call)) => {
                self.action = Some(Action::Run);
                self.start(call, false);
            }
            Some(Step::Then(next)) => {
                let call = next(&self.ends);
                self.action = Some(Action::Run);
                self.start(call, false);
            }
            Some(Step::ThenIf(next)) => {
                if let Some(call) = next(&self.ends) {
                    self.action = Some(Action::Run);
                    self.start(call, false);
                } else {
                    self.advance_with(now, listening, arm);
                }
            }
            Some(Step::Start(call)) => self.start(call, true),
            Some(Step::Join) => self.awaiting_started = self.started.is_some(),
            Some(Step::Until(call, bytes)) => {
                self.action = Some(Action::Until(call.clone(), ReadCondition::Contains(bytes)));
                self.start(call, false);
            }
            Some(Step::UntilMatching(call, condition)) => {
                self.action = Some(Action::Until(call.clone(), condition));
                self.start(call, false);
            }
            Some(Step::TaskExists { project, parent, task }) => self.wait_for_task(&project.to_string(), parent, task),
            Some(Step::TaskExistsIn { project, parent, task }) => self.wait_for_task(project, parent, task),
            Some(Step::Cut) => self.cut_started(),
            Some(step @ (Step::Pause | Step::Resume)) => {
                self.action = Some(Action::Signal);
                let signal: &[u8] = if matches!(step, Step::Pause) { b"-STOP" } else { b"-CONT" };
                self.spawn(
                    b"/bin/kill".as_slice().into(),
                    vec![signal.into(), self.forgejo.expect("owned Forgejo pid").to_string().into_bytes().into()],
                    Vec::new(),
                    false,
                );
            }
            None => {}
        }
    }
}
impl Host for Calls {
    fn iterate(&mut self, now: Time, wall: Wall) {
        self.wall = wall;
        while let Some(complete) = self.complete.pop() {
            if complete.op.raw() >= MEMBER {
                self.member.as_mut().expect("member fixture owns completion").complete(complete);
            } else if complete.op == LINK {
                self.reading = false;
                let Op::PipeRead { buf, .. } = complete.kind else { panic!("serve stdout") };
                let Done::Count(count) = complete.result.expect("serve read") else { panic!("read count") };
                self.link.extend_from_slice(&buf[..usize::try_from(count).expect("bounded read")]);
                assert!(self.link.len() <= OUTPUT, "bounded serve output");
                if count == 0 {
                    let fd = self.output.take().expect("serve stdout");
                    self.close(fd);
                }
            } else if complete.op.raw() >= OWN_CLOSE {
                complete.result.expect("fixture descriptor closed");
                self.closing -= 1;
            } else if complete.op.raw() >= STARTED {
                self.started.as_mut().expect("started call").0.completed(complete, &mut self.submit, self.cancelling);
            } else {
                self.child.as_mut().expect("running ctl").completed(complete, &mut self.submit, self.cancelling);
            }
        }
        if let Some(member) = &mut self.member {
            member.iterate(now, wall);
            while self.submit.room() > 0 {
                let Some(submit) = member.submission() else { break };
                self.submit.push(submit);
            }
            if member.is_empty() {
                self.member = None;
            }
        }
        if let Err(why) = self.finish(now) {
            self.finding.get_or_insert(why);
            self.cancel();
        }
        if self.finding.is_none() {
            self.bound(now);
            if let Some(output) = &self.hosted_output
                && self.link.is_empty()
            {
                self.link = output.take_link();
            }
            if self.closing == 0
                && (self.hosted_output.is_none() && self.output.is_none() || super::printed_link(&self.link).is_some())
            {
                self.advance(now);
            }
        }
        if let Some(child) = &mut self.child {
            child.drive(&mut self.submit, self.cancelling);
        }
        if let Some((child, _)) = &mut self.started {
            child.drive(&mut self.submit, self.cancelling);
        }
        if self.done()
            && self.admission == Admission::Batch
            && let Some(root) = self.root.take()
        {
            self.close(root);
        }
        if !self.reading
            && let Some(fd) = self.output
        {
            self.reading = true;
            self.submit.push(Submit { op: LINK, kind: Op::PipeRead { fd, buf: vec![0; 1024].into_boxed_slice() } });
        }
    }
    fn completions(&mut self) -> &mut Queue<Complete> {
        &mut self.complete
    }
    fn submissions(&mut self) -> &mut Queue<Submit> {
        &mut self.submit
    }
    fn work_pending(&self, now: Time) -> bool {
        matches!(self.referee_work, RefereeWork::Ready)
            || !self.complete.is_empty()
            || !self.submit.is_empty()
            || self.retry.is_some_and(|retry| retry <= now)
            || self.member.as_ref().is_some_and(|member| member.work_pending(now))
    }
    fn next_mechanism_deadline(&self) -> Option<Time> {
        None
    }
    fn next_policy_deadline(&self) -> Option<Time> {
        self.retry
            .into_iter()
            .chain(self.deadline.as_ref().and_then(Patience::until))
            .chain(self.member.as_ref().and_then(member::Member::next_deadline))
            .min()
    }
    fn is_empty(&self) -> bool {
        self.done() && self.root.is_none() && self.output.is_none() && self.closing == 0
    }
    fn operations(&self) -> u32 {
        // The provisioning client uses the same shipped native transport as ctl.
        let bounds = temper_client_shell_cli::limits::native();
        32 + skein_io::operations(&bounds.io).expect("native operations") + 2
    }
}

pub(super) fn check(procs: &[Process]) -> Result<(), String> {
    for proc in procs {
        if let Process::Calls(calls) = proc {
            calls.check()?;
        }
    }
    Ok(())
}

struct Judge {
    stopped: bool,
    settled: bool,
    deadline: Time,
    scratch: PathBuf,
    token_names: Vec<String>,
    pending: String,
    finding: Option<String>,
}
impl Referee<Process> for Judge {
    fn act(&mut self, _now: Time, procs: &mut [Process]) {
        use std::os::unix::fs::PermissionsExt;
        if !self.token_names.is_empty()
            && let Some(Process::Calls(calls)) = procs.get_mut(1)
        {
            while calls.tokens.len() < calls.ends.len() {
                calls.tokens.push(
                    self.token_names
                        .iter()
                        .map(|name| {
                            std::fs::symlink_metadata(self.scratch.join(name).join("token"))
                                .ok()
                                .map(|metadata| metadata.permissions().mode() & 0o777)
                        })
                        .collect(),
                );
            }
        }
        if procs.len() == 2 && !self.stopped {
            let Process::Calls(calls) = &procs[1] else {
                self.finding = Some("calls host".into());
                return;
            };
            if calls.done() {
                let Process::Binary(serve) = &mut procs[0] else {
                    self.finding = Some("serve binary".into());
                    return;
                };
                serve.signal(Signal::Terminate);
                self.stopped = true;
            }
        }
    }
    fn watch(&mut self, now: Time, procs: &[Process]) -> Result<(), String> {
        check(procs)?;
        if let Some(why) = &self.finding {
            return Err(why.clone());
        }
        self.settled = procs.iter().all(Host::is_empty);
        if let Process::Binary(serve) = &procs[0]
            && !self.stopped
            && serve.exit_status().is_some()
        {
            return Err(format!("serve ended early: {}", String::from_utf8_lossy(serve.stderr())));
        }
        if !self.settled && now >= self.deadline {
            self.pending = procs
                .iter()
                .find_map(|proc| match proc {
                    Process::Calls(calls) => Some(format!(
                        "calls={} member={} child={:?}",
                        calls.ends.len(),
                        calls.member.as_ref().map_or_else(|| "none".into(), member::Member::status),
                        calls.child.as_ref().map(|child| (
                            child.ended.exit,
                            child.closing,
                            child.signals,
                            child.reading,
                            child.ended.stdout.len(),
                            child.ended.stderr.len()
                        ))
                    )),
                    Process::Binary(_)
                    | Process::Stdout(_)
                    | Process::Person(_)
                    | Process::Peer(_)
                    | Process::Issuer(_)
                    | Process::Visitor(_) => None,
                })
                .unwrap_or_else(|| "no calls host".into());
        }
        Ok(())
    }
    fn next_deadline(&self) -> Option<Time> {
        (!self.settled).then_some(self.deadline)
    }
    fn overdue(&self, now: Time) -> Option<String> {
        (!self.settled && now >= self.deadline).then(|| format!("ctl story did not settle: {}", self.pending))
    }
    fn passed(&self) -> bool {
        self.finding.is_none() && self.settled
    }
}
#[must_use]
pub fn run(story: Story<'_>) -> Seen {
    let serve = super::serve(story.scratch);
    run_with_serve(story, serve)
}
/// Read the engine's stdout sign-in link and drive the same ctl steps as the box's path.
#[must_use]
pub fn run_on_engine(story: Story<'_>) -> Seen {
    let serve = super::serve_engine(story.scratch);
    run_with_serve(story, serve)
}
pub(crate) fn run_with_serve(story: Story<'_>, mut serve: skein_world::end_to_end::Binary) -> Seen {
    let clock = Clock::new();
    let streams = serve.take_streams().expect("serve pipes");
    let mut fds = streams.descriptors();
    let root = skein_shell::open_root(story.scratch).expect("scratch root");
    fds.push(root);
    let within = if story.measured {
        // Each wait keeps WITHIN, with one more WITHIN to drain after the last timeout.
        let waits = story.steps.iter().filter(|step| !matches!(step, Step::Mark(_))).count();
        Duration::from_nanos(WITHIN.as_nanos() * u64::try_from(waits + 1).expect("story waits"))
    } else {
        WITHIN
    };
    let mut world = real::World::new(Judge {
        stopped: false,
        settled: false,
        deadline: clock.now().now.saturating_add(within),
        scratch: story.scratch.into(),
        token_names: story.tokens,
        pending: String::new(),
        finding: None,
    });
    world.spawn_binary(serve, |serve| Process::Binary(Box::new(serve)));
    world.spawn_with_fds(fds, || {
        let mut calls = Calls::new(root, story.steps, Some(&streams), story.forgejo);
        calls.within = story.measured.then_some(WITHIN);
        if story.measured {
            let began = clock.now();
            calls.began = Some(began.wall);
            calls.deadline = Some(Patience::arm("the measured ctl step", WITHIN));
        }
        Process::Calls(Box::new(calls))
    });
    let mut outcome = world.run(&clock, within);
    let Process::Binary(serve) = &outcome.procs[0] else { panic!("serve binary") };
    let serve = Ended { exit: serve.exit_status(), stdout: Vec::new(), stderr: serve.stderr().to_vec() };
    assert_eq!(serve.exit, Some(Exit::Code(0)), "serve drained: {}", String::from_utf8_lossy(&serve.stderr));
    let Process::Calls(calls) = &mut outcome.procs[1] else { panic!("calls host") };
    Seen {
        calls: std::mem::take(&mut calls.ends),
        serve,
        mismatches: std::mem::take(&mut calls.mismatches),
        spans: std::mem::take(&mut calls.spans),
        link_spans: std::mem::take(&mut calls.link_spans),
        tokens: std::mem::take(&mut calls.tokens),
    }
}
#[must_use]
pub fn alone(scratch: &Path, call: Call) -> Ended {
    try_alone(scratch, call).unwrap_or_else(|why| panic!("{why}"))
}

pub fn try_alone(scratch: &Path, call: Call) -> Result<Ended, String> {
    let clock = Clock::new();
    let root = skein_shell::open_root(scratch).map_err(|error| format!("scratch root: {error}"))?;
    let mut world = real::World::new(Judge {
        stopped: false,
        settled: false,
        deadline: clock.now().now.saturating_add(WITHIN),
        scratch: scratch.into(),
        token_names: Vec::new(),
        pending: String::new(),
        finding: None,
    });
    world.spawn_with_fds(vec![root], || Process::Calls(Box::new(Calls::new(root, vec![Step::Run(call)], None, None))));
    let mut outcome = world.try_run(&clock, WITHIN)?;
    let Process::Calls(calls) = &mut outcome.procs[0] else { return Err("calls host".into()) };
    calls.ends.pop().ok_or_else(|| "one ctl end".into())
}
#[must_use]
#[track_caller]
pub fn json(ended: &Ended) -> serde_json::Value {
    try_json(ended).unwrap_or_else(|why| panic!("{why}"))
}

pub fn try_json(ended: &Ended) -> Result<serde_json::Value, String> {
    serde_json::from_slice(&ended.stdout).map_err(|error| {
        format!("ctl JSON: {error}; exit {:?}; stderr: {}", ended.exit, String::from_utf8_lossy(&ended.stderr))
    })
}

/// Use the revision actually read by the owner, including on a stale retry.
#[must_use]
pub fn settings_change(inventory: &Ended, file: &Path, key: &str) -> Call {
    settings_call("apply", inventory, file, key)
}
#[must_use]
pub fn settings_proposal(inventory: &Ended, file: &Path, key: &str) -> Call {
    settings_call("propose", inventory, file, key)
}
/// The newest revision actually read by the owner.
#[must_use]
pub fn newest(inventory: &Ended) -> u64 {
    json(inventory)["newest"].as_u64().expect("newest settings revision")
}
fn settings_call(verb: &str, inventory: &Ended, file: &Path, key: &str) -> Call {
    let revision = newest(inventory);
    Call::new(&[
        "settings",
        verb,
        file.to_str().expect("fixture FILE path"),
        "--against",
        &revision.to_string(),
        "--key",
        key,
    ])
}

/// Write FILE for `settings apply`: the setting `ctl settings show KIND NUMBER --json` read,
/// its whole value edited by `edit`.
pub fn setting_change_file(file: &Path, setting: &Ended, edit: impl FnOnce(&mut serde_json::Value)) {
    let document = json(setting);
    let mut value = document["value"].clone();
    edit(&mut value);
    let file_value = serde_json::json!({"items":[{"setting":document["setting"],"set":value}]});
    std::fs::write(file, serde_json::to_vec(&file_value).expect("settings FILE JSON")).expect("settings FILE");
}

/// Edit the whole charter value returned by ctl and wrap it in FILE's items.
pub fn charter_change_file(file: &Path, setting: &Ended, instructions: &str) {
    assert_eq!(json(setting)["setting"]["kind"], "charter");
    setting_change_file(file, setting, |value| value["instructions"] = instructions.into());
}

/// Apply both limit kinds as one revision on a fresh sitting. The caller restarts
/// after these steps, before doing the work whose limits they change.
#[must_use]
pub fn limit_settings(directory: &Path, overrides: &[(&str, &str, u64, &str)], local: Option<Vec<u8>>) -> Vec<Step> {
    let directory = directory.to_path_buf();
    let overrides: Vec<_> = overrides
        .iter()
        .map(|(kind, name, value, reason)| ((*kind).to_owned(), (*name).to_owned(), *value, (*reason).to_owned()))
        .collect();
    vec![
        Step::Run(Call::new(&["settings", "show", "--json"])),
        Step::Run(Call::new(&["settings", "show", "limits", "--json"])),
        Step::Run(Call::new(&["settings", "show", "temper-limits", "--json"])),
        Step::ThenIf(Box::new(move |calls| {
            let overrides: Vec<_> = overrides
                .iter()
                .map(|(kind, name, value, reason)| (kind.as_str(), name.as_str(), *value, reason.as_str()))
                .collect();
            limit_settings_apply_with(&directory, &overrides, calls, local.as_deref(), super::write_private)
        })),
    ]
}

/// Compose one settings FILE and one apply call only for edits to the completed reads.
pub fn limit_settings_apply_with(
    directory: &Path,
    overrides: &[(&str, &str, u64, &str)],
    calls: &[Ended],
    local: Option<&[u8]>,
    write: impl FnOnce(&Path, &[u8]),
) -> Option<Call> {
    let reads = &calls[calls.len() - 3..];
    let file = directory.join("limit-settings.json");
    let mut items = Vec::new();
    for (kind, setting) in [("limits", &reads[1]), ("temper-limits", &reads[2])] {
        let mut values: Vec<_> = overrides
            .iter()
            .filter(|(k, _, _, _)| *k == kind)
            .map(|(_, name, value, reason)| serde_json::json!({"name":name,"value":value,"reason":reason}))
            .collect();
        values.sort_by(|left, right| left["name"].as_str().cmp(&right["name"].as_str()));
        let setting = json(setting);
        if setting["value"].as_array().expect("limit overrides") != &values {
            items.push(serde_json::json!({"setting":setting["setting"],"set":values}));
        }
    }
    if let Some(local) = local {
        let local: serde_json::Value = serde_json::from_slice(local).expect("worker settings JSON");
        items.extend(local["items"].as_array().expect("local worker items").iter().cloned());
    }
    if items.is_empty() {
        return None;
    }
    write(&file, &serde_json::to_vec(&serde_json::json!({"items":items})).expect("limit settings JSON"));
    Some(settings_change(&reads[0], &file, &format!("fixture-limits-{}", newest(&reads[0]))))
}

/// Pair the returned proposal number with its requesting party (jig/docs/design/protocol/client/README.md, 3).
#[must_use]
pub fn proposal_key(ended: &Ended, me: &Ended) -> String {
    let answer = json(ended);
    let party = json(me)["party"]["number"].as_u64().expect("requesting party");
    let number = answer["outcome"]["done"]["document"]["proposed"]["proposal"].as_u64().expect("proposal number");
    format!("p{party}/{number}")
}

pub mod read_condition_tests {
    use super::{
        Action, Call, CallKind, Calls, Child, Clock, Duration, Exit, Fd, Host, Judge, PACE, PathBuf, Process,
        ReadCondition, Referee, RefereeWork, Step, Time, Wall, real,
    };

    pub fn a_box_call_consumes_captured_stderr_once_without_busy_waiting() {
        let step = Step::ThenBox(Box::new(|stderr| {
            assert_eq!(stderr, b"box: fake forgejo http://127.0.0.1:3000\n");
            Call::new(&["forge", "list"])
        }));
        let mut calls = Calls::new(Fd::new(0), vec![step], None, None).with_box_stderr();
        calls.advance(Time::ZERO);
        assert!(calls.child.is_none(), "the box referee supplies the stderr first");
        assert!(matches!(calls.referee_work, RefereeWork::Ready), "wake the referee without new pipe bytes");
        calls.observe_box_stderr(b"box: fake forgejo http://127.0.0.1:3000\n", Time::ZERO);
        assert!(calls.child.is_some(), "the dependent call started");
        assert!(matches!(calls.action, Some(Action::Run)));
        assert!(matches!(calls.referee_work, RefereeWork::Waiting), "a consumed callback must not busy-wait");
        let submissions = calls.submit.len();
        calls.observe_box_stderr(b"later output", Time::ZERO);
        assert_eq!(calls.submit.len(), submissions, "the callback runs only once");
        calls.child = Some(completed(b"connected"));
        calls.finish(Time::ZERO).unwrap_or_else(|why| panic!("{why}"));
        assert_eq!(calls.ends.len(), 1, "the new step keeps ordinary call accounting");
    }

    pub fn a_single_host_timeout_reports_its_pending_call() {
        let mut judge = Judge {
            stopped: false,
            settled: false,
            deadline: Time::ZERO,
            scratch: PathBuf::new(),
            token_names: Vec::new(),
            pending: String::new(),
            finding: None,
        };
        let calls = Calls::new(Fd::new(0), Vec::new(), None, None);
        assert_eq!(judge.watch(Time::ZERO, &[Process::Calls(Box::new(calls))]), Ok(()));
        assert_eq!(
            judge.overdue(Time::ZERO).as_deref(),
            Some("ctl story did not settle: calls=0 member=none child=None")
        );
    }

    pub fn a_child_prerequisite_reads_later_pages_and_polls_again_from_the_start() {
        let mut calls = Calls::new(Fd::new(0), Vec::new(), None, None);
        calls.action =
            Some(Action::TaskExists(Call::new(&["task", "list", "--project", "1", "--parent", "1", "--json"]), 3));
        calls.child = Some(completed(
            br#"{"tasks":{"rows":[{"chip":{"task":1}}]},"read_on":"task list --project 1 --parent 1 --after 0102"}"#,
        ));
        calls.finish(Time::ZERO).unwrap_or_else(|why| panic!("{why}"));
        assert_eq!(calls.retry, Some(Time::ZERO));
        let Some(Action::TaskExists(call, _)) = &calls.action else { panic!("next list page") };
        assert_eq!(
            call.arguments,
            Call::new(&["task", "list", "--project", "1", "--parent", "1", "--after", "0102", "--json"]).arguments
        );
        calls.child = Some(completed(br#"{"live":[],"read_on":null}"#));
        calls.finish(Time::ZERO).unwrap_or_else(|why| panic!("{why}"));
        assert_eq!(calls.retry, Some(Time::ZERO));
        let Some(Action::TaskExists(call, _)) = &calls.action else { panic!("ended list") };
        assert_eq!(
            call.arguments,
            Call::new(&["task", "list", "--project", "1", "--parent", "1", "--ended", "--json"]).arguments
        );
        calls.child = Some(completed(br#"{"ended":{"rows":{"rows":[]}},"read_on":null}"#));
        calls.finish(Time::ZERO).unwrap_or_else(|why| panic!("{why}"));
        assert_eq!(calls.retry, Some(Time::ZERO.saturating_add(PACE)));
        let Some(Action::TaskExists(call, _)) = &calls.action else { panic!("poll from the first page") };
        assert_eq!(call.arguments, Call::new(&["task", "list", "--project", "1", "--parent", "1", "--json"]).arguments);
        calls.child =
            Some(completed(br#"{"tasks":{"rows":[]},"read_on":"task list --project 1 --parent 1 --after 0102"}"#));
        calls.finish(Time::ZERO.saturating_add(PACE)).unwrap_or_else(|why| panic!("{why}"));
        calls.child = Some(completed(br#"{"live":[{"chip":{"task":3}}],"read_on":null}"#));
        calls.finish(Time::ZERO.saturating_add(PACE)).unwrap_or_else(|why| panic!("{why}"));
        assert!(calls.action.is_none());
        assert!(calls.ends.is_empty());
    }

    pub fn a_child_prerequisite_accepts_live_and_ended_identities_without_shifting_story_calls() {
        for (arguments, present) in [
            (
                vec!["task", "list", "--project", "1", "--parent", "1", "--json"],
                br#"{"tasks":{"rows":[{"chip":{"task":2}}]}}"#.as_slice(),
            ),
            (
                vec!["task", "list", "--project", "1", "--parent", "1", "--ended", "--json"],
                br#"{"ended":{"rows":{"rows":[{"chip":{"task":2}}]}}}"#.as_slice(),
            ),
        ] {
            let mut calls = Calls::new(Fd::new(0), Vec::new(), None, None);
            calls.action = Some(Action::TaskExists(Call::new(&arguments), 2));
            calls.child = Some(completed(present));
            calls.finish(Time::ZERO.saturating_add(PACE)).unwrap_or_else(|why| panic!("{why}"));
            assert!(calls.action.is_none());
            assert!(calls.ends.is_empty());
            assert_eq!((calls.observed_at()).len(), 0);
        }
    }

    pub fn a_failed_child_prerequisite_stops_before_retrying() {
        let mut calls = Calls::new(Fd::new(0), Vec::new(), None, None);
        calls.action =
            Some(Action::TaskExists(Call::new(&["task", "list", "--project", "1", "--parent", "1", "--json"]), 2));
        let mut child = completed(br#"{"tasks":{"rows":[{"chip":{"task":2}}]}}"#);
        child.ended.exit = Some(Exit::Code(2));
        child.ended.stderr = b"unknown".to_vec();
        calls.child = Some(child);
        let finding = calls.finish(Time::ZERO).expect_err("failed task-list prerequisite");
        assert!(finding.contains("task-list prerequisite"), "{finding}");
        assert!(finding.contains("stderr unknown"), "{finding}");
        assert!(calls.retry.is_none(), "a failed prerequisite is not retried");
        assert!(calls.action.is_none(), "no next page or poll");
        assert!(calls.submit.is_empty(), "no later call was submitted");
        assert!(calls.ends.is_empty(), "the failed prerequisite is no story call");
    }

    pub fn a_failed_poll_stops_before_retrying_an_unmet_condition() {
        let mut calls = Calls::new(Fd::new(0), Vec::new(), None, None);
        calls.action = Some(Action::Until(Call::new(&["task", "show", "2"]), ReadCondition::Contains(b"ended")));
        let mut child = completed(b"");
        child.ended.exit = Some(Exit::Code(2));
        child.ended.stderr = b"unknown".to_vec();
        calls.child = Some(child);
        let finding = calls.finish(Time::ZERO).expect_err("failed poll prerequisite");
        assert!(
            finding.contains("poll prerequisite argv=[\"task\", \"show\", \"2\"]: stdout ; stderr unknown"),
            "{finding}"
        );
        assert!(calls.retry.is_none(), "a failed poll is not retried");
        assert!(calls.action.is_none(), "no unmet condition is scheduled");
        assert!(calls.submit.is_empty(), "no later call was submitted");
        assert!(calls.ends.is_empty(), "the failed poll satisfies no condition");
    }

    pub fn a_refused_started_adoption_fails_before_polling_pending() {
        let mut calls = Calls::new(Fd::new(0), Vec::new(), None, None);
        let mut child = completed(b"");
        child.kind = CallKind::Adoption;
        child.ended.exit = Some(Exit::Code(2));
        child.ended.stderr = b"unreachable".to_vec();
        calls.started = Some((child, 0));
        calls.ends.push(super::Ended { exit: None, stdout: Vec::new(), stderr: Vec::new() });
        calls.observed_at.push(None);
        calls.action = Some(Action::Until(Call::new(&["pending"]), ReadCondition::Contains(b"adopt")));
        calls.child = Some(completed(b"not yet"));
        let finding = calls.finish(Time::ZERO).expect_err("refused adoption");
        assert_eq!(finding, "adoption ended refused: exit=Some(Code(2)); unreachable");
        assert!(calls.child.is_some(), "the pending poll was not observed");
        assert!(calls.retry.is_none(), "no pending poll is retried");
        assert!(calls.submit.is_empty(), "no later call was submitted");
        assert_eq!(calls.ends.len(), 1, "only the started call's reserved slot");
        assert!(calls.ends[0].exit.is_none(), "no poll or refused adoption recorded as passing");
        assert_eq!(calls.observed_at, [None]);
    }

    struct CleanupJudge<'a> {
        companion: &'a std::cell::Cell<Option<u32>>,
    }

    impl Referee<Process> for CleanupJudge<'_> {
        fn watch(&mut self, _now: Time, procs: &[Process]) -> Result<(), String> {
            if self.companion.get().is_none()
                && let [Process::Calls(calls)] = procs
                && let Some(pid) = calls
                    .started
                    .as_ref()
                    .and_then(|(child, _)| child.pidfd)
                    .and_then(|fd| skein_shell::keeper::child_id(fd).ok())
            {
                self.companion.set(Some(pid));
            }
            super::check(procs)
        }

        fn passed(&self) -> bool {
            false // The refusal, not a successful settlement, is the expected result.
        }
    }

    pub fn a_failed_ctl_check_reaches_the_world_after_cleanup() {
        use std::{cell::Cell, os::fd::AsRawFd, path::Path, rc::Rc};

        const WITHIN: Duration = Duration::from_secs(2);
        // The commands write no files. Lend the directory instead of leaving
        // scratch behind when a counted pass exits the test process.
        let directory = std::fs::File::open(std::env::temp_dir()).expect("fixture root");
        let root = Fd::new(directory.as_raw_fd());
        let companion = Cell::new(None);
        let continued = Rc::new(Cell::new(false));
        let next_step = Rc::clone(&continued);
        let mut world = real::World::new(CleanupJudge { companion: &companion });
        world.spawn(|| {
            let sh = Path::new("/bin/sh");
            let mut calls = Calls::new(
                root,
                vec![
                    Step::Start(Call::command(sh, &["-c", "exec /bin/sleep 30"])),
                    Step::Until(Call::command(sh, &["-c", "printf refused >&2; exit 2"]), b"ready"),
                    Step::ThenIf(Box::new(move |_| {
                        next_step.set(true);
                        None
                    })),
                ],
                None,
                None,
            );
            calls.hold();
            Process::Calls(Box::new(calls))
        });
        let finding = world.try_run(&Clock::new(), WITHIN).err().expect("ctl check finding");
        assert!(finding.contains("poll prerequisite"), "{finding}");
        assert!(finding.contains("stderr refused"), "{finding}");
        assert!(!continued.get(), "no step after a finding");
        let pid = companion.get().expect("companion child pid");
        assert!(!skein_shell::keeper::process_live(pid).expect("companion process status"), "companion child reaped");
    }

    struct VisitJudge {
        settled: bool,
        finding: Option<String>,
    }
    impl Referee<Process> for VisitJudge {
        fn act(&mut self, now: Time, procs: &mut [Process]) {
            let Process::Calls(calls) = &mut procs[0] else {
                self.finding = Some("call host".into());
                return;
            };
            if calls.visiting() {
                calls.visit_handed();
                if calls.work_pending(now) {
                    self.finding = Some("a handed visit waits for its visitor without spinning".into());
                    return;
                }
                calls.visited(200);
            }
        }
        fn watch(&mut self, _now: Time, procs: &[Process]) -> Result<(), String> {
            if let Some(why) = &self.finding {
                return Err(why.clone());
            }
            self.settled = procs.iter().all(Host::is_empty);
            Ok(())
        }
        fn passed(&self) -> bool {
            self.finding.is_none() && self.settled
        }
    }

    pub fn a_returned_visit_drains_without_another_process_or_a_poll() {
        let scratch = super::super::Scratch::new(&format!("returned-visit-wake-{}", std::process::id()));
        let root = skein_shell::open_root(scratch.path()).expect("scratch root");
        let clock = Clock::new();
        let mut world = real::World::new(VisitJudge { settled: false, finding: None });
        world.spawn_with_fds(vec![root], || Process::Calls(Box::new(Calls::new(root, vec![Step::Visit], None, None))));
        let ended = world.run(&clock, Duration::from_secs(2));
        assert!(ended.procs.iter().all(Host::is_empty), "returned visit drains the call host");
        let Process::Calls(calls) = &ended.procs[0] else { panic!("call host") };
        assert!(calls.ends().is_empty(), "a browser visit is no command call");
        assert!(calls.observed_at().is_empty(), "no command observation for a visit");
        scratch.remove();
    }

    fn completed(stdout: &[u8]) -> Child {
        let mut child = Child::new(Vec::new(), 0);
        child.ended.exit = Some(Exit::Code(0));
        child.ended.stdout = stdout.to_vec();
        child
    }
    pub fn process_writing_task_resubscribes_from_the_subject_digest_without_a_poll_delay() {
        let mut calls = Calls::new(Fd::new(0), Vec::new(), None, None);
        calls.action = Some(Action::Until(
            Call::new(&["task", "show", "8", "--until", "phase:running", "--json"]),
            ReadCondition::WritingTask { task: 8 },
        ));
        calls.child = Some(completed(
            br#"{"task":{"chip":{"task":8,"phase":"running"},"digest":"0123456789abcdef"},"met":true}"#,
        ));
        let now = Time::from_nanos(1);
        calls.finish(now).unwrap_or_else(|why| panic!("{why}"));
        assert!(calls.ends.is_empty());
        assert_eq!(calls.retry, Some(now));
        let Some(Action::Until(call, _)) = &calls.action else { panic!("task watch") };
        assert_eq!(
            call.arguments,
            Call::new(&["task", "show", "8", "--since", "0123456789abcdef", "--json"]).arguments
        );
    }
    pub fn process_until_retains_matching_bytes_and_their_completion_wall() {
        let condition = ReadCondition::Contains(b"ready");
        let mut calls = Calls::new(Fd::new(0), Vec::new(), None, None);
        calls.action = Some(Action::Until(Call::new(&["task", "show", "2", "--json"]), condition));
        calls.child = Some(completed(br#"{"chip":{"task":2,"phase":"due"},"run_wait":null}"#));
        calls.wall = Wall::from_nanos(10);
        calls.finish(Time::from_nanos(1)).unwrap_or_else(|why| panic!("{why}"));
        assert!(calls.ends.is_empty());
        assert_eq!((calls.observed_at()).len(), 0);
        let stdout = b"ready\n";
        calls.child = Some(completed(stdout));
        calls.wall = Wall::from_nanos(20);
        calls.finish(Time::from_nanos(2)).unwrap_or_else(|why| panic!("{why}"));
        assert_eq!(calls.ends.len(), 1);
        assert_eq!(calls.ends[0].stdout, stdout);
        assert_eq!(calls.observed_at(), &[Some(Wall::from_nanos(20))]);
        calls.action = Some(Action::Run);
        calls.child = Some(completed(b"{\"accounts\":{}}"));
        calls.wall = Wall::from_nanos(40);
        calls.finish(Time::from_nanos(3)).unwrap_or_else(|why| panic!("{why}"));
        assert_eq!(calls.observed_at(), &[Some(Wall::from_nanos(20)), Some(Wall::from_nanos(40))]);
    }
}

pub mod serve_gate_tests {
    use super::{Call, Calls, Fd, Host, Op, PACE, Patience, Step, Time, WITHIN};
    use skein_world::testing::deadline::at;
    use std::{cell::RefCell, path::Path};

    pub fn link_sign_in_waits_for_serve_before_starting_its_bound() {
        let data = Path::new("box-data");
        let call = Call::sign_in().by(Path::new("temper-box"));
        let mut calls = Calls::new(Fd::new(0), vec![Step::Run(call)], None, None).with_serve_data(data);
        calls.link = b"http://127.0.0.1:8367/sign-in?secret=fixture\n".to_vec();
        calls.within = Some(WITHIN);
        let arms = RefCell::new(Vec::new());
        let arm_at = |now| {
            let arms = &arms;
            move |what, within| {
                arms.borrow_mut().push((what, within, now));
                Patience::from_deadline(at(what, within, now))
            }
        };
        calls.advance_with(
            Time::ZERO,
            &|path| {
                assert_eq!(path, data);
                false
            },
            &arm_at(Time::ZERO),
        );
        assert!(calls.child.is_none(), "an early link starts no sign-in");
        assert!(calls.submit.is_empty(), "an early link queues no child");
        assert!(calls.deadline.is_none(), "serve startup spends none of the sign-in bound");
        assert!(arms.borrow().is_empty(), "there was no arm before listening");
        assert!(calls.next_policy_deadline().is_some(), "the log is checked again without pipe output");

        let now = Time::ZERO.saturating_add(PACE);
        assert_eq!(calls.next_policy_deadline(), Some(now));
        calls.advance_with(
            now,
            &|path| {
                assert_eq!(path, data);
                true
            },
            &arm_at(now),
        );
        assert!(calls.child.is_some(), "listening admits sign-in");
        assert!(matches!(calls.submit.pop().map(|submit| submit.kind), Some(Op::Spawn { .. })), "sign-in was queued");
        assert_eq!(arms.into_inner(), [("the measured ctl step", WITHIN, now)]);
        assert_eq!(calls.deadline.as_ref().and_then(Patience::until), Some(now.saturating_add(WITHIN)));
        assert!(calls.retry.is_none(), "listening clears the log poll");
    }
}
