//! Job answers through the root and service link (temper/docs/design/domain/worker/jobs.md).
#[path = "worker_job_answers/pre_merge.rs"]
mod pre_merge;

use super::fixtures;
use crate::Worker;
use jig_domain_host as hub;
use jig_domain_link::JobKind;
use root::tooling::{Event, Exit, Request};
use skein_io as io;
use skein_lib::{List, Queue, Token, Wall};
use temper_protocol_worker_wire::v1::Record;
use temper_worker_domain as root;

const JOB: Token = Token::new(81);
const ROOT_STEPS: u16 = 128;
const LINK_STEPS: u16 = 1000;

const MERGE_RESULT: &[u8] = br#"{"settled":["CHANGES.txt"],"left":[]}"#;
const MERGE_HEAD: [u8; 32] = [1; 32];
const MERGE_BASE: [u8; 32] = [2; 32];
const MERGE_PUSHED: [u8; 32] = [3; 32];

fn merge_assignment() -> root::Event {
    let mut items = fixtures::one_repository();
    items.repositories[0].start =
        root::wire::Start::Merge { branch: b"temper/task-7".as_slice().into(), base: MERGE_BASE };
    root::Event::AssignJob {
        job: hub::JobAssignment {
            run: JOB,
            attempt: Token::new(2),
            kind: JobKind(3),
            spec: Box::new([]),
            deadline: skein_lib::Duration::from_secs(10),
            workspace: Some(hub::Workspace { workstream: 7, items: Token::new(0) }),
            grants: Box::new([]),
        },
        items: Ok(items),
        spec: Ok(root::wire::JobSpec {
            finish: None,
            write: None,
            land: None,
            trial: None,
            warm: None,
            command: b"app/.temper/hooks/merge".as_slice().into(),
            request: b"{}".as_slice().into(),
            refusal: false,
            result: 512,
            outdated: false,
        }),
    }
}

fn merge_git(op: root::checkout::git::Op) -> root::checkout::git::Done {
    use root::checkout::git::{Commit, Done, Op, Want};
    match op {
        Op::ChatFiles { .. } => unreachable!("this fixture has no chat files"),
        Op::Base { .. } => unreachable!("merge jobs do not update a base"),
        Op::Documents { .. } => unreachable!("merge job has no documents"),
        Op::Fetch { want, .. } => Done::Fetched {
            commit: match want {
                Want::Commit { commit } => commit,
                Want::Branch { .. } | Want::Default => Commit::new(MERGE_HEAD),
            },
        },
        Op::Merge { theirs, .. } => {
            assert_eq!(theirs, Commit::new(MERGE_BASE));
            Done::conflicted(Box::new([b"CHANGES.txt".as_slice().into()]), false)
        }
        Op::Commit { parent, merging, .. } => {
            assert_eq!(parent, Commit::new(MERGE_HEAD));
            assert_eq!(merging, Some(Commit::new(MERGE_BASE)), "the delivery preserves both parents");
            Done::Committed { commit: Commit::new(MERGE_PUSHED) }
        }
        Op::Push { commit, branch, .. } => {
            assert_eq!(commit, Commit::new(MERGE_PUSHED));
            assert_eq!(branch.as_ref(), b"temper/task-7");
            Done::Succeeded
        }
        Op::Tracked { .. } | Op::PushLeased { .. } => panic!("this fixture does not run finish"),
        Op::DiffPaths { .. } => Done::paths(Box::new([])),
        Op::Replay { .. } | Op::FinishHook { .. } => unreachable!("not a copy"),
        Op::Brings { .. } => Done::Brings { brings: false },
        Op::Message { .. } | Op::CommitMessages { .. } | Op::ProjectHead { .. } | Op::WriteFiles { .. } => {
            panic!("unscripted operation in merge fixture")
        }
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
    }
}

#[derive(Clone, Copy)]
enum GitFault {
    None,
    CloneRefused,
    BaseBroken,
    PushStale,
    PushRefused,
    PushFailed,
}

