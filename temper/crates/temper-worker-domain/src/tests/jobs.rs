//! Jobs through the root's protocol boundary (temper/docs/design/domain/worker/jobs.md).

use alloc::boxed::Box;
use jig_domain_link::{JobBound, JobKind};
use skein_lib::{Duration, List, Queue, Token, Writer};

use super::{fixtures, harness::Harness};
use crate::checkout::git::{Commit, Done, Op};
use crate::{Domain, Event, Request, host, tooling, wire};

const CHECK_KIND: JobKind = JobKind(100);

fn joined(parts: &[&[u8]]) -> Box<[u8]> {
    let mut length = 0_usize;
    for part in parts {
        length = length.checked_add(part.len()).expect("test path length");
    }
    let mut out = Writer::new(length);
    for part in parts {
        out.put(part).expect("measured test path");
    }
    out.finish()
}

fn pushed(rows: &[Request]) -> bool {
    for row in rows {
        if let Request::Io { op: Op::Push { .. }, .. } = row {
            return true;
        }
    }
    false
}

fn requested(rows: &[Request]) -> bool {
    for row in rows {
        if let Request::Job { .. } = row {
            return true;
        }
    }
    false
}

fn kind(delivers: bool) -> tooling::Kind {
    tooling::Kind {
        bound: JobBound { kind: CHECK_KIND, spec: 128, result: 128, deadline: Duration::from_secs(10) },
        verb: Box::from(b"check".as_slice()),
        delivers,
    }
}

fn harness(delivers: bool) -> Harness {
    harness_for(kind(delivers))
}

fn harness_for(declared: tooling::Kind) -> Harness {
    let mut h = Harness::new();
    h.env.limits.host.detail_bytes = 128;
    h.domain = Domain::new(&h.env.limits, Box::new([declared]));
    h.step(Event::Ready);
    h
}

fn assignment(decoded: bool, writable: bool) -> Event {
    let mut items = fixtures::items(&[b"home", b"work"]);
    if writable {
        items.repositories[1].access = wire::Access::Writable {
            offer: None,
            push: Box::from(b"topic".as_slice()),
            landing: None,
            expected: None,
            delivered: None,
            pin: None,
        };
    }
    let job = host::JobAssignment {
        run: fixtures::RUN,
        attempt: fixtures::ATTEMPT,
        kind: CHECK_KIND,
        spec: Box::from(b"spec".as_slice()),
        deadline: Duration::from_secs(5),
        workspace: Some(host::Workspace { workstream: fixtures::WORKSTREAM, items: Token::new(0) }),
        grants: Box::new([]),
    };
    let spec = if decoded {
        Ok(wire::JobSpec {
            finish: None,
            write: None,
            land: None,
            trial: None,
            warm: None,
            command: Box::from(b"home/tools/check".as_slice()),
            request: Box::from(b"request".as_slice()),
            refusal: false,
            result: 512,
            outdated: false,
        })
    } else {
        Err(wire::Undecodable)
    };
    Event::AssignJob { job, items: Ok(items), spec }
}

/// The scripted git boundary settles only the checkout's operations.
fn git(h: &mut Harness, initial: Box<[Request]>, stale: bool) -> Box<[Request]> {
    let mut pending = Queue::uncapped();
    for row in initial {
        pending.push(row);
    }
    let mut rows = List::with_capacity(128);
    for _ in 0..128_u32 {
        let Some(row) = pending.pop() else { return rows.into_boxed() };
        if let Request::Io { owner, op, .. } = &row {
            let done = match op {
                Op::ChatFiles { .. } => unreachable!("this fixture has no chat files"),
                Op::Base { .. } => unreachable!("this fixture runs no base updates"),
                Op::Documents { .. } => unreachable!("not a documents fixture"),
                Op::Fetch { .. } => Done::Fetched { commit: Commit::new([1; 32]) },
                Op::Commit { title, body, at, .. } => {
                    assert_eq!(title.as_ref(), b"job 100");
                    assert!(body.is_empty());
                    assert_eq!(at.repository.as_ref(), b"work");
                    Done::Committed { commit: Commit::new([2; 32]) }
                }
                Op::Push { at, commit, .. } => {
                    assert_eq!(at.repository.as_ref(), b"work");
                    assert_eq!(*commit, Commit::new([2; 32]));
                    if stale { Done::Rejected } else { Done::Succeeded }
                }
                Op::PushLeased { .. } | Op::Tracked { .. } => panic!("this fixture does not finish"),
                Op::DiffPaths { .. } | Op::ProjectHead { .. } | Op::WriteFiles { .. } => {
                    panic!("this job scripts no design delivery")
                }
                Op::Replay { .. } | Op::FinishHook { .. } => unreachable!("not a copy"),
                Op::Brings { .. } => Done::Brings { brings: false },
                Op::Message { .. } | Op::CommitMessages { .. } => panic!("this fixture has no commit messages"),
                Op::IsAncestor { .. } => Done::IsAncestor { contains: true },
                Op::Reds { .. }
                | Op::Reset { .. }
                | Op::Pack { .. }
                | Op::Point { .. }
                | Op::Counts { .. }
                | Op::Store { .. }
                | Op::Keep { .. }
                | Op::Make { .. }
                | Op::Clone { .. }
                | Op::CopyBase { .. }
                | Op::Create { .. }
                | Op::CheckOut { .. }
                | Op::Contents { .. } => Done::Succeeded,
                Op::Merge { .. } => Done::Merged,
            };
            for request in h.step(Event::Done { owner: *owner, done }) {
                pending.push(request);
            }
        }
        rows.push(row).expect("bounded checkout script");
    }
    panic!("checkout settles");
}

