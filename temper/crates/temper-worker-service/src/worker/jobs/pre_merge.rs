//! The pre-merge and prepare merge hooks use the job file, hook check and process lanes. The
//! checkout retains the hold until this lane has removed the exchange files
//! and drained the process (temper/docs/design/protocol/tooling.md, 4.3).
use super::{Event, Exit, Hooks, Timeout, Worker, files, hook_failure, hooks, io, joined, root, timeout_why};
use alloc::boxed::Box;
use root::checkout::{DEFAULT_HOOK_SECONDS, HookBudget, HookKind, Left, PreMerge, PreMergeAnswer, PreMergeNote, git};
use skein_json::{document, tokenizer};
use skein_lib::{Decimal, Duration, Token};
use temper_worker_protocol_git::invocation;

const REQUEST: &[u8] = b"request.json";
const RESULT: &[u8] = b"result.json";

#[derive(Debug)]
pub(super) struct Hook {
    job: root::PreMergeJob,
    state: State,
}

#[derive(Debug)]
enum State {
    Checking { kind: HookKind },
    Running(Box<Run>),
}

#[derive(Debug)]
struct Run {
    dir: Box<[u8]>,
    request: Box<[u8]>,
    spawn: Option<io::kernel::Spawn>,
    time: Duration,
    budget: Option<HookBudget>,
    kind: HookKind,
    member: Option<u32>,
    width: usize,
    most: u32,
    stopped: bool,
    phase: Phase,
}

#[derive(Debug)]
enum Phase {
    Clearing,
    Writing,
    Process { exit: Option<ProcessEnd> },
    Reading { code: u8, stderr: Box<[u8]> },
    RemoveResult(Outcome),
    RemoveRequest(Outcome),
}

#[derive(Debug)]
struct ProcessEnd {
    exit: Exit,
    stderr: Box<[u8]>,
    signal: Option<u32>,
}

#[derive(Debug)]
struct Outcome {
    trees: Option<git::Trees>,
    left: Option<Left>,
    text: Box<[u8]>,
    stderr: Box<[u8]>,
}

impl Worker {
    pub(in crate::worker) fn pre_merge_request(&mut self, job: root::PreMergeJob, op: PreMerge) {
        match op {
            PreMerge::Check { at, kind, conflicted } => self.pre_merge_check(job, &at, kind, conflicted),
            PreMerge::Run { at, kind, head, base, seconds, budget, member } => {
                self.pre_merge_run(job, &at, kind, head, base, seconds, budget, member);
            }
            PreMerge::Stop => self.pre_merge_stop(job.hold),
        }
    }

    fn pre_merge_check(&mut self, job: root::PreMergeJob, at: &git::Place, kind: HookKind, conflicted: bool) {
        let dir = job_dir(at);
        let path = kind.path();
        let program = joined(&[&dir, b"/", &at.repository, b"/", path]);
        if !super::relative(&program, self.env.limits.tooling.path_bytes) {
            self.pre_merge_answer(job.hold, refused(hook_failure(path, b"command path bound")));
            return;
        }
        let spawn = self.pre_merge_spawn_spec(&dir, &program, kind);
        let owner = self.next_owner();
        let deadline = self.env.now.saturating_add(job.deadline);
        let mut hooks = Hooks::new(true, job.ceiling);
        if conflicted {
            hooks.conflict = Some(root::tooling::Conflict::Path);
        }
        match self.job_check(owner, spawn, deadline, &program, path, hooks) {
            Ok(()) => {
                self.jobs.pre_merges.insert(owner, Hook { job, state: State::Checking { kind } }).expect("job slots");
            }
            Err(text) => self.pre_merge_answer(job.hold, refused(text)),
        }
    }

