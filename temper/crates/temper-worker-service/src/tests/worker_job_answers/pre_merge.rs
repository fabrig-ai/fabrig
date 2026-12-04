//! The real worker and checkout steps with scripted git, files and children.
use super::{
    MERGE_BASE, MERGE_HEAD, MERGE_RESULT, Worker, hub, merge_answer, merge_assignment, merge_git, merge_worker, root,
};
use crate::testing::{jobs_deadline, jobs_empty, jobs_fire};
use root::checkout::git::{Commit, Done, Fault, Op, Trees};
use skein_io::{self as io, kernel};
use skein_lib::bytes::concat;
use skein_lib::{Decimal, Duration, List, Queue, Time, Token, stream};

const HEAD: Commit = Commit::new(MERGE_HEAD);
const BASE: Commit = Commit::new(MERGE_BASE);
const TREES: Trees = Trees { head: Commit::new([4; 32]), theirs: Commit::new([5; 32]), base: Commit::new([6; 32]) };
const SAID: &[u8] = br#"{"said":"no new maps"}"#;
const REQUEST: &[u8] = concat!(
    r#"{"version":1,"head":"0101010101010101010101010101010101010101010101010101010101010101","#,
    r#""base":"0202020202020202020202020202020202020202020202020202020202020202"}"#
)
.as_bytes();
const REPLAYED: &[u8] = concat!(
    r#"{"head":"0404040404040404040404040404040404040404040404040404040404040404","#,
    r#""base":"0505050505050505050505050505050505050505050505050505050505050505","#,
    r#""merge_base":"0606060606060606060606060606060606060606060606060606060606060606","said":"moved the edit"}"#
)
.as_bytes();
const TIME_FILE: &[u8] = b"[pre-merge]\ntimeout_seconds = 5\n";
const MERGE_TIME_FILE: &[u8] = b"[merge]\ntimeout_seconds = 12\n";
const PREPARE_REQUEST: &[u8] = concat!(
    r#"{"version":1,"repository":"app","main":"0202020202020202020202020202020202020202020202020202020202020202","combine":"merge","hooks":true,"#,
    r#""members":[{"number":1,"branch":"topic","head":"0101010101010101010101010101010101010101010101010101010101010101","#,
    r#""message":"Merge topic","squash":"Topic"}],"upstreams":[],"gates":[]}"#,
).as_bytes();
const STDERR: &[u8] = b"hook stderr tail";
const DIR: kernel::Fd = kernel::Fd::new(40);
const HOOKS: kernel::Fd = kernel::Fd::new(41);
const PRE: kernel::Fd = kernel::Fd::new(42);
const MERGE: kernel::Fd = kernel::Fd::new(43);
const REQUEST_FD: kernel::Fd = kernel::Fd::new(44);
const RESULT_FD: kernel::Fd = kernel::Fd::new(45);
const CONFIG: kernel::Fd = kernel::Fd::new(46);

#[derive(Debug, PartialEq, Eq)]
enum Seen {
    Head(Commit, bool),
    Probe,
    Contents(Commit),
    WritePre(Box<[u8]>),
    SpawnPre,
    RemovedResult,
    Merge(Commit, Option<Trees>),
    ProbeMerge,
    SpawnMerge,
    WritePrepareMerge(Box<[u8]>),
    RemovedRequest,
    Pushed,
}

#[expect(clippy::struct_excessive_bools, reason = "the fixture independently scripts git and the two hook paths")]
struct Case<'a> {
    pre: Result<u32, kernel::Error>,
    config: Option<&'a [u8]>,
    pre_result: Option<&'a [u8]>,
    exit: kernel::Exit,
    cap: Option<u64>,
    ceiling: u32,
    deadline: u64,
    broken: bool,
    hooks_directory: bool,
    merge_hook: bool,
    clean: bool,
    merge_result: Option<&'a [u8]>,
    prepare_merge_mode: Option<u32>,
}

impl Default for Case<'_> {
    fn default() -> Self {
        Self {
            pre: Ok(0o755),
            config: None,
            pre_result: Some(REPLAYED),
            exit: kernel::Exit::Code(0),
            cap: None,
            ceiling: 3_600,
            deadline: 1_000,
            broken: false,
            hooks_directory: true,
            merge_hook: true,
            clean: false,
            merge_result: Some(MERGE_RESULT),
            prepare_merge_mode: None,
        }
    }
}

