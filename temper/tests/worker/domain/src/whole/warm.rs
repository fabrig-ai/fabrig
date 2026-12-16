//! A real worker, jig host and checkout with scripted Git and hook terminals
//! (temper/docs/design/domain/worker/jobs.md, 2, kind 11; temper/docs/design/domain/worker/bases.md, 3 and 6).

use jig_domain_link::{JobBound, JobKind, Output, OutputPart};
use skein_lib::{Duration, Env, Queue, Time, Token, Wall};
use temper_worker_domain::{
    Domain, Event, Limits, ProcessOutput, Request,
    checkout::{bases, git},
    host, tooling, warm, wire,
};

pub const RUN: Token = Token::new(81);
pub const ATTEMPT: Token = Token::new(13);
pub const REMOTE: &[u8] = b"org/warm";
const REPOSITORY: &[u8] = b"work";
pub const OLD_HEAD: git::Commit = git::Commit::new([1; 32]);
pub const HEAD: git::Commit = git::Commit::new([2; 32]);
pub const WALL: Wall = Wall::from_nanos(19);
pub const HOOK: &[u8] = b".temper/hooks/warm";
pub const LABEL: &[u8] = b"hook `.temper/hooks/warm`";
pub const CEILING: u32 = 25;
pub const JOB_SECONDS: u64 = 3625;
pub const MAX_SECONDS: u64 = 90_000;
pub const DETAIL_BYTES: u32 = 96;
pub const RESULT: &[u8] = b"encoded warm result";
const KIND: JobKind = JobKind(tooling::WARM_KIND);
const PROGRAM: &[u8] = b"/tools/git";
const IDENTITY: u32 = 7;
const ACCOUNT: Option<u64> = Some(8);
const OLD_WHEN: u64 = 11;

pub struct World {
    root: Domain,
    env: Env<Limits>,
    out: Queue<Request>,
    seed: u64,
    iteration: u64,
    builder: crate::builder::Builder,
    hold: Option<Token>,
    has_base: bool,
}

impl World {
    #[must_use]
    pub fn new(seed: u64, has_base: bool) -> Self {
        let mut limits = crate::limits();
        limits.host.detail_bytes = DETAIL_BYTES;
        limits.checkout.workspaces = 1;
        limits.checkout.preparations = 1;
        limits.checkout.conflicts = 2;
        limits.checkout.path_bytes = 32;
        let bound = JobBound { kind: KIND, spec: 4096, result: 512, deadline: Duration::from_secs(MAX_SECONDS) };
        let mut root =
            Domain::new(&limits, Box::new([tooling::Kind { bound, verb: b"warm".as_slice().into(), delivers: false }]));
        let kept = if has_base { vec![kept(OLD_HEAD)] } else { Vec::new() };
        root.restore_bases(kept.into_boxed_slice(), bases::Copies::Clone);
        let mut world = Self {
            root,
            env: Env { now: Time::ZERO, wall: WALL, limits },
            out: Queue::uncapped(),
            seed,
            iteration: 0,
            builder: crate::builder::Builder::new(1),
            hold: None,
            has_base,
        };
        world.event(Event::Ready);
        let Request::Hello { hello, .. } = world.take() else { panic!("the worker says hello") };
        assert_eq!(hello.jobs.as_ref(), [bound]);
        world.quiet();
        world
    }

    pub fn event(&mut self, event: Event) {
        temper_worker_domain::step(&mut self.root, &self.env, event, &mut self.out);
        self.settle();
    }

    pub fn clock(&mut self, now: Time) {
        assert!(now >= self.env.now);
        self.env.now = now;
        if self.root.is_due(now) {
            temper_worker_domain::fire(&mut self.root, &self.env, &mut self.out);
        }
        self.settle();
    }

    fn settle(&mut self) {
        self.root.reclaim();
        for _ in 0..8 {
            if !self.root.is_ready() {
                assert_eq!(self.root.checkout().workspaces(), 0, "warm updates never take a cache workspace");
                assert_eq!(self.root.agent().agents(), 0, "a warm job hosts no agent");
                assert_eq!(self.root.hosting().len(), self.root.host().unanswered());
                crate::inspection::check(self.seed, &self.env, &mut self.iteration, &self.root, None, &self.builder)
                    .expect("the warm world satisfies the worker's quiet-point checks");
                return;
            }
            temper_worker_domain::resume(&mut self.root, &self.env, &mut self.out);
            self.root.reclaim();
        }
        panic!("the warm world did not settle");
    }

    pub fn take(&mut self) -> Request {
        self.out.pop().expect("a request from the worker")
    }

    pub fn quiet(&mut self) {
        assert_eq!(self.out.pop(), None, "no other request before the scripted neighbour answers");
    }