// The root and service encoding are real; only job and git completions are scripted.
#[expect(clippy::wildcard_enum_match_arm, reason = "all other root requests use the service's routing")]
fn merge_step_script(worker: &mut Worker, event: root::Event, fault: GitFault) -> Box<[(Token, Request)]> {
    let mut out = Queue::uncapped();
    root::step(&mut worker.root, &worker.env, event, &mut out);
    let mut jobs = List::with_capacity(1);
    for _ in 0..ROOT_STEPS {
        let Some(request) = out.pop() else { return jobs.into_boxed() };
        match request {
            root::Request::Io { owner, op, .. } => {
                let done = match (&op, fault) {
                    (root::checkout::git::Op::Store { .. }, GitFault::CloneRefused) => {
                        root::checkout::git::Done::Failed { fault: root::checkout::git::Fault::Refused }
                    }
                    (
                        root::checkout::git::Op::Fetch { want: root::checkout::git::Want::Commit { commit }, .. },
                        GitFault::BaseBroken,
                    ) if commit.raw() == MERGE_BASE => root::checkout::git::Done::FailedWithOutput {
                        fault: root::checkout::git::Fault::Broken,
                        diagnostic: root::checkout::git::PushDiagnostic::new(b"fatal: base fetch failed", 0),
                    },
                    (root::checkout::git::Op::Push { .. }, GitFault::PushStale) => root::checkout::git::Done::Rejected,
                    (root::checkout::git::Op::Push { .. }, GitFault::PushRefused) => {
                        root::checkout::git::Done::FailedWithOutput {
                            fault: root::checkout::git::Fault::Refused,
                            diagnostic: root::checkout::git::PushDiagnostic::new(
                                b"fatal: Authentication failed for repo",
                                0,
                            ),
                        }
                    }
                    (root::checkout::git::Op::Push { .. }, GitFault::PushFailed) => {
                        root::checkout::git::Done::FailedWithOutput {
                            fault: root::checkout::git::Fault::Unreachable,
                            diagnostic: root::checkout::git::PushDiagnostic::new(b"fatal: early EOF", 0),
                        }
                    }
                    _ => merge_git(op),
                };
                root::step(&mut worker.root, &worker.env, root::Event::Done { owner, done }, &mut out);
            }
            root::Request::PreMerge { job, op: root::checkout::PreMerge::Check { .. } } => {
                let event = root::Event::PreMerge { hold: job.hold, answer: root::checkout::PreMergeAnswer::Absent };
                root::step(&mut worker.root, &worker.env, event, &mut out);
            }
            root::Request::Job { owner, op } => jobs.push((owner, op)).expect("one job operation at a time"),
            other => worker.route(other),
        }
    }
    panic!("the checkout's bounded script settles");
}

fn merge_step(worker: &mut Worker, event: root::Event) -> Box<[(Token, Request)]> {
    merge_step_script(worker, event, GitFault::None)
}

fn merge_event(worker: &mut Worker, owner: Token, event: Event) -> Box<[(Token, Request)]> {
    merge_step(worker, root::Event::Job { owner, event })
}

fn start_merge(worker: &mut Worker) -> Token {
    let rows = merge_step(worker, merge_assignment());
    let [(owner, Request::Write { bytes, .. })] = rows.as_ref() else { panic!("job writes its request") };
    assert_eq!(bytes.as_ref(), b"{}");
    let owner = *owner;
    let rows = merge_event(worker, owner, Event::Written { owner, written: true });
    let [(_, Request::Spawn { .. })] = rows.as_ref() else { panic!("job spawns after its request write") };
    assert!(merge_event(worker, owner, Event::Spawned { owner }).is_empty());
    owner
}

fn deliver_merge(worker: &mut Worker, owner: Token) {
    let rows = merge_event(worker, owner, Event::Exited { owner, exit: Exit::Code(0), tail: Box::new([]) });
    let [(_, Request::Read { most, .. })] = rows.as_ref() else { panic!("job reads its result") };
    assert!(usize::try_from(*most).unwrap() >= MERGE_RESULT.len());
    assert!(merge_event(worker, owner, Event::Read { owner, bytes: Some(MERGE_RESULT.into()) }).is_empty());
    assert_eq!(worker.root.kept_answers(), 0, "the answer waits for Gone after the push");
}