fn owner(rows: &[Request]) -> Token {
    for row in rows {
        if let Request::Job { owner, op: tooling::Request::Write { bytes, .. } } = row {
            assert_eq!(bytes.as_ref(), b"request");
            return *owner;
        }
    }
    panic!("job writes its request: {rows:?}");
}

fn job(h: &mut Harness, owner: Token, event: tooling::Event) -> Box<[Request]> {
    h.step(Event::Job { owner, event })
}

fn running(h: &mut Harness, writable: bool) -> Token {
    running_assignment(h, assignment(true, writable))
}

fn running_assignment(h: &mut Harness, event: Event) -> Token {
    let rows = h.step(event);
    let rows = git(h, rows, false);
    let owner = owner(&rows);
    let rows = job(h, owner, tooling::Event::Written { owner, written: true });
    let [Request::Job { op: tooling::Request::Spawn { .. }, .. }] = rows.as_ref() else { panic!("job spawns") };
    assert!(job(h, owner, tooling::Event::Spawned { owner }).is_empty());
    assert_eq!(h.domain.hosting().len(), 1);
    owner
}

fn result(h: &mut Harness, owner: Token) -> Box<[Request]> {
    let rows = job(h, owner, tooling::Event::Exited { owner, exit: tooling::Exit::Code(0), tail: Box::new([]) });
    let [Request::Job { op: tooling::Request::Read { .. }, .. }] = rows.as_ref() else {
        panic!("job reads its result")
    };
    job(h, owner, tooling::Event::Read { owner, bytes: Some(Box::from(b"result".as_slice())) })
}

fn answer(rows: &[Request]) -> &host::JobEnding {
    let mut answer = None;
    for row in rows {
        if let Request::JobAnswer { run, attempt, answer: ending, .. } = row {
            assert_eq!((*run, *attempt), (fixtures::RUN, fixtures::ATTEMPT));
            assert!(answer.replace(ending).is_none(), "one job answer");
        }
    }
    answer.expect("job answers")
}

/// temper/docs/design/domain/worker/jobs.md.
#[test]
fn the_hello_states_the_job_capabilitys_kinds() {
    let mut h = harness(false);
    let rows = h.step(Event::Ready);
    let [Request::Hello { hello, .. }] = rows.as_ref() else { panic!("one hello") };
    assert_eq!(hello.jobs.as_ref(), &[kind(false).bound]);
}