struct Script<'a> {
    case: Case<'a>,
    seen: List<Seen>,
    result: Option<Box<[u8]>>,
    merged: bool,
    request_present: bool,
}

impl Script<'_> {
    fn saw(&mut self, seen: Seen) {
        self.seen.push(seen).expect("bounded test trace");
    }

    #[expect(clippy::wildcard_enum_match_arm, reason = "other git operations use the shared script")]
    fn git(&mut self, op: Op) -> Done {
        match &op {
            Op::CheckOut { commit, clean, .. } => {
                if self.case.prepare_merge_mode.is_some() {
                    self.merged = false;
                }
                self.saw(Seen::Head(*commit, *clean));
            }
            Op::Contents { theirs, .. } => self.saw(Seen::Contents(*theirs)),
            Op::Merge { theirs, trees, .. } => {
                self.saw(Seen::Merge(*theirs, *trees));
                if self.case.broken && trees.is_some() {
                    return Done::Failed { fault: Fault::Broken };
                }
                self.merged = true;
                if self.case.prepare_merge_mode.is_some() {
                    return Done::conflicted(Box::new([b"CHANGES.txt".as_slice().into()]), false);
                }
                if self.case.clean {
                    return Done::Merged;
                }
            }
            Op::Push { .. } => self.saw(Seen::Pushed),
            _ => {}
        }
        merge_git(op)
    }

    fn open(&mut self, path: &[u8], how: kernel::OpenHow) -> Result<kernel::Done, kernel::Error> {
        use kernel::{Done::Fd, Error::NotFound, OpenHow};
        if path.ends_with(b"/.temper/hooks") {
            assert_eq!(how, OpenHow::DirectoryNoFollow);
            return if self.case.hooks_directory { Ok(Fd(HOOKS)) } else { Err(NotFound) };
        }
        match path {
            b"pre-merge" => {
                assert_eq!(how, OpenHow::PathSiblingFile);
                assert!(!self.merged);
                self.saw(Seen::Probe);
                match self.case.pre {
                    Ok(_) => Ok(Fd(PRE)),
                    Err(error) => Err(error),
                }
            }
            b"merge" => {
                assert_eq!(how, OpenHow::PathSiblingFile);
                assert!(self.merged);
                self.saw(Seen::ProbeMerge);
                if self.case.merge_hook { Ok(Fd(MERGE)) } else { Err(NotFound) }
            }
            // After the merge, the incoming commit's checkout has no config fault.
            b"config.toml" if !self.merged || self.case.prepare_merge_mode.is_some() => {
                if self.case.config.is_some() {
                    Ok(Fd(CONFIG))
                } else {
                    Err(NotFound)
                }
            }
            b"config.toml" => Err(NotFound),
            _ if path.ends_with(b"/request.json") => {
                assert!(!self.request_present, "the preparatory request does not reach the merge command");
                assert_eq!(how, OpenHow::CreateNoFollow { mode: Some(0o600) });
                self.request_present = true;
                Ok(Fd(REQUEST_FD))
            }
            _ if path.ends_with(b"/result.json") => {
                assert_eq!(how, OpenHow::ReadNoFollow);
                if self.result.is_some() { Ok(Fd(RESULT_FD)) } else { Err(NotFound) }
            }
            _ => {
                assert_eq!(how, OpenHow::DirectoryNoFollow);
                assert!(path.starts_with(b"workspaces/"));
                Ok(Fd(DIR))
            }
        }
    }

    #[expect(clippy::wildcard_enum_match_arm, reason = "the simulation refuses any other kernel operation")]
    fn complete(&mut self, worker: &mut Worker, mut submit: kernel::Submit) {
        use kernel::{Done, Op};
        let result = match &mut submit.kind {
            Op::Open { path, how, .. } => self.open(path, *how),
            Op::Close { .. } => Ok(Done::Nothing),
            Op::Stat { fd } => {
                let (mode, size) = match *fd {
                    PRE => (self.case.pre.expect("the hook was opened"), 0),
                    MERGE => (self.case.prepare_merge_mode.unwrap_or(0o755), 0),
                    CONFIG => (0o644, self.case.config.expect("the config was opened").len()),
                    RESULT_FD => (0o644, self.result.as_ref().expect("the result was opened").len()),
                    _ => panic!("unplanned stat"),
                };
                Ok(Done::Stat(kernel::Stat {
                    kind: kernel::Kind::File,
                    mode,
                    owner: 1000,
                    size: u64::try_from(size).expect("bounded test file"),
                    links: 1,
                }))
            }
            Op::Read { fd, buf, at } => {
                let data = match *fd {
                    CONFIG => self.case.config.expect("the config was opened"),
                    RESULT_FD => self.result.as_deref().expect("the result was opened"),
                    _ => panic!("unplanned read"),
                };
                let data = data.get(usize::try_from(*at).expect("bounded offset")..).expect("bounded read offset");
                let count = data.len().min(buf.len());
                for (dst, src) in buf.iter_mut().zip(data) {
                    *dst = *src;
                }
                Ok(Done::Count(u32::try_from(count).expect("bounded read")))
            }
            Op::Write { fd, bytes, at, .. } => {
                assert_eq!((*fd, *at), (REQUEST_FD, 0));
                if !self.merged {
                    self.saw(Seen::WritePre(bytes.clone()));
                } else if self.case.prepare_merge_mode.is_some() {
                    self.saw(Seen::WritePrepareMerge(bytes.clone()));
                }
                Ok(Done::Count(u32::try_from(bytes.len()).expect("bounded write")))
            }
            Op::Remove { dir, name, directory } => {
                assert_eq!((*dir, *directory), (DIR, false));
                match name.as_ref() {
                    b"result.json" if self.result.take().is_some() => {
                        self.saw(Seen::RemovedResult);
                        Ok(Done::Nothing)
                    }
                    b"result.json" => Err(kernel::Error::NotFound),
                    b"request.json" => {
                        if self.case.prepare_merge_mode.is_some() {
                            self.saw(Seen::RemovedRequest);
                        }
                        self.request_present = false;
                        Ok(Done::Nothing)
                    }
                    _ => panic!("unexpected removal"),
                }
            }
            op => panic!("unexpected kernel operation: {op:?}"),
        };
        worker
            .complete(Time::ZERO, kernel::Complete { op: submit.op, kind: submit.kind, result })
            .expect("owned file operation");
    }

    fn spawn(&mut self, worker: &mut Worker, owner: Token, spawn: kernel::Spawn) {
        let pre = spawn.program.ends_with(b"/.temper/hooks/pre-merge");
        let (exit, cap, stderr, result) = if pre {
            self.saw(Seen::SpawnPre);
            let dir = concat(&[b"/worker/", &spawn.dir]);
            assert_eq!(spawn.program, concat(&[&dir, b"/app/.temper/hooks/pre-merge"]));
            assert_eq!(spawn.args.as_ref(), [b"pre-merge".as_slice().into(), concat(&[&dir, b"/request.json"])]);
            assert_eq!(
                spawn.env.as_ref(),
                [
                    b"PATH=/usr/local/bin:/usr/bin:/bin".as_slice().into(),
                    concat(&[b"HOME=", &dir]),
                    concat(&[b"TEMPER_JOB=", &dir]),
                    b"LANG=C.UTF-8".as_slice().into()
                ]
            );
            (self.case.exit, self.case.cap, STDERR, self.case.pre_result)
        } else {
            assert!(self.merged);
            assert!(spawn.program.ends_with(b"/app/.temper/hooks/merge"));
            self.saw(Seen::SpawnMerge);
            if self.case.prepare_merge_mode.is_some() {
                let dir = concat(&[b"/worker/", &spawn.dir]);
                assert_eq!(spawn.program, concat(&[&dir, b"/app/.temper/hooks/merge"]));
                assert_eq!(spawn.args.as_ref(), [b"merge".as_slice().into(), concat(&[&dir, b"/request.json"])]);
                (self.case.exit, self.case.cap, STDERR, self.case.merge_result)
            } else {
                (kernel::Exit::Code(0), None, b"".as_slice(), self.case.merge_result)
            }
        };
        if let Some(result) = result {
            self.result = Some(result.into());
        }
        let child = Token::new(401);
        let error_pipe = Token::new(403);
        let pipes = [Token::new(402), error_pipe];
        let now = Time::ZERO;
        worker.up(now, io::Event::Spawned { owner, child, pipes: Box::new(pipes) });
        for pipe in pipes {
            let Some(io::Request::Stream { stream, .. }) = worker.io().pop() else { panic!("read pipe") };
            assert_eq!(stream, pipe);
        }
        let at = if let Some(cap) = cap {
            let at = now.saturating_add(Duration::from_secs(cap));
            assert_eq!(jobs_deadline(worker), Some(at));
            jobs_fire(
                worker,
                now.saturating_add(Duration::from_secs(cap.checked_sub(1).expect("positive time"))),
                false,
            );
            assert!(worker.io().is_empty(), "the hook gets its whole bound");
            jobs_fire(worker, at, false);
            assert_eq!(
                worker.io().pop(),
                Some(io::Request::Signal {
                    child,
                    signal: kernel::Signal::Kill,
                    to: kernel::Target::Group,
                    reason: kernel::Reason::Deadline,
                })
            );
            at
        } else {
            now
        };
        worker.up(at, io::Event::Exited { owner, exit });
        if !stderr.is_empty() {
            worker.up(at, io::Event::Stream { owner: error_pipe, up: stream::Up::Bytes(stderr.into()) });
            let Some(io::Request::Stream { stream, .. }) = worker.io().pop() else { panic!("read stderr") };
            assert_eq!(stream, error_pipe);
        }
        for pipe in pipes {
            worker.up(at, io::Event::Stream { owner: pipe, up: stream::Up::End });
            assert_eq!(worker.io().pop(), Some(io::Request::Close { entity: pipe }));
        }
        assert_eq!(worker.io().pop(), Some(io::Request::Close { entity: child }));
        worker.up(at, io::Event::Closed { owner });
    }
}