fn merge_answer(
    peer: &mut fixtures::worker_peers::LinkPeer,
    worker: &mut Worker,
) -> (hub::LinkUp, Box<[jig_protocol_worker_wire::Part]>) {
    for _ in 0..LINK_STEPS {
        if let Some(jig_protocol_engine_workers::Request::Up {
            up: up @ hub::LinkUp::JobAnswer { .. }, parts, ..
        }) = peer.turn(worker)
        {
            return (up, parts);
        }
    }
    panic!("worker sends its job answer with the parts its tokens name");
}

fn assert_merge_answer(up: &hub::LinkUp, parts: &[jig_protocol_worker_wire::Part]) {
    use skein_lib::Reader;
    use temper_protocol_worker_wire::v1;
    let hub::LinkUp::JobAnswer { run, attempt, answer: hub::JobEnding::Finished { result, work } } = up else {
        panic!("one finished job answer: {up:?}");
    };
    assert_eq!((*run, *attempt), (JOB, Token::new(2)));
    assert_eq!(result.as_ref(), MERGE_RESULT);
    let [part] = parts else { panic!("one left part") };
    assert_eq!(work.left, Some(part.token));
    assert_eq!(work.saved, None);
    let mut reader = Reader::new(&part.bytes);
    let left = v1::Left::decode(&fixtures::wire_limits(), &mut reader).unwrap();
    assert!(reader.is_empty());
    assert_eq!(left.landed.len(), 1);
    let landed = left.landed.get(0).unwrap();
    assert_eq!(landed.tag, (1_u64 << 32_u32) | 3);
    assert_eq!(&landed.commit, &MERGE_PUSHED);
}

fn merge_worker() -> (Worker, fixtures::worker_peers::LinkPeer) {
    merge_link(fixtures::started_worker().worker, fixtures::worker_peers::LinkPeer::new())
}

fn merge_link(
    mut worker: Worker,
    mut peer: fixtures::worker_peers::LinkPeer,
) -> (Worker, fixtures::worker_peers::LinkPeer) {
    worker.env.limits.checkout.conflicts = 1;
    worker.root = root::Domain::new(
        &worker.env.limits,
        Box::new([root::tooling::Kind {
            bound: temper_service_core::limits::merge_bound(),
            verb: b"merge".as_slice().into(),
            delivers: true,
        }]),
    );
    peer.open(&mut worker);
    (worker, peer)
}

/// Keep the prepare's fields whole on both sides of the test link.
fn merge_worker_with_details() -> (Worker, fixtures::worker_peers::LinkPeer) {
    let mut settings = fixtures::worker_settings();
    settings.jig.limits.as_mut().expect("checked worker limits").hub.detail_bytes = 4096;
    let agent = fixtures::worker_agent();
    let mut stand = fixtures::WorkerStand::new();
    stand.worker = Worker::new(
        &settings,
        &agent,
        &fixtures::worker_limits(),
        &fixtures::worker_files(),
        crate::WorkerRuntime {
            reach: Err(b"stock fence not prepared".as_slice().into()),
            root: io::kernel::Fd::new(9),
            path: b"/worker".as_slice().into(),
            agent: fixtures::pinned_agent(settings.jig.agent.as_ref().expect("checked worker agent")),
        },
        7,
        fixtures::schemas(),
    )
    .expect("worker settings fit");
    for _ in 0_u16..1000 {
        if !stand.turn() {
            return merge_link(stand.worker, fixtures::worker_peers::LinkPeer::with_settings(&settings, &agent));
        }
    }
    panic!("git start finishes");
}