    pub(super) fn pre_merge_checked(&mut self, owner: Token, end: hooks::End) {
        let Hook { job, state: State::Checking { kind } } = self.jobs.pre_merges.remove(&owner).expect("drained hook")
        else {
            unreachable!("the probe precedes the run")
        };
        let answer = match end {
            hooks::End::Run { time, .. } => PreMergeAnswer::Found { seconds: time.asked },
            hooks::End::NotRun { exit: Exit::Absent, .. } => PreMergeAnswer::Absent,
            hooks::End::NotRun { exit: Exit::NotRun, tail } => {
                let text = if tail.starts_with(b"hook `") { tail } else { hook_failure(kind.path(), &tail) };
                refused(text)
            }
            hooks::End::NotRun { exit: Exit::Deadline, .. } if job.prepare => {
                self.pre_merge_note(
                    job.run,
                    job.attempt,
                    job.prepare,
                    hook_failure(kind.path(), b"could not check the hook before its deadline"),
                    Box::new([]),
                );
                PreMergeAnswer::Deadline
            }
            hooks::End::NotRun { exit: Exit::Signal | Exit::Deadline, .. } => {
                refused(hook_failure(kind.path(), b"could not check the hook before its deadline"))
            }
            hooks::End::NotRun { exit: Exit::Code(_) | Exit::Time, .. } => unreachable!("a check is not a process"),
        };
        self.pre_merge_answer(job.hold, answer);
    }

    fn pre_merge_spawn_spec(&self, dir: &[u8], program: &[u8], kind: HookKind) -> io::kernel::Spawn {
        let absolute = joined(&[&self.path, b"/", dir]);
        io::kernel::Spawn {
            reach: None,
            program: joined(&[&self.path, b"/", program]),
            args: Box::new([kind.verb().into(), joined(&[&absolute, b"/", REQUEST])]),
            env: Box::new([
                joined(&[b"PATH=", &self.env.limits.tooling.path]),
                joined(&[b"HOME=", &absolute]),
                joined(&[b"TEMPER_JOB=", &absolute]),
                b"LANG=C.UTF-8".as_slice().into(),
            ]),
            root: self.directory.expect("worker root"),
            dir: dir.into(),
            pipes: Box::new([
                io::kernel::Pipe { child: 1, way: io::kernel::Way::Out, parent: None },
                io::kernel::Pipe { child: 2, way: io::kernel::Way::Out, parent: None },
            ]),
        }
    }

    #[expect(clippy::too_many_arguments, reason = "the hook's resolved inputs and attempt budget")]
    fn pre_merge_run(
        &mut self,
        job: root::PreMergeJob,
        at: &git::Place,
        kind: HookKind,
        head: git::Commit,
        base: git::Commit,
        seconds: Option<u32>,
        budget: Option<HookBudget>,
        member: Option<u32>,
    ) {
        let dir = job_dir(at);
        let program = joined(&[&dir, b"/", &at.repository, b"/", kind.path()]);
        let spawn = self.pre_merge_spawn_spec(&dir, &program, kind);
        let asked = seconds.unwrap_or(DEFAULT_HOOK_SECONDS);
        if asked > job.ceiling {
            self.pre_merge_note(
                job.run,
                job.attempt,
                job.prepare,
                root::tooling::cut_text(kind.verb(), asked, job.ceiling),
                Box::new([]),
            );
        }
        let time = Duration::from_secs(u64::from(asked.min(job.ceiling)));
        let time = if job.prepare { time } else { time.min(job.deadline) };
        let head = invocation::hex(head);
        let base = invocation::hex(base);
        let width = head.len().max(base.len());
        let request = joined(&[
            b"{\"version\":1,\"head\":\"",
            &head,
            padding(head.len(), width),
            b"\",\"base\":\"",
            &base,
            padding(base.len(), width),
            b"\"}",
        ]);
        let most = job.most.min(self.env.limits.tooling.file_bytes);
        let owner = self.next_owner();
        let run = Run {
            dir: dir.clone(),
            request,
            spawn: Some(spawn),
            width,
            most,
            time,
            budget,
            kind,
            member,
            stopped: self.aborted.is_some(),
            phase: Phase::Clearing,
        };
        self.jobs.pre_merges.insert(owner, Hook { job, state: State::Running(Box::new(run)) }).expect("job slots");
        self.pre_merge_remove(owner, dir, RESULT);
    }

    pub(super) fn pre_merge_output(&self, owner: Token) -> Option<(Token, Option<u32>)> {
        let hook = self.jobs.pre_merges.get(&owner)?;
        let State::Running(run) = &hook.state else { unreachable!("only a running hook has output") };
        Some((hook.job.owner, run.member))
    }

