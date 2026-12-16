//! Whole job stories with the real root, hub, capability and checkout, and
//! the fake disk and forge (temper/docs/design/domain/worker/jobs.md).

use jig_domain_link::{JobBound, JobKind, Output, OutputEnding, OutputPipe};
use std::collections::VecDeque;

use skein_lib::{Duration, Env, Queue, Time, Token, Wall};
use temper_fake_checkout::{
    Checkout,
    git::{Remote, Tree},
};
use temper_worker_checkout_world::{forge::Forge, translate};
use temper_worker_domain::{Domain, Event, ProcessOutput, Request, checkout::git, host, tooling, wire};

const RUN: Token = Token::new(81);
const ATTEMPT: Token = Token::new(13);
const REMOTE: &[u8] = b"org/jobs";
const RESULT: &[u8] = b"{\"checked\":true}";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Case {
    Hello,
    Finished,
    Delivered,
    Stale,
    Cancelled,
    Undecodable,
    GoneBeforeRead,
}

#[derive(PartialEq, Eq, Debug)]
pub struct Report {
    pub kinds: Box<[JobBound]>,
    pub answer: Option<host::JobEnding>,
    pub output: Vec<Output>,
    pub tree: Tree,
    pub pushes: u32,
    pub kills: u32,
    pub trace: Vec<String>,
}

pub(super) struct Written {
    pub(super) owner: Token,
    path: Box<[u8]>,
    directory: Vec<u8>,
}

pub(super) struct PrepareHooks {
    pub(super) merge: super::prepare::MergeHook,
    pub(super) delay: u64,
    pub(super) pre_trees: Option<(git::Commit, git::Commit)>,
    pub(super) checks: Vec<temper_worker_domain::checkout::HookKind>,
    pub(super) runs: Vec<temper_worker_domain::checkout::HookKind>,
    pub(super) verification: Option<git::Done>,
}

pub(super) struct World {
    seed: u64,
    iteration: u64,
    builder: crate::builder::Builder,
    kind: tooling::Kind,
    pub(super) repository: Box<[u8]>,
    pub(super) request: Box<[u8]>,
    pub(super) title: Box<[u8]>,
    pub(super) domain: Domain,
    env: Env<temper_worker_domain::Limits>,
    out: Queue<Request>,
    owed: VecDeque<Event>,
    pub(super) operations: VecDeque<(Token, tooling::Request)>,
    pub(super) trials: VecDeque<(Token, temper_worker_domain::trial::Request)>,
    pub(super) disk: Checkout,
    pub(super) forge: Forge,
    pub(super) message_reads: Vec<git::Commit>,
    pub(super) cut_message: bool,
    pub(super) pre_merge_trees: Option<git::Trees>,
    pub(super) pre_merge_fails: bool,
    pub(super) take_output: bool,
    pub(super) prepare_hooks: Option<PrepareHooks>,
    pub(super) workspace: Option<Token>,
    pub(super) write_link: Option<Box<[u8]>>,
    pub(super) written_links: std::collections::BTreeSet<Vec<u8>>,
    held_push: Option<(Token, git::Op)>,
    pub(super) admission_ask: Option<wire::Ask>,
    pub(super) admission_answer: Option<wire::Answer>,
    pub(super) publication: Option<wire::Publication>,
    pub(super) land_answer: Option<wire::LandAnswer>,
    pub(super) report: Report,
    pub(super) stops: u32,
}

fn kind(delivers: bool) -> tooling::Kind {
    tooling::Kind {
        bound: JobBound { kind: JobKind(100), spec: 128, result: 128, deadline: Duration::from_secs(10) },
        verb: Box::from(b"check".as_slice()),
        delivers,
    }
}