/// temper/docs/design/domain/worker/jobs.md.
#[test]
fn a_job_runs_its_command_in_its_prepared_checkout_and_answers_its_result() {
    let mut h = harness(false);
    let rows = h.step(assignment(true, false));
    let rows = git(&mut h, rows, false);
    let owner = owner(&rows);
    let directory = crate::workspace::job_directory(&h.domain, *h.domain.jobs.get(&owner).unwrap()).0;
    let number = skein_lib::Decimal::of(directory.raw());
    let path = joined(&[b"workspaces/".as_slice(), number.as_bytes()]);
    for row in &rows {
        if let Request::Job { op: tooling::Request::Write { path: request, .. }, .. } = row {
            assert_eq!(request.as_ref(), joined(&[path.as_ref(), b"/request.json"]).as_ref());
        }
    }
    let rows = job(&mut h, owner, tooling::Event::Written { owner, written: true });
    let [Request::Job { op: tooling::Request::Spawn { program, dir, args, .. }, .. }] = rows.as_ref() else {
        panic!("spawn after request write: {rows:?}");
    };
    assert_eq!(dir.as_ref(), path.as_ref());
    assert_eq!(program.as_ref(), joined(&[path.as_ref(), b"/home/tools/check"]).as_ref());
    assert_eq!(args[1].as_ref(), b"check");
    job(&mut h, owner, tooling::Event::Spawned { owner });
    assert!(result(&mut h, owner).is_empty(), "the answer waits for Gone");
    assert_eq!(h.domain.workspaces(), 1);
    let rows = job(&mut h, owner, tooling::Event::Gone { owner });
    assert_eq!(
        answer(&rows),
        &host::JobEnding::Finished {
            result: Box::from(b"result".as_slice()),
            work: host::Work { left: None, saved: None },
        }
    );
    assert_eq!(h.domain.workspaces(), 0);
    assert_eq!(h.domain.hosting().len(), 0);
    assert!(h.domain.job_specs.is_empty());
    assert_eq!(h.domain.items.len(), 1);
    let replay = h.step(Event::Ready);
    assert_eq!(answer(&replay), answer(&rows));
    h.step(Event::Link(host::LinkDown::Acknowledge { run: fixtures::RUN, attempt: fixtures::ATTEMPT }));
    assert!(h.domain.items.is_empty());
}

/// temper/docs/design/domain/worker/jobs.md.
#[test]
fn a_delivering_kinds_job_pushes_its_writable_repositorys_head_before_answering() {
    let mut h = harness(true);
    let owner = running(&mut h, true);
    let rows = result(&mut h, owner);
    let [Request::Io { op: Op::Commit { .. }, .. }] = rows.as_ref() else { panic!("job delivers through commit") };
    assert_eq!(h.domain.kept_answers(), 0);
    let rows = git(&mut h, rows, false);
    assert!(pushed(&rows));
    assert_eq!(h.domain.workspaces(), 1, "Gone still holds the checkout");
    let rows = job(&mut h, owner, tooling::Event::Gone { owner });
    let host::JobEnding::Finished { result, work } = answer(&rows) else { panic!("delivered") };
    assert_eq!(result.as_ref(), b"result");
    assert!(work.left.is_some());
    assert!(work.saved.is_none());
    assert_eq!(h.domain.workspaces(), 0);
}

/// temper/docs/design/domain/worker/jobs.md.
#[test]
fn a_delivering_jobs_stale_push_answers_failed_undelivered() {
    let mut h = harness(true);
    let owner = running(&mut h, true);
    let rows = result(&mut h, owner);
    git(&mut h, rows, true);
    let rows = job(&mut h, owner, tooling::Event::Gone { owner });
    let host::JobEnding::Failed { failure, work, .. } = answer(&rows) else { panic!("stale delivery fails") };
    assert_eq!(*failure, host::JobFailure::Undelivered(host::DeliveryOutcome::Stale));
    assert_eq!(*work, host::Work { left: None, saved: None });
}

/// temper/docs/design/domain/worker/jobs.md.
#[test]
fn a_jobs_workflow_refusal_names_the_fault_and_git_reason_for_operators() {
    use crate::checkout::git::{Fault, PushDiagnostic};
    const REASON: &[u8] = b"refusing to allow a GitHub App to create or update workflow `.github/workflows/ci.yml` without `workflows` permission";
    let expected = joined(&[b"delivery Failed: push: Workflows: ", REASON]);
    let mut h = Harness::new();
    h.env.limits.host.detail_bytes = u32::try_from(expected.len()).expect("short operator line");
    h.domain = Domain::new(&h.env.limits, Box::new([kind(true)]));
    h.step(Event::Ready);
    let owner = running(&mut h, true);
    let rows = result(&mut h, owner);
    let [Request::Io { owner: hold, op: Op::Commit { .. }, .. }] = rows.as_ref() else { panic!("job commits") };
    let rows = h.step(Event::Done { owner: *hold, done: Done::Committed { commit: Commit::new([2; 32]) } });
    let [Request::Io { owner: hold, op: Op::Push { .. }, .. }] = rows.as_ref() else { panic!("job pushes: {rows:?}") };
    h.step(Event::Done {
        owner: *hold,
        done: Done::FailedWithOutput { fault: Fault::Workflows, diagnostic: PushDiagnostic::new(REASON, 0) },
    });
    let rows = job(&mut h, owner, tooling::Event::Gone { owner });
    let host::JobEnding::Failed { detail, .. } = answer(&rows) else { panic!("workflow refusal fails delivery") };
    assert_eq!(*detail, expected);
}