    fn pre_merge_stop(&mut self, hold: Token) {
        let mut owner = None;
        for (token, hook) in &self.jobs.pre_merges {
            if hook.job.hold == hold {
                owner = Some(*token);
                break;
            }
        }
        let Some(owner) = owner else { return };
        let hook = self.jobs.pre_merges.get_mut(&owner).expect("owned hook");
        match &mut hook.state {
            State::Checking { .. } => self.stop_hook(owner, Exit::Signal),
            State::Running(run) => {
                run.stopped = true;
                let mut child = None;
                for (token, process) in &self.jobs.processes {
                    if process.owner == owner {
                        child = Some(*token);
                        break;
                    }
                }
                if let Some(child) = child {
                    self.jobs
                        .processes
                        .get_mut(&child)
                        .expect("owned process")
                        .kill(io::kernel::Reason::Cancelled, &mut self.io);
                }
            }
        }
    }

    fn pre_merge_remove(&mut self, owner: Token, dir: Box<[u8]>, name: &'static [u8]) {
        let (file, op) = files::File::remove(owner, self.directory.expect("worker root"), dir, name);
        self.job_file(file, op);
    }

    pub(super) fn pre_merge_removed(&mut self, owner: Token, removed: bool) {
        let run = self.pre_merge_running(owner);
        let kind = run.kind;
        match core::mem::replace(&mut run.phase, Phase::Clearing) {
            Phase::Clearing if run.stopped => self.pre_merge_done(owner, failed(kind, b"cancelled", Box::new([]))),
            Phase::Clearing if !removed => {
                self.pre_merge_done(owner, failed(kind, b"could not remove result.json", Box::new([])));
            }
            Phase::Clearing => {
                run.phase = Phase::Writing;
                let path = joined(&[&run.dir, b"/", REQUEST]);
                let bytes = core::mem::replace(&mut run.request, Box::new([]));
                let (file, op) = files::File::write(owner, self.directory.expect("worker root"), path, bytes);
                self.job_file(file, op);
            }
            Phase::RemoveResult(outcome) => {
                let dir = run.dir.clone();
                run.phase = Phase::RemoveRequest(if removed || outcome.left == Some(Left::Deadline) {
                    outcome
                } else {
                    failed(kind, b"could not remove result.json", outcome.stderr)
                });
                self.pre_merge_remove(owner, dir, REQUEST);
            }
            Phase::RemoveRequest(outcome) => self.pre_merge_done(
                owner,
                if removed || outcome.left == Some(Left::Deadline) {
                    outcome
                } else {
                    failed(kind, b"could not remove request.json", outcome.stderr)
                },
            ),
            Phase::Writing | Phase::Process { .. } | Phase::Reading { .. } => unreachable!("no removal in flight"),
        }
    }

    pub(super) fn pre_merge_event(&mut self, owner: Token, event: Event, signal: Option<u32>) {
        let abort = self.aborted.is_some();
        match event {
            Event::Written { written, .. } => {
                let run = self.pre_merge_running(owner);
                let kind = run.kind;
                if !written || abort || run.stopped {
                    return self.pre_merge_cleanup(owner, failed(kind, b"could not write request.json", Box::new([])));
                }
                let time = run.time;
                let budget = run.budget;
                let spawn = run.spawn.take().expect("only one hook process");
                let now = self.env.now;
                if let Some(budget) = budget {
                    let seconds = Decimal::of(time.as_millis().div_euclid(1_000));
                    if !budget.allows(now, time) {
                        let why = joined(&[b"not run: deadline had no room for its ", seconds.as_bytes(), b" s"]);
                        return self.pre_merge_cleanup(owner, outcome(kind, Some(Left::Deadline), &why, Box::new([])));
                    }
                    let job = &self.jobs.pre_merges.get(&owner).expect("owned hook").job;
                    let why = joined(&[b"given ", seconds.as_bytes(), b" s"]);
                    self.pre_merge_note(
                        job.run,
                        job.attempt,
                        job.prepare,
                        hook_failure(kind.path(), &why),
                        Box::new([]),
                    );
                }
                self.pre_merge_running(owner).phase = Phase::Process { exit: None };
                let deadline = now.saturating_add(time);
                // The earlier of the two bounds ends only this preparatory hook.
                self.job_spawn(owner, spawn, deadline, Some(Timeout { line: None, cut_bytes: 0 }), false);
            }
            Event::Exited { exit, tail, .. } => {
                let run = self.pre_merge_running(owner);
                let Phase::Process { exit: saved } = &mut run.phase else { unreachable!("a process is running") };
                *saved = Some(ProcessEnd { exit, stderr: tail, signal });
            }
            Event::Gone { .. } => self.pre_merge_gone(owner),
            Event::Read { bytes, .. } => {
                let run = self.pre_merge_running(owner);
                let Phase::Reading { code, stderr } = core::mem::replace(&mut run.phase, Phase::Clearing) else {
                    unreachable!("pre-merge waits for its own result")
                };
                let outcome = match bytes {
                    Some(bytes) => match parse(&bytes, run.most, run.width, code) {
                        Some(mut parsed) => {
                            // Keep stderr until git accepts the supplied trees.
                            if parsed.trees.is_some() {
                                parsed.stderr = stderr;
                            }
                            parsed
                        }
                        None => failed(run.kind, b"result: not its form", stderr),
                    },
                    None => failed(run.kind, b"result: missing or past its bound", stderr),
                };
                self.pre_merge_cleanup(owner, outcome);
            }
            Event::Spawned { .. } => {}
            Event::Run { .. }
            | Event::Prepared { .. }
            | Event::Stop { .. }
            | Event::TimeCut { .. }
            | Event::CheckExited { .. } => unreachable!("not a pre-merge terminal"),
        }
    }