impl World {
    pub(super) fn new(seed: u64, kind: tooling::Kind, limits: temper_worker_domain::Limits) -> Self {
        let mut forge = Forge::new(seed);
        let first = forge.repository(
            REMOTE,
            b"main",
            [
                (b"code".to_vec(), b"original\n".to_vec()),
                ([b"tools/", kind.verb.as_ref()].concat(), b"command\n".to_vec()),
            ]
            .into(),
        );
        forge.create_branch(REMOTE, b"topic", first).expect("delivery branch");
        Self {
            seed,
            iteration: 0,
            builder: crate::builder::Builder::new(1),
            domain: Domain::new(&limits, Box::new([kind.clone()])),
            title: format!("job {}", kind.bound.kind.0).into_bytes().into(),
            request: b"request".as_slice().into(),
            kind,
            repository: b"work".as_slice().into(),
            env: Env { now: Time::ZERO, wall: Wall::EPOCH, limits },
            out: Queue::uncapped(),
            owed: VecDeque::new(),
            operations: VecDeque::new(),
            trials: VecDeque::new(),
            disk: Checkout::new(),
            forge,
            message_reads: Vec::new(),
            cut_message: false,
            pre_merge_trees: None,
            pre_merge_fails: false,
            take_output: true,
            prepare_hooks: None,
            workspace: None,
            write_link: None,
            written_links: std::collections::BTreeSet::new(),
            held_push: None,
            admission_ask: None,
            admission_answer: None,
            publication: None,
            land_answer: None,
            stops: 0,
            report: Report {
                kinds: Box::new([]),
                answer: None,
                output: Vec::new(),
                tree: Tree::new(),
                pushes: 0,
                kills: 0,
                trace: Vec::new(),
            },
        }
    }

    pub(super) fn event(&mut self, event: Event) -> Result<(), String> {
        self.owed.push_back(event);
        self.drive()
    }

    pub(super) fn clock(&mut self, now: Time) -> Result<(), String> {
        self.env.now = now;
        if self.domain.is_due(now) {
            temper_worker_domain::fire(&mut self.domain, &self.env, &mut self.out);
        }
        self.drive()
    }

    pub(super) fn take_last_output(&mut self) -> Result<(), String> {
        let output = self.report.output.last().expect("a record waiting for the engine").number;
        self.event(Event::Link(host::LinkDown::OutputKept { run: RUN, attempt: ATTEMPT, output }))
    }

    fn drive(&mut self) -> Result<(), String> {
        for _ in 0..128 {
            while let Some(request) = self.out.pop() {
                self.report.trace.push(format!("<- {request:?}"));
                self.take(request);
            }
            self.domain.reclaim();
            assert_eq!(self.domain.hosting().len(), self.domain.host().unanswered());
            if self.domain.is_ready() {
                temper_worker_domain::resume(&mut self.domain, &self.env, &mut self.out);
                continue;
            }
            let Some(event) = self.owed.pop_front() else {
                return crate::inspection::check(
                    self.seed,
                    &self.env,
                    &mut self.iteration,
                    &self.domain,
                    Some(&self.disk),
                    &self.builder,
                );
            };
            self.report.trace.push(format!("-> {event:?}"));
            temper_worker_domain::step(&mut self.domain, &self.env, event, &mut self.out);
        }
        Err("the job story did not settle".into())
    }