/// temper/docs/design/domain/worker/jobs.md; jig/docs/design/protocol/channel/records.md, 4, and jig/docs/design/protocol/channel/owners.md, 1.2.
#[test]
fn a_delivering_job_answers_with_left_parts_and_replays_until_acknowledged() {
    let (mut worker, mut peer) = merge_worker();
    let owner = start_merge(&mut worker);
    deliver_merge(&mut worker, owner);
    assert!(merge_event(&mut worker, owner, Event::Gone { owner }).is_empty());
    let (answer, parts) = merge_answer(&mut peer, &mut worker);
    assert_merge_answer(&answer, &parts);
    while let Some(note) = worker.notes().pop() {
        if let crate::worker_alone::Note::WorkerJob { .. } = note {
            panic!("finished jobs have no failure note");
        }
    }
    assert_eq!(worker.root.kept_answers(), 1);
    assert_eq!(worker.root.workspaces(), 0);
    worker.up(fixtures::NOW, io::Event::Closed { owner: peer.owner });
    worker.iterate(fixtures::NOW, Wall::EPOCH);
    worker.iterate(worker.next_deadline().expect("redial"), Wall::EPOCH);
    worker.io().clear();
    let mut peer = fixtures::worker_peers::LinkPeer::new();
    peer.open(&mut worker);
    let replay = merge_answer(&mut peer, &mut worker);
    assert_eq!(replay, (answer, parts), "reconnect retains identical application parts");
    merge_step(&mut worker, root::Event::Link(hub::LinkDown::Acknowledge { run: JOB, attempt: Token::new(2) }));
    assert_eq!(worker.root.kept_answers(), 0);
    assert!(worker.root.hosting().is_empty());
    worker.iterate(fixtures::NOW, Wall::EPOCH);
    start_merge(&mut worker);
    assert_eq!(worker.root.hosting().len(), 1, "acknowledgement releases the only slot");
}

/// Failed jobs retain delivery or preparation resources; entrance refusals name none.
#[test]
fn failed_job_answers_carry_their_resources_and_refusals_carry_none() {
    use skein_lib::Reader;
    use temper_protocol_worker_wire::v1;
    for unprepared in [false, true] {
        let (mut worker, mut peer) = merge_worker();
        if unprepared {
            assert!(merge_step_script(&mut worker, merge_assignment(), GitFault::CloneRefused).is_empty());
        } else {
            let owner = start_merge(&mut worker);
            deliver_merge(&mut worker, owner);
            merge_step(&mut worker, root::Event::Link(hub::LinkDown::Cancel { run: JOB, attempt: Token::new(2) }));
            merge_event(&mut worker, owner, Event::Gone { owner });
        }
        let (answer, parts) = merge_answer(&mut peer, &mut worker);
        let hub::LinkUp::JobAnswer { answer: hub::JobEnding::Failed { failure, work, .. }, .. } = answer else {
            panic!("failed job answers");
        };
        let [part] = parts.as_ref() else { panic!("one named resource") };
        if unprepared {
            assert_eq!(
                failure,
                hub::JobFailure::Unprepared(hub::Preparation::Permanent { resource: Some(part.token) })
            );
            let preparation = v1::Preparation::decode(&fixtures::wire_limits(), &mut Reader::new(&part.bytes)).unwrap();
            let v1::Preparation::Refused(tag) = preparation else { panic!("refused repository") };
            assert_eq!(tag.tag, (1_u64 << 32_u32) | 3);
            assert_eq!(work, hub::Work { left: None, saved: None });
        } else {
            assert_eq!(failure, hub::JobFailure::Cancelled(hub::Reason::Engine));
            assert_eq!(work.left, Some(part.token));
            let left = v1::Left::decode(&fixtures::wire_limits(), &mut Reader::new(&part.bytes)).unwrap();
            assert_eq!(left.landed.get(0).unwrap().commit, MERGE_PUSHED);
        }
        while worker.notes().pop().is_some() {}
        let root::Event::AssignJob { mut job, spec, .. } = merge_assignment() else { panic!("job assignment") };
        job.run = Token::new(99);
        merge_step(&mut worker, root::Event::AssignJob { job, spec, items: Err(root::wire::Undecodable) });
        let (answer, parts) = merge_answer(&mut peer, &mut worker);
        let hub::LinkUp::JobAnswer { answer: hub::JobEnding::Refused(reason), .. } = answer else {
            panic!("undecodable workspace is refused");
        };
        assert!(parts.is_empty());
        assert_eq!(
            worker.notes().pop(),
            Some(crate::worker_alone::Note::WorkerJob {
                run: 99,
                attempt: 2,
                kind: 3,
                verb: b"merge".as_slice().into(),
                ending: crate::WorkerJobEnding::Refused(reason),
                why: b"workspace items".as_slice().into(),
            })
        );
        assert!(worker.notes().is_empty(), "one worker note per refusal");
    }
}