/// temper/docs/design/domain/worker/jobs.md.
#[test]
fn a_cancelled_job_is_killed_and_answered_once_its_processes_are_gone() {
    let mut h = harness(true);
    let owner = running(&mut h, true);
    let rows = h.step(Event::Link(host::LinkDown::Cancel { run: fixtures::RUN, attempt: fixtures::ATTEMPT }));
    assert_eq!(rows.as_ref(), &[Request::Job { owner, op: tooling::Request::Kill { owner } }]);
    assert!(
        job(&mut h, owner, tooling::Event::Exited { owner, exit: tooling::Exit::Code(0), tail: Box::new([]) })
            .is_empty()
    );
    assert_eq!(h.domain.workspaces(), 1);
    let rows = job(&mut h, owner, tooling::Event::Gone { owner });
    let host::JobEnding::Failed { failure, work, .. } = answer(&rows) else { panic!("cancelled") };
    assert_eq!(*failure, host::JobFailure::Cancelled(host::Reason::Engine));
    assert_eq!(*work, host::Work { left: None, saved: None });
    assert!(job(&mut h, owner, tooling::Event::Gone { owner }).is_empty());
    assert_eq!(h.domain.workspaces(), 0);
}

fn refuses_assignment(job_kind: JobKind, decoded: bool, prefixes: bool, why: &[u8]) {
    let mut declared = kind(false);
    declared.bound.kind = job_kind;
    let mut h = harness_for(declared);
    let Event::AssignJob { mut job, items: Ok(mut items), spec } = assignment(decoded, false) else {
        panic!("a job with decoded items")
    };
    job.kind = job_kind;
    if prefixes {
        items.repositories.first_mut().expect("the home repository").access =
            wire::Access::Prefixes { branches: Box::new([Box::from(b"topic".as_slice())]) };
    }
    let rows = h.step(Event::AssignJob { job, items: Ok(items), spec });
    assert_eq!(
        answer(&rows),
        &host::JobEnding::Refused(host::JobRefusal::Invalid(host::JobInvalid::Start { why: Box::from(why) })),
        "kind {job_kind:?}, prefixes {prefixes}"
    );
    assert_eq!(rows.len(), 1, "the refusal is the only request");
    assert!(h.domain.job_specs.is_empty());
    assert!(h.domain.items.is_empty());
    assert_eq!(h.domain.workspaces(), 0);
}

/// temper/docs/design/domain/worker/jobs.md, 3.
#[test]
fn a_job_whose_spec_did_not_decode_is_refused_its_start() {
    const PREPARE: JobKind = JobKind(1);
    const MERGE: JobKind = JobKind(3);
    const CLOSE: JobKind = JobKind(4);
    for (job_kind, prefixes) in [(PREPARE, true), (PREPARE, false), (MERGE, false), (CLOSE, false), (CHECK_KIND, false)]
    {
        refuses_assignment(job_kind, false, prefixes, b"job spec");
    }
}

/// temper/docs/design/domain/worker/jobs.md, 3.
#[test]
fn an_undecodable_finish_spec_names_finish_in_its_refusal() {
    refuses_assignment(tooling::FINISH_KIND, false, false, b"finish job spec");
}

/// temper/docs/design/domain/worker/jobs.md, 3.
#[test]
fn a_decoded_non_prepare_job_is_refused_prefix_access() {
    refuses_assignment(CHECK_KIND, true, true, b"prefixes require temper prepare");
}

/// temper/docs/design/domain/worker/jobs.md.
#[test]
fn a_job_retry_during_preparation_keeps_the_first_decoded_spec() {
    let mut h = harness(false);
    let preparing = h.step(assignment(true, false));
    assert!(h.step(assignment(false, false)).is_empty());
    let rows = git(&mut h, preparing, false);
    assert!(requested(&rows), "the first, decoded spec starts");
    let owner = owner(&rows);
    let rows = h.step(Event::Shutdown { drain: false });
    assert_eq!(&*rows, [Request::Link(host::LinkUp::Draining)], "at-once shutdown schedules the job's cancellation");
    crate::resume(&mut h.domain, &h.env, &mut h.out);
    let mut stopped = List::with_capacity(h.out.len());
    while let Some(row) = h.out.pop() {
        stopped.push(row).expect("shutdown outputs");
    }
    let stopped = stopped.into_boxed();
    assert!(!requested(&stopped), "a pending write stops without spawning");
    let host::JobEnding::Failed { failure, .. } = answer(&stopped) else { panic!("shutdown cancels the job") };
    assert_eq!(*failure, host::JobFailure::Cancelled(host::Reason::Shutdown));
    h.domain.reclaim();
    // The root drains the cancellation's hand-offs through its entry point.
    let rows = h.step(Event::Job { owner, event: tooling::Event::Written { owner, written: true } });
    assert!(!requested(&rows), "a late write cannot spawn a cancelled job");
    assert_eq!(h.domain.workspaces(), 0);
}