    fn pre_merge_answer(
        &mut self,
        op: temper_worker_domain::checkout::PreMerge,
    ) -> temper_worker_domain::checkout::PreMergeAnswer {
        use super::prepare::{HOOK_SECONDS, MergeHook, SETTLED};
        use temper_worker_domain::checkout::{HookKind, Left, PreMerge, PreMergeAnswer, PreMergeNote};
        let note = |text: &[u8]| PreMergeNote::Said { text: text.into(), stderr: Box::new([]) };
        match op {
            PreMerge::Check { at, kind, conflicted } => {
                let path = [translate::path(&at).as_slice(), b"/", kind.path()].concat();
                if let Some(hooks) = &mut self.prepare_hooks {
                    hooks.checks.push(kind);
                    if kind == HookKind::Merge {
                        self.env.now =
                            self.env.now.saturating_add(Duration::from_secs(std::mem::take(&mut hooks.delay)));
                    }
                }
                if conflicted {
                    return PreMergeAnswer::Refused { note: note(b"left in conflict") };
                }
                if !self.disk.exists(&path) {
                    return PreMergeAnswer::Absent;
                }
                if kind == HookKind::Merge {
                    let hooks = self.prepare_hooks.as_ref().expect("only a prepare checks merge on this lane");
                    match hooks.merge {
                        MergeHook::NoExecute => return PreMergeAnswer::Refused { note: note(b"not executable") },
                        MergeHook::BadConfig => {
                            return PreMergeAnswer::Refused { note: note(b"config.toml: not its form") };
                        }
                        _ => {}
                    }
                }
                PreMergeAnswer::Found { seconds: self.prepare_hooks.as_ref().map(|_| HOOK_SECONDS) }
            }
            PreMerge::Run { at, kind, head, base, .. } => {
                let Some(hooks) = &mut self.prepare_hooks else {
                    if self.pre_merge_fails {
                        return PreMergeAnswer::Ran {
                            trees: None,
                            note: PreMergeNote::Said {
                                text: b"hook `.temper/hooks/pre-merge`: exit 2".as_slice().into(),
                                stderr: b"pre-merge failed".as_slice().into(),
                            },
                        };
                    }
                    return PreMergeAnswer::Ran {
                        trees: self.pre_merge_trees,
                        note: note(if self.pre_merge_trees.is_some() {
                            b"replayed the split"
                        } else {
                            b"pre-merge ran"
                        }),
                    };
                };
                hooks.runs.push(kind);
                let repository = translate::path(&at);
                let gitdir = temper_fake_checkout::git::directory(&self.disk, &repository);
                assert_eq!(
                    self.disk.content(&[gitdir.as_slice(), b"/temper-head"].concat()),
                    Some(translate::fake(head).to_le_bytes().as_slice()),
                    "the hook sees the member's HEAD"
                );
                if kind == HookKind::PreMerge {
                    let trees =
                        hooks.pre_trees.map(|(head, ancestor)| git::Trees { head, theirs: base, base: ancestor });
                    return PreMergeAnswer::Ran { trees, note: note(b"pre-merge ran") };
                }
                assert_eq!(
                    self.disk.content(&[gitdir.as_slice(), b"/MERGE_HEAD"].concat()),
                    Some(translate::fake(base).to_le_bytes().as_slice()),
                    "the hook sees the prefix as MERGE_HEAD"
                );
                let left = match hooks.merge {
                    MergeHook::Settle | MergeHook::Unmerged => {
                        for file in self.disk.tree(&[gitdir.as_slice(), b"/temper-conflicts"].concat()).into_values() {
                            self.disk.write(&[repository.as_slice(), b"/", &file].concat(), SETTLED);
                        }
                        if hooks.merge == MergeHook::Unmerged {
                            // Removing markers from the work tree is not staging.
                            hooks.verification = Some(git::Done::conflicted(Box::new([]), false));
                        }
                        None
                    }
                    MergeHook::Left => Some(Left::Left),
                    MergeHook::OtherExit => Some(Left::Failed),
                    MergeHook::Time => Some(Left::Time),
                    MergeHook::Marked => None, // Keep the fake git merge's marker lines.
                    MergeHook::Absent | MergeHook::NoExecute | MergeHook::BadConfig => {
                        panic!("a refused hook cannot run")
                    }
                };
                PreMergeAnswer::MergeRan { left, note: note(b"merge ran") }
            }
            PreMerge::Stop => panic!("this fake hook runs to completion"),
        }
    }