enum FailureCase {
    BaseFetch,
    Command(Exit),
    Result,
    Delivery(GitFault),
}

fn fail_merge(worker: &mut Worker, case: FailureCase) {
    if let FailureCase::BaseFetch = case {
        assert!(merge_step_script(worker, merge_assignment(), GitFault::BaseBroken).is_empty());
        return;
    }
    let owner = start_merge(worker);
    let (exit, read, bytes, fault) = match case {
        FailureCase::BaseFetch => unreachable!(),
        FailureCase::Command(exit) => (exit, false, None, GitFault::None),
        FailureCase::Result => (Exit::Code(0), true, None, GitFault::None),
        FailureCase::Delivery(fault) => (Exit::Code(0), true, Some(MERGE_RESULT.into()), fault),
    };
    merge_event(worker, owner, Event::Exited { owner, exit, tail: b"stderr".as_slice().into() });
    if read {
        merge_step_script(worker, root::Event::Job { owner, event: Event::Read { owner, bytes } }, fault);
    }
    merge_event(worker, owner, Event::Gone { owner });
}

/// A preparation failure is named and logged once, also for a run rather than a job.
#[test]
fn failed_run_preparations_name_the_worker_once_across_reconnect() {
    let (mut worker, mut peer) = merge_worker();
    worker.link(fixtures::NOW, fixtures::repository_assignment());
    let assignment = worker.engine.pop().expect("decoded run assignment");
    worker.notes().clear();
    assert!(merge_step_script(&mut worker, assignment, GitFault::CloneRefused).is_empty());
    let (answer, parts) = peer.answer(&mut worker);
    let hub::LinkUp::Answer {
        run,
        attempt,
        answer: hub::RunAnswer { ending: hub::Ending::Failed { failure, detail, .. }, .. },
    } = &answer
    else {
        panic!("the run's preparation failed: {answer:?}");
    };
    assert!(detail.starts_with(b"host worker-a: "));
    assert_eq!(
        worker.notes().pop(),
        Some(crate::worker_alone::Note::Unprepared {
            run: run.raw(),
            attempt: attempt.raw(),
            failure: *failure,
            detail: detail.clone(),
        })
    );
    assert!(worker.notes().is_empty(), "one note for a failed run preparation");
    worker.up(fixtures::NOW, io::Event::Closed { owner: peer.owner });
    worker.iterate(fixtures::NOW, Wall::EPOCH);
    worker.iterate(worker.next_deadline().expect("redial"), Wall::EPOCH);
    worker.io().clear();
    let mut peer = fixtures::worker_peers::LinkPeer::new();
    peer.open(&mut worker);
    assert_eq!(peer.answer(&mut worker), (answer, parts), "the same hosted answer is resent");
    assert!(worker.notes().is_empty(), "a kept answer logs no second note");
}

#[test]
fn failed_job_preparations_log_once_across_reconnect() {
    use root::{
        Git,
        checkout::git::{Commit, Into, Want},
    };
    let (mut worker, mut peer) = merge_worker();
    worker.notes().clear();
    fail_merge(&mut worker, FailureCase::BaseFetch);
    let (answer, parts) = merge_answer(&mut peer, &mut worker);
    let hub::LinkUp::JobAnswer { answer: hub::JobEnding::Failed { detail, .. }, .. } = &answer else {
        panic!("failed job preparation");
    };
    assert!(detail.starts_with(b"host worker-a: "));
    for what in [
        Git::Fetch { want: Want::Branch { branch: b"temper/task-7".as_slice().into() }, into: Into::Fetched },
        Git::Counts,
        Git::Fetch { want: Want::Commit { commit: Commit::new(MERGE_BASE) }, into: Into::Fetched },
    ] {
        assert_eq!(
            worker.notes().pop(),
            Some(crate::worker_alone::Note::Git {
                run: JOB.raw(),
                attempt: 2,
                job: Some((3, b"merge".as_slice().into())),
                repository: b"app".as_slice().into(),
                what,
            })
        );
    }
    assert_eq!(
        worker.notes().pop(),
        Some(crate::worker_alone::Note::Unprepared {
            run: JOB.raw(),
            attempt: 2,
            failure: hub::Failure::Unprepared(hub::Preparation::Transient),
            detail: detail.clone(),
        })
    );
    let Some(crate::worker_alone::Note::WorkerJob { .. }) = worker.notes().pop() else {
        panic!("the job keeps its own note");
    };
    assert!(worker.notes().is_empty(), "the job keeps its own line beside the preparation's");
    worker.up(fixtures::NOW, io::Event::Closed { owner: peer.owner });
    worker.iterate(fixtures::NOW, Wall::EPOCH);
    worker.iterate(worker.next_deadline().expect("redial"), Wall::EPOCH);
    worker.io().clear();
    let mut peer = fixtures::worker_peers::LinkPeer::new();
    peer.open(&mut worker);
    assert_eq!(merge_answer(&mut peer, &mut worker), (answer, parts));
    assert!(worker.notes().is_empty(), "neither job nor preparation logs again on replay");
}