    pub fn assign(&mut self, seconds: u64) {
        self.event(assignment(seconds));
        if !self.has_base {
            self.git(
                &git::Op::Store {
                    store: base(REMOTE),
                    aside: None,
                    remote: REMOTE.into(),
                    git: Some(PROGRAM.into()),
                    identity: IDENTITY,
                    account: ACCOUNT,
                },
                Duration::from_secs(60),
            );
            self.git_done(git::Done::Succeeded);
        }
    }

    fn git(&mut self, expected: &git::Op, time: Duration) {
        let request = self.take();
        let Request::Io { owner, op, deadline } = request else { panic!("expected Git {expected:?}, got {request:?}") };
        if let Some(hold) = self.hold {
            assert_eq!(owner, hold, "one checkout hold for this update");
        } else {
            self.hold = Some(owner);
        }
        assert_eq!(&op, expected);
        assert_eq!(deadline, self.env.now.saturating_add(time));
        self.quiet();
    }

    pub fn base_git(&mut self, operation: bases::Operation) {
        use bases::Operation::{CheckOut, Contents, Look};
        let time = Duration::from_secs(if matches!(operation, Look { .. } | CheckOut { .. } | Contents { .. }) {
            60
        } else {
            10
        });
        self.git(
            &git::Op::Base {
                at: bases::Place { base: base(REMOTE), git: Some(PROGRAM.into()) },
                operation: Box::new(operation),
            },
            time,
        );
    }

    pub fn git_done(&mut self, done: git::Done) {
        self.env.now = self.env.now.saturating_add(Duration::from_secs(1));
        self.event(Event::Done { owner: self.hold.expect("a Git operation in flight"), done });
    }

    pub fn git_cancelled(&mut self) {
        assert_eq!(self.take(), Request::CancelIo { owner: self.hold.expect("a Git operation in flight") });
        self.quiet();
    }

    pub fn look(&mut self) {
        self.base_git(bases::Operation::Look {
            remote: REMOTE.into(),
            head: HEAD,
            identity: IDENTITY,
            account: ACCOUNT,
        });
    }

    pub fn find(&mut self, seconds: u64) -> Token {
        use bases::Operation::{CheckOut, Contents, Copy, Make};
        self.look();
        self.git_done(git::Done::Base(bases::Done::Looked { hook: true }));
        self.base_git(if self.has_base { Copy { by: bases::Copies::Clone } } else { Make { remote: REMOTE.into() } });
        self.git_done(git::Done::Succeeded);
        self.base_git(CheckOut { head: HEAD, identity: IDENTITY, account: ACCOUNT });
        self.git_done(git::Done::Succeeded);
        self.base_git(Contents { head: HEAD, identity: IDENTITY, account: ACCOUNT });
        self.git_done(git::Done::Succeeded);
        let request = self.take();
        let Request::Warm { owner, op } = request else { panic!("expected hook discovery, got {request:?}") };
        assert_eq!(op, warm::Request::Find { directory: directory(), deadline: at(seconds), ceiling: CEILING });
        self.quiet();
        owner
    }

    pub fn warm(&mut self, owner: Token, event: warm::Event) {
        self.event(Event::Warm { owner, event });
    }

    pub fn expect_warm(&mut self, owner: Token, op: warm::Request) {
        assert_eq!(self.take(), Request::Warm { owner, op });
        self.quiet();
    }

    pub fn spawn(&mut self, owner: Token, seconds: u64, cut: Option<warm::Cut>) {
        let time = Duration::from_secs(seconds);
        self.warm(owner, warm::Event::Found { time, cut });
        self.expect_warm(
            owner,
            warm::Request::Spawn {
                directory: directory(),
                args: Box::new([HOOK.into(), b"warm".as_slice().into()]),
                deadline: self.env.now.saturating_add(time),
            },
        );
    }

    pub fn output(&mut self, owner: Token, event: ProcessOutput) {
        self.event(Event::JobOutput { owner, event });
    }

    pub fn output_record(&mut self, number: u32, at: u64, part: OutputPart) {
        let output = Output { number, process: 1, at, part };
        assert_eq!(self.take(), Request::Link(host::LinkUp::Output { run: RUN, attempt: ATTEMPT, output }));
    }

    pub fn output_kept(&mut self, output: u32) {
        self.event(Event::Link(host::LinkDown::OutputKept { run: RUN, attempt: ATTEMPT, output }));
    }

    pub fn note(&mut self) -> warm::Note {
        self.note_for(REMOTE, self.has_base.then_some(OLD_HEAD))
    }