    #[expect(clippy::too_many_lines, reason = "the fake job driver checks each checkout request before answering")]
    fn take(&mut self, request: Request) {
        match request {
            Request::Trial { owner, op } => self.trials.push_back((owner, op)),
            Request::Hello { hello, .. } => self.report.kinds = hello.jobs,
            Request::Link(host::LinkUp::Output { run, attempt, output }) => {
                assert_eq!((run, attempt), (RUN, ATTEMPT));
                assert!(self.report.answer.is_none(), "output must go before the answer");
                let number = output.number;
                self.report.output.push(output);
                if self.take_output {
                    self.owed.push_back(Event::Link(host::LinkDown::OutputKept { run, attempt, output: number }));
                }
            }
            Request::JobAnswer { run, attempt, answer, publication, .. } => {
                self.publication = publication;
                assert_eq!((run, attempt), (RUN, ATTEMPT));
                assert_eq!(self.domain.checkout().idle(), self.domain.checkout().workspaces(), "release before answer");
                assert!(self.held_push.is_none(), "push settles before answer");
                assert!(self.report.answer.replace(answer).is_none(), "one answer before acknowledgement");
            }
            Request::Io { owner, op, deadline } => {
                assert!(deadline > self.env.now);
                match &op {
                    git::Op::Make { workspace, .. } => self.workspace = Some(*workspace),
                    git::Op::Commit { at, title, body, .. } => {
                        assert_eq!(at.repository, self.repository);
                        if self.kind.bound.kind != JobKind(1) && self.kind.bound.kind != tooling::LAND_KIND {
                            assert_eq!(title, &self.title);
                        }
                        assert!(body.is_empty());
                    }
                    git::Op::Create { at, .. } | git::Op::Push { at, .. } if self.kind.bound.kind == JobKind(1) => {
                        assert_eq!(at.repository, self.repository);
                        self.report.pushes += 1;
                    }
                    git::Op::PushLeased { at, .. } | git::Op::Push { at, .. } | git::Op::Create { at, .. } => {
                        assert_eq!(at.repository, self.repository);
                        self.report.pushes += 1;
                        assert!(self.held_push.replace((owner, op)).is_none());
                        return;
                    }
                    git::Op::CommitMessages { .. } => panic!("a job never reads claims"),
                    git::Op::Message { at, commit } => {
                        assert_eq!(at.repository, self.repository);
                        self.message_reads.push(*commit);
                    }
                    git::Op::ProjectHead { at, title, identity, .. } => {
                        assert_eq!(at.repository, self.repository);
                        assert_eq!(*identity, 7, "the repository identity authors the projection");
                        assert_eq!(title, &self.title);
                    }
                    git::Op::WriteFiles { at, tip, request, identity, .. } => {
                        assert_eq!(at.repository, self.repository);
                        assert_eq!(*identity, 7, "the repository identity authors the overlay");
                        assert_eq!(request.message, self.title);
                        if let Some(link) = &self.write_link {
                            translate::mark_link(
                                &mut self.disk, &translate::path(at), translate::fake(*tip), link,
                            );
                        }
                    }
                    git::Op::Keep { .. } | git::Op::Store { .. }
                    | git::Op::Clone { .. }
                    | git::Op::CopyBase { .. }
                    | git::Op::Reds { .. }
                    | git::Op::Reset { .. }
                    | git::Op::Pack { .. }
                    | git::Op::Point { .. }
                    | git::Op::Fetch { .. }
                    | git::Op::Counts { .. }
                    | git::Op::CheckOut { .. }
                    | git::Op::Look { .. }
                    | git::Op::DiffPaths { .. }
                    | git::Op::Replay { .. }
                    | git::Op::FinishHook { .. }
                    | git::Op::Tracked { .. }
                    | git::Op::Base { .. } | git::Op::Documents { .. } | git::Op::ChatFiles { .. }
                    | git::Op::Brings { .. }
                    | git::Op::IsAncestor { .. }
                    | git::Op::Contents { .. }
                    | git::Op::Merge { .. } => {}
                }
                let write_at = if let git::Op::WriteFiles { at, .. } = &op { Some(translate::path(at)) } else { None };
                let verify = if let git::Op::Commit { staged: true, .. } = op {
                    self.prepare_hooks.as_mut().expect("only prepare hooks stage a tree").verification.take()
                } else {
                    None
                };
                let done = if self.pre_merge_fails && matches!(op, git::Op::Merge { .. }) {
                    git::Done::FailedWithOutput {
                        fault: git::Fault::Broken,
                        diagnostic: git::PushDiagnostic::new(b"plain merge failed", 0),
                    }
                } else {
                    verify.unwrap_or_else(|| translate::perform(&mut self.forge, &mut self.disk, op))
                };
                if let Some(at) = write_at
                    && let git::Done::Committed { commit } = done
                {
                    self.written_links = translate::links(&self.disk, &at, translate::fake(commit));
                }
                let done = match done {
                    git::Done::Message { .. } if self.cut_message => git::Done::Message { message: None },
                    done => done,
                };
                self.owed.push_back(Event::Done { owner, done });
            }
            Request::AdmitAsk {
                client, cookie, ask: ask @ (wire::Ask::AdmitPublication { .. } | wire::Ask::Admit { .. }),
            } => {
                assert!(self.admission_ask.replace(ask).is_none());
                assert!(self.held_push.is_none(), "admission precedes delivery");
                self.owed.push_back(Event::AdmitAsk { client, cookie, bytes: b"admit push".as_slice().into() });
            }
            Request::Link(host::LinkUp::Ask { run, attempt, number, bytes }) if bytes.as_ref() == b"admit push" => {
                assert_eq!((run, attempt), (RUN, ATTEMPT));
                let answer = if self.admission_answer.is_some() {
                    host::AskAnswer::Bytes(b"admission".as_slice().into())
                } else {
                    host::AskAnswer::Refused
                };
                self.owed.push_back(Event::Link(host::LinkDown::Asked { run, attempt, number, answer }));
            }
            Request::AdmitAnswer { client, cookie, bytes } if bytes.as_ref() == b"admission" => {
                self.owed.push_back(Event::AdmitAnswer { client, cookie, answer: self.admission_answer.take() });
            }
            Request::EncodeLand { owner, answer } => {
                assert!(self.land_answer.replace(answer).is_none(), "one typed land answer");
                self.owed.push_back(Event::LandEncoded { owner, result: Some(b"land answer".as_slice().into()) });
            }
            Request::PreMerge { job, op } => {
                assert_ne!(self.kind.bound.kind, tooling::LAND_KIND, "landing never checks or runs a hook");
                if let temper_worker_domain::checkout::PreMerge::Run { kind, member, .. } = &op {
                    let label = if let Some(member) = member {
                        format!("hook `{}`, member {member}", std::str::from_utf8(kind.path()).expect("hook path"))
                    } else {
                        "hook `.temper/hooks/pre-merge`".into()
                    };
                    let (code, text) = if self.pre_merge_fails {
                        (2, b"pre-merge failed".as_slice())
                    } else {
                        (0, b"prep".as_slice())
                    };
                    let owner = job.owner;
                    self.owed.push_back(Event::JobOutput { owner, event: ProcessOutput::Began { label: label.into_bytes().into(), wall: self.env.wall } });
                    self.owed.push_back(Event::JobOutput {
                        owner,
                        event: ProcessOutput::Read { pipe: OutputPipe::Stderr, bytes: text.into(), at: self.env.now },
                    });
                    self.owed.push_back(Event::JobOutput { owner, event: ProcessOutput::Ended { ending: OutputEnding::Exited { code }, wall: self.env.wall } });
                }
                let answer = self.pre_merge_answer(op);
                self.owed.push_back(Event::PreMerge { hold: job.hold, answer });
            }
            Request::Job { owner, op } => self.operations.push_back((owner, op)),
            Request::PreMergeNote { .. }
            | Request::Paused { .. }
            | Request::Git { .. }
            | Request::AgentSignalled { .. }
            | Request::AgentNoRoom { .. }
            | Request::AgentStopped { .. }
            | Request::Unprepared { .. } | Request::FenceRefused { .. }
            // jig/docs/design/domain/hosts/hub.md, 7, Paused over the link.
            | Request::Link(host::LinkUp::Paused { .. } | host::LinkUp::Draining) => {}
            Request::Abandon => panic!("unexpected stop bound"),
            Request::Stop => self.stops += 1,
            Request::Warm { .. }
            | Request::WarmNote(_)
            | Request::ReadUsage { .. }
            | Request::ReadList { .. }
            | Request::CancelRead { .. }
            | Request::Source { .. }
            | Request::ResultsIgnored { .. }
            | Request::RedsAsk { .. }
            | Request::RedsAnswer { .. }
            | Request::AdmitAsk { .. }
            | Request::AdmitAnswer { .. }
            | Request::SourceFault
            | Request::Link(_)
            | Request::Answer { .. }
            | Request::CancelRelay { .. }
            | Request::Process(_)
            | Request::Decode { .. }
            | Request::Encode { .. }
            | Request::Fact { .. }
            | Request::DecodeModel { .. }
            | Request::EncodeGuides { .. }
            | Request::EncodeFinish { .. }
            | Request::CancelIo { .. } => panic!("unscripted request"),
        }
    }