/// temper/docs/design/domain/worker/jobs.md; jig's domain/hosts/hub.md, 7 and 9.
#[test]
fn a_draining_worker_lets_a_job_finish_without_cancelling_it() {
    let mut h = harness(false);
    let owner = running(&mut h, false);
    let rows = h.step(Event::Shutdown { drain: true });
    assert_eq!(&*rows, [Request::Link(host::LinkUp::Draining)]);
    crate::resume(&mut h.domain, &h.env, &mut h.out);
    assert!(h.out.is_empty(), "a job runs on through the drain");
    assert!(result(&mut h, owner).is_empty(), "the job waits for its process to close");
    let rows = job(&mut h, owner, tooling::Event::Gone { owner });
    assert_eq!(
        answer(&rows),
        &host::JobEnding::Finished {
            result: Box::from(b"result".as_slice()),
            work: host::Work { left: None, saved: None },
        }
    );
    assert_eq!(h.domain.workspaces(), 0);
    assert_eq!(
        &*h.run(Event::Link(host::LinkDown::Acknowledge { run: fixtures::RUN, attempt: fixtures::ATTEMPT })),
        &[Request::Stop]
    );
}

/// temper/docs/design/domain/worker/jobs.md.
#[test]
fn a_delivering_job_waits_for_a_push_already_begun_when_cancelled() {
    let mut h = harness(true);
    let owner = running(&mut h, true);
    let pending = result(&mut h, owner);
    h.step(Event::Link(host::LinkDown::Cancel { run: fixtures::RUN, attempt: fixtures::ATTEMPT }));
    assert!(job(&mut h, owner, tooling::Event::Gone { owner }).is_empty());
    assert_eq!(h.domain.workspaces(), 1, "the push retains its checkout");
    let rows = git(&mut h, pending, false);
    let host::JobEnding::Failed { failure, work, .. } = answer(&rows) else { panic!("cancelled") };
    assert_eq!(*failure, host::JobFailure::Cancelled(host::Reason::Engine));
    assert!(work.left.is_some(), "the completed push counts despite cancellation");
    assert_eq!(h.domain.workspaces(), 0);
}

/// temper/docs/design/domain/worker/jobs.md.
#[test]
fn a_delivering_job_without_one_writable_repository_pushes_nothing() {
    let mut h = harness(true);
    let owner = running(&mut h, false);
    assert!(result(&mut h, owner).is_empty());
    let rows = job(&mut h, owner, tooling::Event::Gone { owner });
    let host::JobEnding::Failed { failure, detail, .. } = answer(&rows) else { panic!("no delivery target") };
    assert_eq!(*failure, host::JobFailure::Failed);
    assert_eq!(detail.as_ref(), b"no unique writable repository: saw home read-only, work read-only");
}

/// temper/docs/design/domain/worker/jobs.md.
#[test]
fn a_delivering_job_with_several_writable_repositories_pushes_nothing() {
    let mut h = harness(true);
    let mut event = assignment(true, true);
    let Event::AssignJob { items: Ok(items), .. } = &mut event else { panic!("decoded items") };
    items.repositories[0].access = wire::Access::Writable {
        offer: None,
        push: Box::from(b"topic".as_slice()),
        landing: None,
        expected: None,
        delivered: None,
        pin: None,
    };
    let owner = running_assignment(&mut h, event);
    assert!(result(&mut h, owner).is_empty(), "no commit or push");
    let rows = job(&mut h, owner, tooling::Event::Gone { owner });
    assert!(!pushed(&rows));
    let host::JobEnding::Failed { failure, detail, .. } = answer(&rows) else { panic!("no unique delivery target") };
    assert_eq!(*failure, host::JobFailure::Failed);
    assert_eq!(detail.as_ref(), b"no unique writable repository: saw home writable, work writable");
}