/// Operator notes pass through without becoming link records (domain/worker/hosted-runs.md, 1.3).
#[test]
#[expect(clippy::manual_map, reason = "the crate's subset names each optional job kind")]
fn checkout_notes_keep_the_assignment_and_operation() {
    use root::{
        Git,
        checkout::git::{Commit, Into, Want},
    };
    let (mut worker, _) = merge_worker();
    worker.notes().clear();
    for (job, what) in [
        (None, Git::Fetch { want: Want::Branch { branch: b"main".as_slice().into() }, into: Into::Landing }),
        (Some(JobKind(3)), Git::CheckOut { commit: Commit::new([0xcd; 32]) }),
    ] {
        worker.route(root::Request::Git {
            run: JOB,
            attempt: Token::new(2),
            job: match job {
                Some(kind) => Some((kind, b"merge".as_slice().into())),
                None => None,
            },
            repository: b"app".as_slice().into(),
            what: what.clone(),
        });
        let job = match job {
            Some(kind) => Some((kind.0, b"merge".as_slice().into())),
            None => None,
        };
        assert_eq!(
            worker.notes().pop(),
            Some(crate::worker_alone::Note::Git {
                run: JOB.raw(),
                attempt: 2,
                job,
                repository: b"app".as_slice().into(),
                what,
            })
        );
        assert!(worker.notes().is_empty(), "one note for each operation");
    }
}

/// temper/docs/design/domain/worker/checkouts-prepare.md, 1.1: a copy that failed and was cloned has a note by run and attempt.
#[test]
fn a_failed_copy_is_noted_with_its_run_attempt_and_detail() {
    let (mut worker, _peer) = merge_worker();
    worker.notes().clear();
    let detail: Box<[u8]> = b"copy: Broken (workspace 3, repository 0 app, command cp)".as_slice().into();
    worker.route(root::Request::CopyFailed { run: JOB, attempt: Token::new(2), detail: detail.clone() });
    assert_eq!(
        worker.notes().pop(),
        Some(crate::worker_alone::Note::CopyFailed { run: JOB.raw(), attempt: 2, detail })
    );
    assert!(worker.notes().is_empty());
}