    fn pre_merge_gone(&mut self, owner: Token) {
        let run = self.pre_merge_running(owner);
        let Phase::Process { exit: Some(ProcessEnd { exit, stderr, signal }) } =
            core::mem::replace(&mut run.phase, Phase::Clearing)
        else {
            unreachable!("exit precedes process release")
        };
        let outcome = match exit {
            Exit::Code(code @ (0 | 3)) if !run.stopped && run.kind == HookKind::PreMerge => {
                let path = joined(&[&run.dir, b"/", RESULT]);
                let most = run.most;
                run.phase = Phase::Reading { code, stderr };
                let (file, op) = files::File::read(owner, self.directory.expect("worker root"), path, most);
                return self.job_file(file, op);
            }
            Exit::Code(0) if !run.stopped => outcome(run.kind, None, b"exit 0", stderr),
            Exit::Code(3) if !run.stopped => outcome(run.kind, Some(Left::Left), b"exit 3", stderr),
            Exit::Code(code) => failed(run.kind, &numbered(b"exit ", u32::from(code)), stderr),
            Exit::Signal => match signal {
                Some(signal) => failed(run.kind, &numbered(b"signal ", signal), stderr),
                None => failed(run.kind, b"could not start", stderr),
            },
            Exit::Time | Exit::Deadline => {
                outcome(run.kind, Some(Left::Time), &timeout_why(run.time.as_millis().div_euclid(1000)), stderr)
            }
            Exit::NotRun | Exit::Absent => unreachable!("only the check can refuse a hook"),
        };
        self.pre_merge_cleanup(owner, outcome);
    }

    fn pre_merge_cleanup(&mut self, owner: Token, outcome: Outcome) {
        let run = self.pre_merge_running(owner);
        let dir = run.dir.clone();
        run.phase = Phase::RemoveResult(outcome);
        self.pre_merge_remove(owner, dir, RESULT);
    }

    fn pre_merge_running(&mut self, owner: Token) -> &mut Run {
        let Hook { state: State::Running(run), .. } = self.jobs.pre_merges.get_mut(&owner).expect("owned hook") else {
            unreachable!("only a running hook touches job files")
        };
        run
    }

    fn pre_merge_done(&mut self, owner: Token, outcome: Outcome) {
        let Hook { job, state: State::Running(run) } = self.jobs.pre_merges.remove(&owner).expect("drained hook")
        else {
            unreachable!("only a running hook has cleanup")
        };
        let Outcome { trees, left, text, stderr } = outcome;
        if left == Some(Left::Deadline) {
            self.pre_merge_note(job.run, job.attempt, job.prepare, text, stderr);
            self.pre_merge_answer(job.hold, PreMergeAnswer::Deadline);
            return;
        }
        let note = PreMergeNote::Said { text, stderr };
        let answer = match run.kind {
            HookKind::PreMerge => PreMergeAnswer::Ran { trees, note },
            HookKind::Merge => PreMergeAnswer::MergeRan { left, note },
        };
        self.pre_merge_answer(job.hold, answer);
    }

    fn pre_merge_answer(&mut self, hold: Token, answer: PreMergeAnswer) {
        self.events.push(root::Event::PreMerge { hold, answer });
    }