/// temper/docs/design/domain/worker/jobs.md.
#[test]
fn a_delivering_jobs_repository_detail_keeps_whole_entries_within_its_bound() {
    let full = b"no unique writable repository: saw home read-only, work read-only".as_slice();
    let one = b"no unique writable repository: saw home read-only, and 1 more".as_slice();
    let none = b"no unique writable repository: saw , and 2 more".as_slice();
    for (bound, expected) in [(full.len(), full), (full.len() - 1, one), (one.len(), one), (one.len() - 1, none)] {
        let mut h = harness(true);
        h.env.limits.host.detail_bytes = u32::try_from(bound).expect("small detail bound");
        h.domain = Domain::new(&h.env.limits, Box::new([kind(true)]));
        h.step(Event::Ready);
        let owner = running(&mut h, false);
        assert!(result(&mut h, owner).is_empty(), "no commit or push");
        let rows = job(&mut h, owner, tooling::Event::Gone { owner });
        let host::JobEnding::Failed { failure, detail, .. } = answer(&rows) else { panic!("no delivery target") };
        assert_eq!(*failure, host::JobFailure::Failed);
        assert!(detail.len() <= bound);
        assert_eq!(detail.as_ref(), expected, "detail bound {bound}");
    }
}

/// temper/docs/design/domain/worker/jobs.md; temper/docs/design/protocol/tooling.md, 4.2.
#[test]
fn a_close_jobs_commit_title_names_its_goal() {
    for (kind, request, expected) in [
        (4, b"{\"version\":1,\"goal\":7,\"changes\":[]}".as_slice(), b"Settle goal 7's status".as_slice()),
        (4, b"{\"version\":1,\"goal\":12345678901234567890,", b"Settle goal 12345678901234567890's status"),
        (4, b"request", b"job 4"),
        (4, b"{\"version\":2,\"goal\":7,", b"job 4"),
        (4, b"{\"version\":1,\"goal\":,", b"job 4"),
        (4, b"{\"version\":1,\"goal\":123456789012345678901,", b"job 4"),
        (4, b"{\"version\":1,\"goal\":7x,", b"job 4"),
        (4, "{\"version\":1,\"goal\":７,".as_bytes(), b"job 4"),
        (4, b"{\"version\":1,\"goal\":7", b"job 4"),
        (3, b"{\"version\":1,\"goal\":7,", b"job 3"),
    ] {
        assert_eq!(crate::jobs::commit_title(JobKind(kind), request).as_ref(), expected, "{request:?}");
    }
}

#[test]
fn disk_capacity_queues_before_checkout_and_preserves_operator_pause() {
    use jig_domain_link::{PauseMode, PauseState};
    let mut h = harness(true);
    let word = |state| Request::Link(host::LinkUp::Paused { state });
    h.domain.set_local_places(0, &h.env, &mut h.out);
    assert_eq!(h.out.pop(), Some(word(PauseState::Paused)));
    let declined = h.step(assignment(true, true));
    let [Request::JobAnswer { answer, .. }] = &*declined else { panic!("busy job starts no checkout: {declined:?}") };
    assert_eq!(answer, &host::JobEnding::Refused(host::JobRefusal::Busy));
    let run = h.step(fixtures::assignment_of(77, &[b"work"], 0));
    let [Request::Answer { answer, .. }] = &*run else { panic!("busy run starts no checkout") };
    assert_eq!(answer.ending, host::Ending::Refused(host::Refusal::Busy));
    h.step(Event::Lost);
    assert!(h.step(Event::Ready).contains(&word(PauseState::Paused)));
    let ask = |mode| Event::Link(host::LinkDown::Pause { mode });
    h.step(ask(PauseMode::Pause));
    h.domain.set_local_places(1, &h.env, &mut h.out);
    assert!(h.out.is_empty(), "free disk cannot lift an operator pause");
    assert!(h.step(ask(PauseMode::Resume)).contains(&word(PauseState::Taking)));
    let admitted = h.step(assignment(true, true));
    assert!(admitted.contains(&word(PauseState::Paused)), "the admitted checkout reserves the only place");
    let second = h.step(fixtures::assignment_of(78, &[b"work"], 0));
    let [Request::Answer { answer, .. }] = &*second else { panic!("busy run starts no checkout") };
    assert_eq!(answer.ending, host::Ending::Refused(host::Refusal::Busy));
    assert!(requested(&git(&mut h, admitted, false)), "the admitted job continues under disk pressure");
}

fn job_with_admission(kind: JobKind, command: &[u8]) -> Event {
    let Event::AssignJob { mut job, items: Ok(mut items), spec: Ok(mut spec) } = assignment(true, true) else {
        panic!("decoded job with items")
    };
    job.kind = kind;
    items.repositories[1].admit = true;
    spec.command = command.into();
    Event::AssignJob { job, items: Ok(items), spec: Ok(spec) }
}