    fn assign(&mut self, decoded: bool, delivers: bool) -> Result<(), String> {
        let repositories = [b"home".as_slice(), b"work".as_slice()]
            .into_iter()
            .enumerate()
            .map(|(index, name)| wire::Repository {
                copy: false,
                qualified: None,
                admit: false,
                tag: u64::try_from(index).expect("repository tag"),
                name: name.into(),
                remote: REMOTE.into(),
                save: None,
                git: None,
                start: wire::Start::Base { branch: b"main".as_slice().into() },
                access: if name == b"work" && delivers {
                    wire::Access::Writable {
                        offer: None,
                        push: b"topic".as_slice().into(),
                        landing: None,
                        expected: None,
                        delivered: None,
                        pin: None,
                    }
                } else {
                    wire::Access::ReadOnly
                },
                identity: 7,
                account: None,
            })
            .collect();
        let spec = if decoded {
            Ok(wire::JobSpec {
                finish: None,
                write: None,
                land: None,
                warm: None,
                trial: None,
                command: b"home/tools/check".as_slice().into(),
                request: b"request".as_slice().into(),
                refusal: false,
                result: 512,
                outdated: false,
            })
        } else {
            Err(wire::Undecodable)
        };
        self.event(Event::AssignJob {
            job: host::JobAssignment {
                run: RUN,
                attempt: ATTEMPT,
                kind: JobKind(100),
                spec: b"encoded spec".as_slice().into(),
                deadline: Duration::from_secs(5),
                grants: Box::new([]),
                workspace: Some(host::Workspace { workstream: 81, items: Token::new(0) }),
            },
            items: Ok(wire::Workspace {
                confined: false,
                files: None,
                hook_timeout_max_seconds: 3600,
                rerun: None,
                repositories,
                documents: None,
            }),
            spec,
        })?;
        Ok(())
    }