struct Report {
    ending: hub::JobEnding,
    seen: Box<[Seen]>,
    notes: Box<[Logged]>,
}

#[derive(Debug, PartialEq, Eq)]
struct Logged {
    text: Box<[u8]>,
    stderr: Box<[u8]>,
}

impl Report {
    fn saw_sequence(&self, ops: &[Seen]) -> bool {
        for window in self.seen.windows(ops.len()) {
            if window == ops {
                return true;
            }
        }
        false
    }

    fn result(&self) -> &[u8] {
        let hub::JobEnding::Finished { result, .. } = &self.ending else { panic!("{:?}", self.ending) };
        result
    }

    fn assert_text(&self, text: &[u8]) {
        assert_eq!(
            self.result(),
            concat(&[br#"{"pre-merge":""#, text, b"\",", MERGE_RESULT.strip_prefix(b"{").expect("test result object")])
                .as_ref()
        );
        assert!(self.seen.contains(&Seen::Pushed), "the advisory hook does not spend a try");
    }
}

#[expect(clippy::wildcard_enum_match_arm, reason = "all non-git requests use the real service routing")]
fn run(case: Case<'_>) -> Report {
    let prepare = case.prepare_merge_mode.is_some();
    let (mut worker, mut peer) = if prepare { prepare_worker() } else { merge_worker() };
    let mut event = merge_assignment();
    let root::Event::AssignJob { job, items: Ok(items), spec: Ok(spec) } = &mut event else { unreachable!() };
    if prepare {
        job.kind = super::JobKind(1);
        items.repositories[0].start = root::wire::Start::Commit { commit: MERGE_BASE };
        spec.command = Box::new([]);
        spec.request = PREPARE_REQUEST.into();
    }
    job.deadline = Duration::from_secs(case.deadline);
    items.hook_timeout_max_seconds = case.ceiling;
    let mut script =
        Script { case, seen: List::with_capacity(32), result: None, merged: false, request_present: false };
    let mut out = Queue::uncapped();
    root::step(&mut worker.root, &worker.env, event, &mut out);
    for _ in 0..256_u32 {
        if let Some(request) = out.pop() {
            match request {
                root::Request::Io { owner, op, .. } => {
                    let done = script.git(op);
                    root::step(&mut worker.root, &worker.env, root::Event::Done { owner, done }, &mut out);
                }
                root::Request::Link(hub::LinkUp::Output { run, attempt, output }) => {
                    root::step(
                        &mut worker.root,
                        &worker.env,
                        root::Event::Link(hub::LinkDown::OutputKept { run, attempt, output: output.number }),
                        &mut out,
                    );
                }
                other => worker.route(other),
            }
        } else if let Some(event) = worker.events.pop() {
            root::step(&mut worker.root, &worker.env, event, &mut out);
        } else if let Some(submit) = worker.submitted().pop() {
            script.complete(&mut worker, submit);
        } else if worker.root.kept_answers() != 0 {
            assert!(jobs_empty(&worker));
            let (answer, _) = merge_answer(&mut peer, &mut worker);
            let hub::LinkUp::JobAnswer { answer: ending, .. } = answer else { panic!("missing answer") };
            let mut notes = List::with_capacity(5);
            for _ in 0..worker.notes().len() {
                let note = worker.notes().pop().expect("queued note");
                if let crate::worker_alone::Note::PreMerge { run, attempt, text, stderr, .. } = note {
                    assert_eq!((run, attempt), (super::JOB.raw(), 2));
                    notes.push(Logged { text, stderr }).expect("hook outcome and ceiling note");
                }
            }
            if prepare {
                assert!(!script.request_present && script.result.is_none(), "exchange files gone before answer");
            }
            return Report { ending, seen: script.seen.into_boxed(), notes: notes.into_boxed() };
        } else {
            let Some(io::Request::Spawn { owner, spawn }) = worker.io().pop() else {
                panic!("unsettled script: {:?}", script.seen)
            };
            script.spawn(&mut worker, owner, spawn);
        }
    }
    panic!("bounded script did not finish")
}

fn prepare_worker() -> (Worker, crate::tests::fixtures::worker_peers::LinkPeer) {
    use crate::tests::fixtures;
    let mut worker = fixtures::started_worker().worker;
    worker.env.limits.checkout.conflicts = 1;
    worker.env.limits.checkout.path_bytes = 128;
    worker.root = root::Domain::new(&worker.env.limits, crate::worker_settings::job_kinds());
    let mut peer = fixtures::worker_peers::LinkPeer::new();
    peer.open(&mut worker);
    (worker, peer)
}

fn prepare_case() -> Case<'static> {
    Case {
        prepare_merge_mode: Some(0o755),
        pre: Err(kernel::Error::NotFound),
        exit: kernel::Exit::Code(3),
        merge_result: Some(b"not a result the prepare reads"),
        ..Case::default()
    }
}

#[test]
fn a_prepare_merge_hook_runs_with_the_member_exchange() {
    let report = run(prepare_case());
    assert!(report.saw_sequence(&[
        Seen::Head(HEAD, true),
        Seen::Probe,
        Seen::Merge(BASE, None),
        Seen::ProbeMerge,
        Seen::WritePrepareMerge(REQUEST.into()),
        Seen::SpawnMerge,
        Seen::RemovedResult,
        Seen::RemovedRequest,
    ]));
    assert_eq!(
        report.result(),
        br#"{"conflicts":[{"member":1,"with":"branch","files":["CHANGES.txt"],"cut":false,"left":"left"}]}"#
    );
}

#[test]
fn prepare_merge_refuses_nonexecutables_and_bad_time_files() {
    for (mode, config, why) in [
        (0o644, Some(MERGE_TIME_FILE), b"not executable".as_slice()),
        (0o755, Some(b"[merge]\ntimeout_seconds = false\n".as_slice()), b"config.toml".as_slice()),
    ] {
        let report = run(Case { prepare_merge_mode: Some(mode), config, ..prepare_case() });
        assert!(!report.seen.contains(&Seen::SpawnMerge));
        assert!(skein_lib::bytes::find(&report.notes.last().expect("hook refusal").text, why).is_some());
        assert_eq!(
            report.result(),
            br#"{"conflicts":[{"member":1,"with":"branch","files":["CHANGES.txt"],"cut":false,"left":"failed"}]}"#
        );
    }
}

#[test]
fn prepare_kills_the_merge_hook_group_at_its_ceiling() {
    const CEILING: u32 = 5;
    let report = run(Case {
        config: Some(MERGE_TIME_FILE),
        ceiling: CEILING,
        cap: Some(u64::from(CEILING)),
        exit: kernel::Exit::Signal(9),
        ..prepare_case()
    });
    assert!(report.saw_sequence(&[Seen::SpawnMerge, Seen::RemovedResult, Seen::RemovedRequest]));
    let [_, cut, ..] = report.notes.as_ref() else { panic!("the prepare's hook notes") };
    assert_eq!(&*cut.text, b"hook `.temper/hooks/merge`: asks 12 s, past the project's ceiling: runs at 5 s");
    assert_eq!(
        report.result(),
        br#"{"conflicts":[{"member":1,"with":"branch","files":["CHANGES.txt"],"cut":false,"left":"time"}]}"#
    );
}

#[test]
fn a_pre_merge_hook_runs_between_checkout_and_the_merge_from_its_trees() {
    let report = run(Case { config: Some(TIME_FILE), ..Case::default() });
    assert_eq!(
        report.seen.as_ref(),
        [
            Seen::Head(HEAD, true),
            Seen::Probe,
            Seen::Contents(BASE),
            Seen::WritePre(REQUEST.into()),
            Seen::SpawnPre,
            Seen::RemovedResult,
            Seen::Head(HEAD, true),
            Seen::Merge(BASE, Some(TREES)),
            Seen::ProbeMerge,
            Seen::SpawnMerge,
            Seen::Pushed
        ]
    );
    report.assert_text(b"moved the edit");
    assert_eq!(report.notes.as_ref(), &[Logged { text: b"moved the edit".as_slice().into(), stderr: Box::new([]) }]);
}

#[test]
fn an_absent_pre_merge_hook_has_no_contents_spawn_or_member() {
    for hooks_directory in [false, true] {
        let report =
            run(Case { hooks_directory, pre: Err(kernel::Error::NotFound), merge_hook: false, ..Case::default() });
        let expected: &[Seen] = if hooks_directory {
            &[Seen::Head(HEAD, true), Seen::Probe, Seen::Merge(BASE, None), Seen::ProbeMerge]
        } else {
            &[Seen::Head(HEAD, true), Seen::Merge(BASE, None)]
        };
        assert_eq!(report.seen.as_ref(), expected);
        assert_eq!(report.result(), br#"{"settled":[],"hook":"none"}"#);
        assert_eq!(report.notes.as_ref(), &[]);
    }
}

#[test]
fn a_failed_pre_merge_rechecks_the_head_and_uses_the_plain_merge() {
    let oversized = [b'x'; 513];
    for (exit, pre_result, why) in [
        (kernel::Exit::Code(2), Some(REPLAYED), "exit 2"),
        (kernel::Exit::Signal(15), Some(REPLAYED), "signal 15"),
        (kernel::Exit::Code(0), None, "result: missing or past its bound"),
        (kernel::Exit::Code(0), Some(oversized.as_slice()), "result: missing or past its bound"),
        (kernel::Exit::Code(0), Some(SAID), "result: not its form"),
        (kernel::Exit::Code(0), Some(br#"{ "said":"x"}"#.as_slice()), "result: not its form"),
    ] {
        let report = run(Case { pre_result, exit, ..Case::default() });
        report.assert_text(&concat(&[b"hook `.temper/hooks/pre-merge`: ", why.as_bytes()]));
        assert!(report.saw_sequence(&[Seen::Head(HEAD, true), Seen::Merge(BASE, None)]));
        assert_eq!(report.notes.first().expect("pre-merge note").stderr.as_ref(), STDERR);
    }
}

#[test]
fn broken_supplied_trees_are_followed_by_a_clean_checkout_and_plain_merge() {
    let report = run(Case { broken: true, ..Case::default() });
    assert!(report.saw_sequence(&[Seen::Merge(BASE, Some(TREES)), Seen::Head(HEAD, true), Seen::Merge(BASE, None)]));
    report.assert_text(b"hook `.temper/hooks/pre-merge`: its trees did not merge");
    assert_eq!(report.notes.first().expect("pre-merge note").stderr.as_ref(), STDERR);
}

#[test]
fn pre_merge_times_kill_the_group_at_the_config_default_ceiling_or_job_bound() {
    for (config, ceiling, deadline, cap) in [
        (Some(TIME_FILE), 3_600, 1_000, 5),
        (None, 3_600, 1_000, 600),
        (Some(TIME_FILE), 3, 1_000, 3),
        (None, 300, 1_000, 300),
        (Some(TIME_FILE), 3_600, 4, 4),
        (None, 3_600, 4, 4),
    ] {
        let report =
            run(Case { config, exit: kernel::Exit::Signal(9), cap: Some(cap), ceiling, deadline, ..Case::default() });
        let text = concat(&[b"hook `.temper/hooks/pre-merge`: ran past its ", Decimal::of(cap).as_bytes(), b" s"]);
        report.assert_text(&text);
        let logged = report.notes.last().expect("pre-merge note");
        assert_eq!(logged.text, text);
        assert_eq!(logged.stderr.as_ref(), STDERR);
        if ceiling < 600 && u64::from(ceiling) == cap {
            let asked = if config.is_some() { 5 } else { 600 };
            assert_eq!(
                report.notes.first().expect("pre-merge note").text,
                root::tooling::cut_text(b"pre-merge", asked, ceiling)
            );
        }
    }
}

#[test]
fn a_refused_pre_merge_hook_is_not_spawned_and_its_reason_is_reported() {
    for (pre, config, why) in [
        (Ok(0o644), None, "not executable"),
        (Err(kernel::Error::TooManyLinks), None, "a link that names no regular file beside it"),
        (
            Ok(0o755),
            Some(b"[pre-merge]\ntimeout_seconds = 0\n".as_slice()),
            ".temper/hooks/config.toml:2: a value of 0",
        ),
    ] {
        let report = run(Case { pre, config, ..Case::default() });
        assert_eq!(
            report.seen.as_ref(),
            [
                Seen::Head(HEAD, true),
                Seen::Probe,
                Seen::Merge(BASE, None),
                Seen::ProbeMerge,
                Seen::SpawnMerge,
                Seen::Pushed
            ]
        );
        report.assert_text(&concat(&[b"hook `.temper/hooks/pre-merge`: ", why.as_bytes()]));
    }
}

#[test]
fn pre_merge_exit_three_says_why_on_both_no_command_results() {
    for clean in [false, true] {
        let report = run(Case {
            pre_result: Some(SAID),
            exit: kernel::Exit::Code(3),
            merge_hook: false,
            clean,
            ..Case::default()
        });
        let expected: &[u8] = if clean {
            br#"{"pre-merge":"no new maps","settled":[]}"#
        } else {
            br#"{"pre-merge":"no new maps","settled":[],"hook":"none"}"#
        };
        assert_eq!(report.result(), expected);
        assert_eq!(report.seen.contains(&Seen::Pushed), clean);
        assert!(report.seen.contains(&Seen::Merge(BASE, None)));
    }
}

#[test]
fn the_pre_merge_member_uses_only_the_available_result_bytes() {
    let pre_result = br#"{"said":"\u00e9\n\"more"}"#;
    let body = concat(&[br#"{"settled":[],"left":[""#, &[b'x'; 464], b"\"]}"]);
    // 512 minus a 490-byte original leaves 22 bytes: the member and ellipsis,
    // plus the two-byte character and a two-byte escape, but not the quote.
    assert_eq!(body.len(), 490);
    let report = run(Case {
        pre_result: Some(pre_result),
        exit: kernel::Exit::Code(3),
        merge_result: Some(body.as_ref()),
        ..Case::default()
    });
    assert_eq!(
        report.result(),
        concat(&["{\"pre-merge\":\"é\\n...\",".as_bytes(), body.strip_prefix(b"{").expect("test result object")])
            .as_ref()
    );
    assert_eq!(report.result().len(), 512);
    let body = concat(&[br#"{"settled":[],"left":[""#, &[b'x'; 474], b"\"]}"]);
    let report = run(Case {
        pre_result: Some(pre_result),
        exit: kernel::Exit::Code(3),
        merge_result: Some(body.as_ref()),
        ..Case::default()
    });
    assert_eq!(report.result(), body.as_ref(), "no room for even the ellipsis");
}

#[test]
fn the_merge_command_cannot_reuse_the_pre_merge_result() {
    let report = run(Case { merge_result: None, ..Case::default() });
    let hub::JobEnding::Failed { failure: hub::JobFailure::Failed, detail, .. } = report.ending else {
        panic!("a merge with no result fails: {:?}", report.ending);
    };
    assert_eq!(detail.as_ref(), b"read result.json failed or past bound after exit 0: ");
    assert!(report.seen.contains(&Seen::SpawnMerge));
    assert!(!report.seen.contains(&Seen::Pushed));
}