#[test]
fn merge_and_close_jobs_wait_for_admission_before_delivering() {
    for (number, command) in [(3, b"work/.temper/hooks/merge".as_slice()), (4, b"work/.temper/hooks/close".as_slice())]
    {
        for admitted in [false, true] {
            let mut h = harness(true);
            let job_kind = JobKind(number);
            let mut declared = kind(true);
            declared.bound.kind = job_kind;
            h.env.limits.host.application_ask_bytes = 16;
            h.env.limits.host.application_answer_bytes = 16;
            h.domain = Domain::new(&h.env.limits, Box::new([declared]));
            h.step(Event::Ready);
            let owner = running_assignment(&mut h, job_with_admission(job_kind, command));
            let rows = result(&mut h, owner);
            let [Request::Io { owner: hold, op: Op::Commit { .. }, .. }] = rows.as_ref() else {
                panic!("the job commits before asking: {rows:?}")
            };
            let (tip, head) = (Commit::new([1; 32]), Commit::new([2; 32]));
            let rows = h.step(Event::Done { owner: *hold, done: Done::Committed { commit: head } });
            let [Request::Git { .. }, Request::Io { op: Op::Fetch { .. }, .. }] = rows.as_ref() else {
                panic!("read the destination: {rows:?}")
            };
            let rows = h.step(Event::Done { owner: *hold, done: Done::Fetched { commit: tip } });
            let [Request::AdmitAsk { client, cookie, ask }] = rows.as_ref() else {
                panic!("only the admission ask: {rows:?}")
            };
            assert_eq!(
                *ask,
                wire::Ask::Admit {
                    documents_parent: None,
                    merge_base: None,
                    finish_hook: false,
                    claims: None,
                    documents: None,
                    offer: None,
                    rewind: false,
                    tag: 1,
                    branch: b"topic".as_slice().into(),
                    expected: Some(tip.raw()),
                    commit: head.raw()
                }
            );
            let (client, cookie) = (*client, *cookie);
            let rows = h.step(Event::AdmitAsk { client, cookie, bytes: b"ask".as_slice().into() });
            let [Request::Link(host::LinkUp::Ask { run, attempt, number, .. })] = rows.as_ref() else {
                panic!("job sends an ask: {rows:?}")
            };
            assert_eq!((*run, *attempt), (fixtures::RUN, fixtures::ATTEMPT));
            let rows = h.step(Event::Link(host::LinkDown::Asked {
                run: *run,
                attempt: *attempt,
                number: *number,
                answer: host::AskAnswer::Bytes(b"answer".as_slice().into()),
            }));
            assert_eq!(rows.as_ref(), &[Request::AdmitAnswer { client, cookie, bytes: b"answer".as_slice().into() }]);
            let decision = if admitted {
                wire::Answer::Admitted
            } else {
                wire::Answer::Unadmitted { words: b"no room".as_slice().into() }
            };
            let rows = h.step(Event::AdmitAnswer { client, cookie, answer: Some(decision) });
            if admitted {
                let [Request::Io { op: Op::Push { expected, commit, .. }, .. }] = rows.as_ref() else {
                    panic!("only admitted delivery pushes: {rows:?}")
                };
                assert_eq!((*expected, *commit), (Some(tip), head));
                git(&mut h, rows, false);
            } else {
                assert!(rows.is_empty(), "no push on refusal: {rows:?}");
            }
            let rows = job(&mut h, owner, tooling::Event::Gone { owner });
            if admitted {
                let host::JobEnding::Finished { work, .. } = answer(&rows) else {
                    panic!("finished job after the push")
                };
                assert!(work.left.is_some());
            } else {
                let host::JobEnding::Failed { failure, work, .. } = answer(&rows) else { panic!("refused job failed") };
                assert_eq!(*failure, host::JobFailure::Undelivered(host::DeliveryOutcome::Refused));
                assert!(work.left.is_none());
            }
        }
    }
}

/// The operations a prepare asks up to its first check out, each answered as a git that does as it is told.
fn asked_to_check_out(h: &mut Harness, mut rows: Box<[Request]>) -> List<Op> {
    use crate::checkout::git::Kind;
    let mut asked = List::uncapped();
    for _ in 0..16_u32 {
        let mut next = None;
        for row in &rows {
            if let Request::Io { owner, op, .. } = row {
                asked.push(op.clone()).expect("room for each operation");
                if op.kind() == Kind::CheckOut {
                    return asked;
                }
                let done = if let Op::Fetch { .. } = op {
                    Done::Fetched { commit: Commit::new([1; 32]) }
                } else {
                    Done::Succeeded
                };
                next = Some((*owner, done));
            }
        }
        let (owner, done) = next.expect("the prepare goes on");
        rows = h.step(Event::Done { owner, done });
    }
    panic!("the prepare checks out: {asked:?}")
}