    pub(super) fn written(&mut self) -> Result<Written, String> {
        let (owner, op) = self.operations.pop_front().expect("write request");
        let tooling::Request::Write { owner: inner, path, bytes } = op else { panic!("write before spawn") };
        assert_eq!(owner, inner);
        let workspace = self.workspace.expect("checkout prepared");
        let directory = format!("workspaces/{}", workspace.raw()).into_bytes();
        assert_eq!(path.as_ref(), [directory.as_slice(), b"/request.json"].concat());
        assert_eq!(bytes, self.request);
        self.disk.write(&[translate::dir(workspace).as_slice(), b"/request.json"].concat(), &bytes);
        self.event(Event::Job { owner, event: tooling::Event::Written { owner, written: true } })?;
        Ok(Written { owner, path, directory })
    }

    pub(super) fn hook_path_refused(&self) {
        assert!(self.operations.is_empty(), "no request write or spawn for a refused command");
        let Some(host::JobEnding::Refused(host::JobRefusal::Invalid(host::JobInvalid::Start { why }))) =
            &self.report.answer
        else {
            panic!("the job's start is refused: {:?}", self.report.answer);
        };
        assert_eq!(why.as_ref(), b"hook path");
    }

    pub(super) fn spawning(&mut self, command: &[u8]) -> Result<Token, String> {
        self.spawning_with_conflict(command, None)
    }

    pub(super) fn spawning_with_conflict(
        &mut self,
        command: &[u8],
        conflict: Option<tooling::Conflict>,
    ) -> Result<Token, String> {
        let Written { owner, path, directory } = self.written()?;
        let (spawn_owner, op) = self.operations.pop_front().expect("spawn after write");
        assert_eq!(spawn_owner, owner);
        let tooling::Request::Spawn { owner: inner, program, args, env, dir, deadline, hooks } = op else {
            panic!("spawn")
        };
        assert_eq!(inner, owner);
        assert_eq!(dir.as_ref(), directory);
        assert_eq!(program.as_ref(), [directory.as_slice(), b"/", command].concat());
        assert_eq!(args.as_ref(), [program.clone(), self.kind.verb.clone(), path]);
        assert_eq!(
            env.as_ref(),
            [
                (b"PATH".as_slice().into(), b"/usr/bin:/bin".as_slice().into()),
                (b"HOME".as_slice().into(), dir.clone()),
                (b"TEMPER_JOB".as_slice().into(), dir),
                (b"LANG".as_slice().into(), b"C.UTF-8".as_slice().into()),
            ]
        );
        assert_eq!(deadline, self.env.now.saturating_add(Duration::from_secs(5)));
        assert_eq!(hooks.find, matches!(self.kind.bound.kind, JobKind(3 | 4)));
        assert_eq!(hooks.conflict, conflict);
        Ok(owner)
    }