    pub fn note_for(&mut self, remote: &[u8], from: Option<git::Commit>) -> warm::Note {
        let request = self.take();
        let Request::WarmNote(note) = request else { panic!("expected an update note, got {request:?}") };
        assert_eq!(note.base, base(remote));
        assert_eq!(note.remote.as_ref(), remote);
        assert_eq!(note.from, from);
        assert_eq!(note.to, HEAD);
        *note
    }

    pub fn encode(&mut self, owner: Token, end: wire::WarmEnd) {
        self.expect_warm(owner, warm::Request::Encode(end));
        self.warm(owner, warm::Event::Encoded(RESULT.into()));
    }

    pub fn answer(&mut self, expected: &host::JobEnding) {
        self.answer_for(RUN, expected, 0);
    }

    pub fn answer_for(&mut self, named: Token, expected: &host::JobEnding, other_updates: u32) {
        if let host::JobEnding::Failed { failure: host::JobFailure::Unprepared(failure), detail, .. } = expected {
            assert_eq!(
                self.take(),
                Request::Unprepared { run: named, attempt: ATTEMPT, failure: *failure, detail: detail.clone() }
            );
        }
        let request = self.take();
        let Request::JobAnswer { run, attempt, answer, work, publication, .. } = request else {
            panic!("expected a job answer, got {request:?}")
        };
        assert_eq!((run, attempt), (named, ATTEMPT));
        assert_eq!(&answer, expected);
        assert!(publication.is_none());
        assert!(work.landed.is_empty() && work.replayed.is_empty() && work.saved.is_none());
        self.quiet();
        assert_eq!(self.root.checkout().holds(), other_updates, "the answering update holds no checkout place");
        assert_eq!(self.root.workspaces(), other_updates, "the root retired the job's client token");
        assert_eq!(self.root.kept_answers(), u32::from(!matches!(expected, host::JobEnding::Refused(_))));
        self.event(Event::Link(host::LinkDown::Acknowledge { run: named, attempt: ATTEMPT }));
        assert_eq!(self.root.kept_answers(), 0);
        self.quiet();
    }

    pub fn bases(&self, head: Option<git::Commit>) {
        let expected = head.map(kept).into_iter().collect::<Vec<_>>();
        assert_eq!(self.root.checkout().bases().as_ref(), expected, "the cache's known base");
    }

    pub fn shutdown(mut self) {
        self.event(Event::Shutdown { drain: true });
        assert_eq!(self.take(), Request::Link(host::LinkUp::Draining));
        assert_eq!(self.take(), Request::Stop);
        self.quiet();
    }
}

#[must_use]
pub fn at(seconds: u64) -> Time {
    Time::ZERO.saturating_add(Duration::from_secs(seconds))
}

fn base(remote: &[u8]) -> Token {
    let digest = skein_lib::sha256::digest(remote);
    Token::new(u64::from_be_bytes(*digest.first_chunk().expect("the store's token")))
}

fn directory() -> Box<[u8]> {
    format!("warming/{}/tree", base(REMOTE).raw()).into_bytes().into()
}

fn kept(head: git::Commit) -> bases::Kept {
    bases::Kept { remote: REMOTE.into(), head, when: if head == OLD_HEAD { OLD_WHEN } else { WALL.as_nanos() } }
}

#[must_use]
pub fn assignment(seconds: u64) -> Event {
    Event::AssignJob {
        job: host::JobAssignment {
            run: RUN,
            attempt: ATTEMPT,
            kind: KIND,
            spec: b"encoded spec".as_slice().into(),
            deadline: Duration::from_secs(seconds),
            grants: Box::new([]),
            workspace: Some(host::Workspace { workstream: 81, items: Token::new(0) }),
        },
        items: Ok(wire::Workspace {
            confined: false,
            files: None,
            documents: None,
            rerun: None,
            hook_timeout_max_seconds: CEILING,
            repositories: Box::new([repository(REPOSITORY)]),
        }),
        spec: Ok(wire::JobSpec {
            finish: None,
            write: None,
            land: None,
            trial: None,
            command: Box::new([]),
            request: Box::new([]),
            refusal: false,
            result: 512,
            outdated: false,
            warm: Some(Box::new(wire::WarmRequest {
                repository: REPOSITORY.into(),
                branch: b"main".as_slice().into(),
                head: HEAD.raw(),
            })),
        }),
    }
}

#[must_use]
pub fn repository(name: &[u8]) -> wire::Repository {
    wire::Repository {
        copy: false,
        qualified: None,
        admit: false,
        tag: 0,
        name: name.into(),
        remote: REMOTE.into(),
        save: None,
        git: Some(PROGRAM.into()),
        start: wire::Start::Commit { commit: HEAD.raw() },
        access: wire::Access::ReadOnly,
        identity: IDENTITY,
        account: ACCOUNT,
    }
}