/// Whether `asked` holds an operation of `kind`.
fn asks(asked: &List<Op>, kind: crate::checkout::git::Kind) -> bool {
    for op in asked {
        if op.kind() == kind {
            return true;
        }
    }
    false
}

/// `(clean, keep_ignored, copied_index)` of the last operation of `asked`, a check out.
fn last_check_out(asked: &List<Op>) -> (bool, bool, bool) {
    let Some(Op::CheckOut { clean, keep_ignored, copied_index, .. }) = asked.last() else { panic!("{asked:?}") };
    (*clean, *keep_ignored, *copied_index)
}

/// temper/docs/design/domain/worker/jobs.md, 2, kind 4; temper/docs/design/domain/worker/checkouts-prepare.md, 1.1.
#[test]
fn a_run_and_a_close_job_copy_a_repository_with_a_base_and_no_other_job_does() {
    use crate::checkout::bases::{Copies, Kept};
    use crate::checkout::git::Kind;
    let base = || {
        let kept = Kept { remote: Box::from(b"org/app".as_slice()), head: Commit::new([9; 32]), when: 1 };
        Box::new([kept])
    };
    for (number, copies) in [(4, true), (3, false), (CHECK_KIND.0, false)] {
        let job_kind = JobKind(number);
        let mut declared = kind(true);
        declared.bound.kind = job_kind;
        let mut h = Harness::new();
        h.domain = Domain::new(&h.env.limits, Box::new([declared]));
        h.domain.restore_bases(base(), Copies::Clone);
        h.step(Event::Ready);
        let command: &[u8] = if number == 4 { b"work/.temper/hooks/close" } else { b"work/.temper/hooks/merge" };
        let rows = h.step(job_with_admission(job_kind, command));
        let asked = asked_to_check_out(&mut h, rows);
        let (made, other) = if copies { (Kind::CopyBase, Kind::Clone) } else { (Kind::Clone, Kind::CopyBase) };
        assert!(asks(&asked, made) && !asks(&asked, other), "kind {number}: {asked:?}");
        assert_eq!(last_check_out(&asked), (true, copies, copies), "kind {number}: its start's check out");
    }
    let mut h = Harness::new();
    h.domain.restore_bases(base(), Copies::Clone);
    h.step(Event::Ready);
    let rows = h.step(fixtures::assignment_of(77, &[b"work"], 0));
    let asked = asked_to_check_out(&mut h, rows);
    assert!(asks(&asked, Kind::CopyBase), "a run's repository is copied");
    assert_eq!(last_check_out(&asked), (true, true, true));
}

/// temper/docs/design/domain/worker/checkouts-prepare.md, 1.1.
#[test]
fn a_failed_copy_is_noted_for_the_workers_log_by_its_run_and_attempt_and_the_prepare_clones() {
    use crate::checkout::bases::{Copies, Kept};
    use crate::checkout::git::{Fault, Kind};
    let mut h = Harness::new();
    let kept = Kept { remote: Box::from(b"org/app".as_slice()), head: Commit::new([9; 32]), when: 1 };
    h.domain.restore_bases(Box::new([kept]), Copies::Clone);
    h.step(Event::Ready);
    let mut rows = h.step(fixtures::assignment_of(fixtures::RUN.raw(), &[b"work"], 0));
    let copy = loop {
        let mut asked = None;
        for row in &rows {
            if let Request::Io { owner, op, .. } = row {
                asked = Some((*owner, op.kind()));
            }
        }
        let (owner, kind) = asked.expect("the prepare goes on");
        if kind == Kind::CopyBase {
            break owner;
        }
        rows = h.step(Event::Done { owner, done: Done::Succeeded });
    };
    let rows = h.step(Event::Done { owner: copy, done: Done::Failed { fault: Fault::Broken } });
    let mut noted = List::uncapped();
    let mut cloned = false;
    for row in &rows {
        if let Request::CopyFailed { run, attempt, detail } = row {
            noted.push((*run, *attempt, detail.clone())).expect("room for each note");
        }
        if let Request::Io { op, .. } = row
            && op.kind() == Kind::Clone
        {
            cloned = true;
        }
    }
    let [(run, attempt, detail)] = noted.as_slice() else { panic!("one note: {rows:?}") };
    assert_eq!((*run, *attempt), (fixtures::RUN, fixtures::ATTEMPT));
    assert!(detail.starts_with(b"copy: Broken (workspace "), "{detail:?}");
    assert!(cloned, "{rows:?}");
}