    pub(super) fn start(&mut self, command: &[u8]) -> Result<Token, String> {
        self.spawn(command, None)
    }

    pub(super) fn start_output(&mut self, command: &[u8], label: &[u8]) -> Result<Token, String> {
        self.spawn(command, Some(label))
    }

    fn spawn(&mut self, command: &[u8], label: Option<&[u8]>) -> Result<Token, String> {
        let owner = self.spawning(command)?;
        let workspace = self.workspace.expect("checkout prepared");
        assert!(self.disk.exists(&[translate::dir(workspace).as_slice(), b"/", command].concat()));
        if let Some(label) = label {
            self.event(Event::JobOutput {
                owner,
                event: ProcessOutput::Began { label: label.into(), wall: self.env.wall },
            })?;
        }
        self.event(Event::Job { owner, event: tooling::Event::Spawned { owner } })?;
        Ok(owner)
    }

    pub(super) fn pipe(&mut self, owner: Token, pipe: OutputPipe, bytes: &[u8]) -> Result<(), String> {
        self.event(Event::JobOutput {
            owner,
            event: ProcessOutput::Read { pipe, bytes: bytes.into(), at: self.env.now },
        })
    }

    pub(super) fn end_output(&mut self, owner: Token, ending: OutputEnding) -> Result<(), String> {
        self.event(Event::JobOutput { owner, event: ProcessOutput::Ended { ending, wall: self.env.wall } })
    }

    pub(super) fn absent(&mut self, command: &[u8], deliver: bool) -> Result<(), String> {
        let owner = self.spawning(command)?;
        let workspace = self.workspace.expect("checkout prepared");
        assert!(!self.disk.exists(&[translate::dir(workspace).as_slice(), b"/", command].concat()));
        // Discovery drains without a Spawned event or a result file.
        self.event(Event::Job {
            owner,
            event: tooling::Event::Exited { owner, exit: tooling::Exit::Absent, tail: Box::new([]) },
        })?;
        assert!(self.operations.is_empty());
        if deliver {
            self.pushed(false)?;
        }
        assert!(self.report.answer.is_none(), "the discovery must drain before the answer");
        self.event(Event::Job { owner, event: tooling::Event::Gone { owner } })
    }

    fn finish(&mut self, owner: Token, gone_first: bool) -> Result<(), String> {
        let workspace = self.workspace.expect("prepared checkout");
        let fake_dir = translate::dir(workspace);
        // The command leaves its edit uncommitted: the checkout commits it.
        self.disk.write(&[fake_dir.as_slice(), b"/work/code"].concat(), b"checked\n");
        self.disk.write(&[fake_dir.as_slice(), b"/result.json"].concat(), RESULT);
        self.event(Event::Job {
            owner,
            event: tooling::Event::Exited { owner, exit: tooling::Exit::Code(0), tail: Box::new([]) },
        })?;
        let (read_owner, op) = self.operations.pop_front().expect("result read after exit");
        assert_eq!(read_owner, owner);
        let tooling::Request::Read { path, most, .. } = op else { panic!("read result") };
        assert_eq!(path.as_ref(), format!("workspaces/{}/result.json", workspace.raw()).as_bytes());
        assert_eq!(most, 128);
        if gone_first {
            self.event(Event::Job { owner, event: tooling::Event::Gone { owner } })?;
            assert!(self.report.answer.is_none(), "the read still owns the workspace");
        }
        self.event(Event::Job { owner, event: tooling::Event::Read { owner, bytes: Some(RESULT.into()) } })?;
        Ok(())
    }

    pub(super) fn take_create(&mut self) -> (Token, git::Op) {
        let pending = self.held_push.take().expect("job delivery began");
        assert!(matches!(pending.1, git::Op::Create { .. }), "publication must use Create, not Push");
        pending
    }

    pub(super) fn refused_push(&mut self) -> Result<(), String> {
        let (owner, _) = self.held_push.take().expect("job delivery began");
        self.event(Event::Done { owner, done: git::Done::Failed { fault: git::Fault::Refused } })
    }