/// Both answer kinds use the wire's detail bound, keeping the host and stage.
#[test]
fn hosted_preparation_answers_keep_the_head_at_the_wire_bound() {
    let raw = b"check out: TimedOut (workspace 3, repository 0 app, command checkout)";
    for job in [false, true] {
        for length in [48, 49, 64] {
            let (mut worker, mut peer) = merge_worker();
            worker.notes().clear();
            let detail = raw.get(..length).expect("detail within the hub's 64-byte bound");
            worker.route(root::Request::Unprepared {
                run: JOB,
                attempt: Token::new(2),
                failure: hub::Preparation::Transient,
                detail: detail.into(),
            });
            let work = root::wire::Work {
                unhanded: Box::new([]),
                unhanded_more: 0,
                documents: None,
                replayed: Box::new([]),
                landed: Box::new([]),
                saved: None,
            };
            if job {
                worker.route(root::Request::JobAnswer {
                    run: JOB,
                    attempt: Token::new(2),
                    work,
                    preparation: None,
                    publication: None,
                    answer: hub::JobEnding::Failed {
                        failure: hub::JobFailure::Unprepared(hub::Preparation::Transient),
                        detail: detail.into(),
                        work: hub::Work { left: None, saved: None },
                    },
                });
            } else {
                worker.route(root::Request::Answer {
                    run: JOB,
                    attempt: Token::new(2),
                    work,
                    preparation: None,
                    answer: hub::RunAnswer {
                        bound: None,
                        cut: Box::new([]),
                        read: None,
                        refused: Box::new([]),
                        turns: 0,
                        spent: 0,
                        ending: hub::Ending::Failed {
                            failure: hub::Failure::Unprepared(hub::Preparation::Transient),
                            detail: detail.into(),
                            work: hub::Work { left: None, saved: None },
                            model: None,
                        },
                    },
                });
            }
            let (answer, _) = if job { merge_answer(&mut peer, &mut worker) } else { peer.answer(&mut worker) };
            let detail = if job {
                let hub::LinkUp::JobAnswer { answer: hub::JobEnding::Failed { detail, .. }, .. } = answer else {
                    panic!("failed job answer");
                };
                detail
            } else {
                let hub::LinkUp::Answer {
                    answer: hub::RunAnswer { ending: hub::Ending::Failed { detail, .. }, .. },
                    ..
                } = answer
                else {
                    panic!("failed run answer");
                };
                detail
            };
            let expected = skein_lib::bytes::concat(&[b"host worker-a: ", raw.get(..length).unwrap()]);
            assert_eq!(detail.as_ref(), expected.get(..expected.len().min(64)).unwrap());
            assert_eq!(detail.len(), if length == 48 { 63 } else { 64 });
            assert!(detail.starts_with(b"host worker-a: check out: TimedOut"));
            assert_eq!(
                worker.notes().pop(),
                Some(crate::worker_alone::Note::Unprepared {
                    run: JOB.raw(),
                    attempt: 2,
                    failure: hub::Failure::Unprepared(hub::Preparation::Transient),
                    detail,
                })
            );
            assert!(worker.notes().is_empty());
        }
    }
}

#[test]
fn failed_jobs_name_the_workers_why_once() {
    use hub::{DeliveryOutcome, JobFailure, Preparation};
    let fetch = b"fetch base: Broken (workspace 0, repository 0 app, command none, operation 0 ms of 180000 ms, prepare 0 ms, queued 0 ms): fatal: base fetch failed".as_slice();
    let hosted_fetch = b"host worker-a: fetch base: Broken (workspace 0, repository 0 app, command none, operation 0 ms of 180000 ms, prepare 0 ms, queued 0 ms): fatal: base fetch failed".as_slice();
    for (case, expected_failure, expected_detail, expected_why) in [
        (FailureCase::BaseFetch, JobFailure::Unprepared(Preparation::Transient), hosted_fetch, fetch),
        (FailureCase::Command(Exit::Code(1)), JobFailure::Failed, b"exit 1: stderr", b"exit 1: stderr"),
        (FailureCase::Command(Exit::Signal), JobFailure::Failed, b"signal: stderr", b"signal: stderr"),
        (FailureCase::Command(Exit::Deadline), JobFailure::Deadline, b"deadline passed", b"deadline passed"),
        (
            FailureCase::Result,
            JobFailure::Failed,
            b"read result.json failed or past bound after exit 0: stderr",
            b"read result.json failed or past bound after exit 0: stderr",
        ),
        (
            FailureCase::Delivery(GitFault::PushStale),
            JobFailure::Undelivered(DeliveryOutcome::Stale),
            b"delivery Stale: branch moved",
            b"delivery Stale: branch moved",
        ),
        (
            FailureCase::Delivery(GitFault::PushRefused),
            JobFailure::Undelivered(DeliveryOutcome::Failed),
            b"delivery Failed: push: Refused: fatal: Authentication failed for repo",
            b"delivery Failed: push: Refused: fatal: Authentication failed for repo",
        ),
        (
            FailureCase::Delivery(GitFault::PushFailed),
            JobFailure::Undelivered(DeliveryOutcome::Failed),
            b"delivery Failed: push: Unreachable: fatal: early EOF",
            b"delivery Failed: push: Unreachable: fatal: early EOF",
        ),
    ] {
        let (mut worker, mut peer) = merge_worker_with_details();
        while worker.notes().pop().is_some() {}
        fail_merge(&mut worker, case);
        let (answer, _) = merge_answer(&mut peer, &mut worker);
        let hub::LinkUp::JobAnswer { answer: hub::JobEnding::Failed { failure, detail, .. }, .. } = answer else {
            panic!("failed job answers");
        };
        assert_eq!(failure, expected_failure);
        let bound = usize::try_from(worker.env.limits.host.detail_bytes).unwrap();
        assert_eq!(detail.as_ref(), &expected_detail[expected_detail.len().saturating_sub(bound)..]);
        let mut found = 0_u32;
        while let Some(note) = worker.notes().pop() {
            if let crate::worker_alone::Note::WorkerJob { run, attempt, kind, verb, ending, why } = note {
                assert_eq!((run, attempt, kind, verb.as_ref()), (JOB.raw(), 2, 3, b"merge".as_slice()));
                assert_eq!(why.as_ref(), expected_why);
                assert_eq!(ending, crate::WorkerJobEnding::Failed { failure, detail: detail.clone() });
                found += 1;
            }
        }
        assert_eq!(found, 1, "the worker names a failed job once");
        merge_step(&mut worker, root::Event::Lost);
        merge_step(&mut worker, root::Event::Ready);
        while let Some(note) = worker.notes().pop() {
            if let crate::worker_alone::Note::WorkerJob { .. } = note {
                panic!("a kept answer resent has no second note");
            }
        }
    }
}