    pub(in crate::worker) fn pre_merge_note(
        &mut self,
        run: Token,
        attempt: Token,
        prepare: bool,
        text: Box<[u8]>,
        stderr: Box<[u8]>,
    ) {
        self.notes.push(crate::worker_alone::Note::PreMerge {
            run: run.raw(),
            attempt: attempt.raw(),
            prepare,
            text,
            stderr,
        });
    }
}

fn job_dir(at: &git::Place) -> Box<[u8]> {
    joined(&[b"workspaces/", Decimal::of(at.workspace.raw()).as_bytes()])
}

fn padding(length: usize, width: usize) -> &'static [u8] {
    if length == width { b"" } else { b"000000000000000000000000" }
}

fn numbered(prefix: &[u8], n: u32) -> Box<[u8]> {
    joined(&[prefix, Decimal::of(u64::from(n)).as_bytes()])
}

fn refused(text: Box<[u8]>) -> PreMergeAnswer {
    PreMergeAnswer::Refused { note: PreMergeNote::Said { text, stderr: Box::new([]) } }
}

fn failed(kind: HookKind, why: &[u8], stderr: Box<[u8]>) -> Outcome {
    outcome(kind, Some(Left::Failed), why, stderr)
}

fn outcome(kind: HookKind, left: Option<Left>, why: &[u8], stderr: Box<[u8]>) -> Outcome {
    Outcome { trees: None, left, text: hook_failure(kind.path(), why), stderr }
}

fn parse(bytes: &[u8], most: u32, width: usize, code: u8) -> Option<Outcome> {
    if bytes.len() > skein_lib::usize_of(most) || !bytes.is_ascii() {
        return None;
    }
    let body = bytes.strip_suffix(b"\n").unwrap_or(bytes).strip_suffix(b"}")?;
    let (trees, literal) = if code == 0 {
        let (head, rest) = tree(body.strip_prefix(b"{\"head\":\"")?, width)?;
        let (theirs, rest) = tree(rest.strip_prefix(b",\"base\":\"")?, width)?;
        let (base, rest) = tree(rest.strip_prefix(b",\"merge_base\":\"")?, width)?;
        (Some(git::Trees { head, theirs, base }), rest.strip_prefix(b",\"said\":")?)
    } else {
        (None, body.strip_prefix(b"{\"said\":")?)
    };
    if literal.first() != Some(&b'"') || literal.last() != Some(&b'"') {
        return None;
    }
    let bound = u32::try_from(literal.len()).ok()?;
    let limits = tokenizer::Limits { depth: 0, string: bound, number: 0, chunk: bound.max(1), length: bound };
    let doc = skein_json::parse(literal, &limits, &document::Limits { tokens: 1, text: bound }).ok()?;
    let token = doc.token(0)?;
    if token.kind != document::Kind::String {
        return None;
    }
    Some(Outcome { trees, left: None, text: doc.text(token)?.into(), stderr: Box::new([]) })
}

fn tree(bytes: &[u8], width: usize) -> Option<(git::Commit, &[u8])> {
    let (digits, rest) = bytes.split_at_checked(width)?;
    Some((invocation::object(digits)?, rest.strip_prefix(b"\"")?))
}

#[cfg(test)]
mod tests {
    use super::{Box, parse};

    #[test]
    fn sha1_tree_ids_keep_their_padding_and_must_match_the_repository_width() {
        const SHA1: &[u8] = concat!(
            r#"{"head":"abababababababababababababababababababab","#,
            r#""base":"cdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcd","#,
            r#""merge_base":"efefefefefefefefefefefefefefefefefefefef","said":"read trees"}"#,
            "\n"
        )
        .as_bytes();
        let result = parse(SHA1, 512, 40, 0).expect("SHA-1 tree ids");
        let trees = result.trees.expect("exit 0 supplies trees");
        for (tree, digit) in [(trees.head, 0xab), (trees.theirs, 0xcd), (trees.base, 0xef)] {
            let object = tree.raw();
            let (hex, pad) = object.split_at_checked(20).expect("32-byte id");
            assert_eq!(hex, [digit; 20]);
            assert_eq!(pad, [0; 12]);
        }
        assert!(parse(SHA1, 512, 64, 0).is_none(), "SHA-1 is not a SHA-256 spelling");
        let mut upper: Box<[u8]> = SHA1.into();
        let first = br#"{"head":""#.len();
        *upper.get_mut(first).expect("first digit of the test id") = b'A';
        assert!(parse(&upper, 512, 40, 0).is_none(), "uppercase is not a tree id");
    }
}