    pub(super) fn pushed(&mut self, stale: bool) -> Result<(), String> {
        let (owner, op) = self.held_push.take().expect("job delivery began");
        if stale {
            self.forge.advance(REMOTE, b"topic", b"code", b"another writer\n");
        }
        let done = translate::perform(&mut self.forge, &mut self.disk, op);
        self.event(Event::Done { owner, done })?;
        Ok(())
    }
}

/// Drives a complete job through its checkout and process terminals.
pub fn run(seed: u64, case: Case) -> Result<Report, String> {
    let delivers = matches!(case, Case::Delivered | Case::Stale | Case::Cancelled);
    // The hello story advertises trial (jobs.md, 1); the command stories use a fake kind.
    let (kind, limits) =
        if case == Case::Hello { super::trial::declaration() } else { (kind(delivers), crate::limits()) };
    let bound = kind.bound;
    let mut world = World::new(seed, kind, limits);
    world.event(Event::Ready)?;
    assert_eq!(world.report.kinds.as_ref(), [bound]);
    if case != Case::Hello {
        world.assign(case != Case::Undecodable, delivers)?;
        if case != Case::Undecodable {
            let owner = if case == Case::Cancelled {
                world.start_output(b"home/tools/check", b"command `check`")?
            } else {
                world.start(b"home/tools/check")?
            };
            if case == Case::Cancelled {
                world.event(Event::Link(host::LinkDown::Cancel { run: RUN, attempt: ATTEMPT }))?;
                let (kill_owner, op) = world.operations.pop_front().expect("kill on cancel");
                assert_eq!(kill_owner, owner);
                assert_eq!(op, tooling::Request::Kill { owner });
                world.report.kills += 1;
                world.end_output(owner, OutputEnding::Cancelled)?;
                world.event(Event::Job {
                    owner,
                    event: tooling::Event::Exited { owner, exit: tooling::Exit::Signal, tail: Box::new([]) },
                })?;
            } else {
                world.finish(owner, case == Case::GoneBeforeRead)?;
                if delivers {
                    assert!(world.report.answer.is_none(), "wait for the push");
                    world.pushed(case == Case::Stale)?;
                }
            }
            if case != Case::GoneBeforeRead {
                assert!(world.report.answer.is_none(), "wait for Gone");
                assert_eq!(world.domain.workspaces(), 1);
                world.event(Event::Job { owner, event: tooling::Event::Gone { owner } })?;
            }
            assert!(world.operations.is_empty());
            world.event(Event::Job { owner, event: tooling::Event::Gone { owner } })?;
        }
        assert_eq!(world.domain.workspaces(), 0);
        assert_eq!(world.domain.agent().agents(), 0);
        let answer = world.report.answer.as_ref().expect("one answer");
        match case {
            Case::Finished | Case::Delivered | Case::GoneBeforeRead => {
                let host::JobEnding::Finished { result, work } = answer else { panic!("job finished: {answer:?}") };
                assert_eq!(result.as_ref(), RESULT);
                assert_eq!(work.left.is_some(), delivers);
                assert!(work.saved.is_none());
            }
            Case::Stale | Case::Cancelled => {
                let host::JobEnding::Failed { failure, work, .. } = answer else { panic!("job failed") };
                let expected = if case == Case::Stale {
                    host::JobFailure::Undelivered(host::DeliveryOutcome::Stale)
                } else {
                    host::JobFailure::Cancelled(host::Reason::Engine)
                };
                assert_eq!(*failure, expected);
                assert_eq!(*work, host::Work { left: None, saved: None });
            }
            Case::Undecodable => assert!(matches!(
                answer,
                host::JobEnding::Refused(host::JobRefusal::Invalid(host::JobInvalid::Start { .. }))
            )),
            Case::Hello => unreachable!("hello only has no job"),
        }
        world.event(Event::Link(host::LinkDown::Acknowledge { run: RUN, attempt: ATTEMPT }))?;
    }
    let commit = world.forge.branch(REMOTE, b"topic").expect("delivery branch");
    world.report.tree = world.forge.tree(commit);
    world.event(Event::Shutdown { drain: true })?;
    assert_eq!(world.stops, 1);
    assert_eq!(world.domain.kept_answers(), 0);
    Ok(world.report)
}