const MERGE_CUT: &[u8] = b"hook `.temper/hooks/merge`: asks 7200 s, past the project's ceiling: runs at 3600 s";

fn merge_cut(worker: &mut Worker) -> Token {
    let owner = start_merge(worker);
    assert!(merge_event(worker, owner, Event::TimeCut { owner, line: MERGE_CUT.into() }).is_empty());
    owner
}

/// temper/docs/design/protocol/hooks.md, 2.3: a successful capped job still logs its cut.
#[test]
fn a_successful_hook_job_logs_its_explicit_ceiling_cut() {
    use crate::worker_alone::Note;
    let (mut worker, mut peer) = merge_worker_with_details();
    let owner = merge_cut(&mut worker);
    deliver_merge(&mut worker, owner);
    assert!(merge_event(&mut worker, owner, Event::Gone { owner }).is_empty());
    let (up, _) = merge_answer(&mut peer, &mut worker);
    let hub::LinkUp::JobAnswer { answer: hub::JobEnding::Finished { .. }, .. } = up else {
        panic!("the capped job finished");
    };
    let mut cut = None;
    for note in worker.notes().iter() {
        if let Note::JobTimeCut { .. } = note {
            assert!(cut.replace(note).is_none(), "the cut is noted once");
        }
    }
    assert_eq!(
        *cut.expect("the cut's note"),
        Note::JobTimeCut {
            run: JOB.raw(),
            attempt: 2,
            kind: 3,
            verb: b"merge".as_slice().into(),
            line: MERGE_CUT.into()
        },
    );
}

/// temper/docs/design/protocol/hooks.md, 2.3: failure keeps the cut as its first line.
#[test]
fn a_capped_hook_failure_starts_with_its_cut_line() {
    let (mut worker, mut peer) = merge_worker_with_details();
    let owner = merge_cut(&mut worker);
    let tail = b"hook `.temper/hooks/merge`: ran past its 3600 s\nmerge stderr".as_slice().into();
    assert!(merge_event(&mut worker, owner, Event::Exited { owner, exit: Exit::Time, tail }).is_empty());
    assert!(merge_event(&mut worker, owner, Event::Gone { owner }).is_empty());
    let (up, _) = merge_answer(&mut peer, &mut worker);
    let hub::LinkUp::JobAnswer { answer: hub::JobEnding::Failed { failure, detail, .. }, .. } = up else {
        panic!("the hook's time fails the command");
    };
    assert_eq!(failure, hub::JobFailure::Failed);
    assert_eq!(
        detail.as_ref(),
        b"hook `.temper/hooks/merge`: asks 7200 s, past the project's ceiling: runs at 3600 s\nhook `.temper/hooks/merge`: ran past its 3600 s\nmerge stderr",
    );
}
