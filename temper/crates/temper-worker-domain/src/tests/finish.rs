//! A kind-5 offer at the worker's git, hook and codec boundaries.

use super::{fixtures, harness::Harness};
use crate::checkout::git::{Commit, Done, Into, Op, Want};
use crate::{Domain, Event, ProcessOutput, Request, host, tooling, wire};
use jig_domain_link::{JobBound, OutputEnding, OutputPart, OutputPipe};
use skein_lib::{Duration, List, Queue, Time, Token};

const HEAD: Commit = Commit::new([1; 32]);
const PIN: Commit = Commit::new([2; 32]);
const OFFER: Commit = Commit::new([3; 32]);
const DEADLINE: Duration = Duration::from_secs(12);
const REPO: &[u8] = b"repo";
const BRANCH: &[u8] = b"change";
const HOOK: &[u8] = b"repo/.temper/hooks/finish";

fn assignment(hook: bool, push: bool) -> Event {
    let mut items = fixtures::items(&[REPO]);
    items.hook_timeout_max_seconds = 67;
    items.repositories[0].start = wire::Start::Commit { commit: OFFER.raw() };
    items.repositories[0].access = wire::Access::Writable {
        push: BRANCH.into(),
        expected: if push { Some(HEAD.raw()) } else { None },
        landing: None,
        delivered: None,
        pin: Some(PIN.raw()),
        offer: None,
    };
    Event::AssignJob {
        job: host::JobAssignment {
            run: fixtures::RUN,
            attempt: fixtures::ATTEMPT,
            kind: tooling::FINISH_KIND,
            spec: b"spec".as_slice().into(),
            deadline: DEADLINE,
            workspace: Some(host::Workspace { workstream: fixtures::WORKSTREAM, items: Token::new(0) }),
            grants: Box::new([]),
        },
        items: Ok(items),
        spec: Ok(wire::JobSpec {
            command: if hook { HOOK.into() } else { Box::new([]) },
            request: Box::new([]),
            refusal: false,
            result: 512,
            outdated: false,
            finish: Some(wire::FinishRequest { hook, push }),
            write: None,
            land: None,
            trial: None,
            warm: None,
        }),
    }
}

fn offer(h: &mut Harness, event: Event) -> Request {
    let (mut pinned, mut checked_out) = (false, false);
    let mut pending = Queue::uncapped();
    for row in h.step(event) {
        pending.push(row);
    }
    while let Some(row) = pending.pop() {
        if let Request::Git { .. } = row {
            continue;
        }
        let Request::Io { owner, ref op, .. } = row else {
            assert!(pinned && checked_out, "prepare precedes running or answering");
            assert!(pending.is_empty(), "the finish starts once");
            return row;
        };
        let done = match op {
            Op::ChatFiles { .. } => unreachable!("this fixture has no chat files"),
            Op::Base { .. } => unreachable!("this fixture runs no base updates"),
            Op::Documents { .. } => unreachable!("not a documents fixture"),
            Op::Fetch { want: Want::Commit { commit }, into, at, .. } => {
                assert_eq!(at.repository.as_ref(), REPO);
                match into {
                    Into::Landing => {
                        assert_eq!(*commit, PIN);
                        pinned = true;
                    }
                    Into::Fetched => assert_eq!(*commit, OFFER),
                }
                Done::Fetched { commit: *commit }
            }
            Op::Fetch { want: Want::Branch { branch }, .. } => {
                assert_eq!(branch.as_ref(), BRANCH);
                Done::Fetched { commit: HEAD }
            }
            Op::CheckOut { at, commit, .. } => {
                assert!(pinned);
                assert_eq!(at.repository.as_ref(), REPO);
                assert_eq!(*commit, OFFER);
                checked_out = true;
                Done::Succeeded
            }
            Op::PushLeased { .. } => {
                assert!(pinned && checked_out);
                assert!(pending.is_empty());
                return row;
            }
            Op::Make { .. }
            | Op::Store { .. }
            | Op::Clone { .. }
            | Op::CopyBase { .. }
            | Op::Pack { .. }
            | Op::Counts { .. }
            | Op::Reds { .. } => Done::Succeeded,
            other @ (Op::Fetch { want: Want::Default, .. }
            | Op::Keep { .. }
            | Op::Reset { .. }
            | Op::Look { .. }
            | Op::Point { .. }
            | Op::Create { .. }
            | Op::IsAncestor { .. }
            | Op::Message { .. }
            | Op::CommitMessages { .. }
            | Op::Brings { .. }
            | Op::DiffPaths { .. }
            | Op::ProjectHead { .. }
            | Op::WriteFiles { .. }
            | Op::Tracked { .. }
            | Op::Replay { .. }
            | Op::FinishHook { .. }
            | Op::Merge { .. }
            | Op::Commit { .. }
            | Op::Contents { .. }
            | Op::Push { .. }) => panic!("unexpected git before finish: {other:?}"),
        };
        for next in h.step(Event::Done { owner, done }) {
            pending.push(next);
        }
    }
    panic!("finish did not start");
}

fn hooked(h: &mut Harness, start: Request, exit: tooling::Exit, output: &[u8], files: &[&[u8]]) -> Request {
    let owner = spawned(h, start);
    check_ended(h, owner, exit, output, files)
}

fn spawned(h: &mut Harness, start: Request) -> Token {
    let Request::Job { owner, op: tooling::Request::Spawn { args, dir, program, hooks, deadline, .. } } = start else {
        panic!("finish spawns as a check: {start:?}");
    };
    assert!(dir.ends_with(b"/repo"));
    assert_eq!(program.as_ref(), skein_lib::bytes::concat(&[&dir, b"/", tooling::FINISH_HOOK]).as_ref());
    assert_eq!(args.as_ref(), &[program]);
    assert_eq!(hooks.ceiling, 67);
    assert_eq!(deadline, h.env.now.saturating_add(DEADLINE));
    assert!(h.step(Event::Job { owner, event: tooling::Event::Spawned { owner } }).is_empty());
    owner
}

fn check_ended(h: &mut Harness, owner: Token, exit: tooling::Exit, output: &[u8], files: &[&[u8]]) -> Request {
    assert!(
        h.step(Event::Job { owner, event: tooling::Event::CheckExited { owner, exit, tail: output.into(), cut: 0 } })
            .is_empty()
    );
    assert_eq!(h.domain.workspaces(), 1, "inspection waits for the whole process to go");
    let next = one(h, Event::Job { owner, event: tooling::Event::Gone { owner } });
    let Request::Io { owner, op: Op::Tracked { at, commit }, deadline } = next else { return next };
    assert_eq!(at.repository.as_ref(), REPO);
    assert_eq!(commit, OFFER);
    assert_eq!(deadline, h.env.now.saturating_add(DEADLINE));
    let mut listed = List::with_capacity(u32::try_from(files.len()).unwrap());
    for path in files {
        listed.push(Box::from(*path)).unwrap();
    }
    one(h, Event::Done { owner, done: Done::paths(listed.into_boxed()) })
}

fn one(h: &mut Harness, event: Event) -> Request {
    let mut rows = h.step(event).into_iter();
    let row = rows.next().expect("one next operation");
    assert!(rows.next().is_none());
    row
}

#[test]
fn finish_checks_the_offer_before_spending_its_lease() {
    use tooling::Exit;
    use wire::FinishAnswer;
    let passed = || FinishAnswer::Passed { commit: None };
    let path = b"tracked.rs".as_slice();
    let refusal = b"test failed\n".as_slice();
    let broken = b"hook `.temper/hooks/finish`: not found".as_slice();
    let cases = [
        (Some((Exit::Code(0), b"".as_slice())), &[][..], false, None, Some(passed())),
        (
            Some((Exit::Code(1), refusal)),
            &[],
            true,
            None,
            Some(FinishAnswer::Refused { output: refusal.into(), cut: 0 }),
        ),
        (
            Some((Exit::Code(0), b"".as_slice())),
            &[path],
            true,
            None,
            Some(FinishAnswer::Changed { files: Box::new([path.into()]) }),
        ),
        (Some((Exit::NotRun, broken)), &[], true, None, Some(FinishAnswer::Refused { output: broken.into(), cut: 0 })),
        (Some((Exit::Code(0), b"".as_slice())), &[], true, Some(Done::Rejected), Some(FinishAnswer::Stale)),
        (
            Some((Exit::Code(0), b"".as_slice())),
            &[],
            true,
            Some(Done::Succeeded),
            Some(FinishAnswer::Passed { commit: Some(OFFER.raw()) }),
        ),
        (Some((Exit::Deadline, b"".as_slice())), &[], true, None, None),
        (None, &[], true, Some(Done::Succeeded), Some(FinishAnswer::Passed { commit: Some(OFFER.raw()) })),
        (None, &[], false, None, Some(passed())),
    ];
    for (hook, files, push, pushed, expected) in cases {
        let mut h = finish_worker();
        let start = offer(&mut h, assignment(hook.is_some(), push));
        let next = if let Some((exit, output)) = hook { hooked(&mut h, start, exit, output, files) } else { start };
        let encode = if let Some(done) = pushed {
            let Request::Io { owner, op: Op::PushLeased { commit, branch, expected, .. }, deadline } = next else {
                panic!("clean finish must spend the assigned lease: {next:?}")
            };
            assert_eq!((commit, expected), (OFFER, HEAD));
            assert_eq!(branch.as_ref(), BRANCH);
            assert_eq!(deadline, h.env.now.saturating_add(DEADLINE));
            one(&mut h, Event::Done { owner, done })
        } else {
            next
        };
        let Some(expected) = expected else {
            let Request::JobAnswer { answer: host::JobEnding::Failed { failure, .. }, .. } = encode else {
                panic!("the deadline fails the job: {encode:?}");
            };
            assert_eq!(failure, host::JobFailure::Deadline);
            assert_eq!(h.domain.workspaces(), 0);
            continue;
        };
        let Request::EncodeFinish { owner, answer } = encode else {
            panic!("finish produces a typed answer: {encode:?}")
        };
        assert_eq!(answer, expected);
        let bytes = b"encoded finish".as_slice();
        let Request::JobAnswer { answer: host::JobEnding::Finished { result, .. }, .. } =
            one(&mut h, Event::FinishEncoded { owner, result: Some(bytes.into()) })
        else {
            panic!("finish job answer")
        };
        assert_eq!(result.as_ref(), bytes);
        assert_eq!(h.domain.workspaces(), 0);
    }
}

fn finish_worker() -> Harness {
    let mut h = Harness::new();
    h.env.limits.tooling.file_bytes = 8_192;
    h.domain = Domain::new(
        &h.env.limits,
        Box::new([tooling::Kind {
            bound: JobBound { kind: tooling::FINISH_KIND, spec: 4_096, result: 8_192, deadline: DEADLINE },
            verb: b"finish".as_slice().into(),
            delivers: false,
        }]),
    );
    h.env.now = Time::from_nanos(1);
    h.step(Event::Ready);
    h
}

#[test]
fn a_finish_hook_streams_output_beside_its_refusal_tail() {
    const LABEL: &[u8] = b"hook `.temper/hooks/finish`";
    const TAIL: &[u8] = b"test failed\n";
    let mut h = finish_worker();
    let start = offer(&mut h, assignment(true, true));
    let Request::Job { owner, .. } = &start else { panic!("a finish hook") };
    let owner = *owner;
    let request = one(
        &mut h,
        Event::JobOutput { owner, event: ProcessOutput::Began { label: LABEL.into(), wall: skein_lib::Wall::EPOCH } },
    );
    let Request::Link(host::LinkUp::Output { output, .. }) = request else { panic!("the process begins") };
    assert_eq!((output.process, output.at), (1, 0));
    let OutputPart::Begin(begin) = output.part else { panic!("a begin record") };
    assert_eq!(begin.label.as_ref(), LABEL);
    spawned(&mut h, start);
    let at = h.env.now;
    assert!(
        h.step(Event::JobOutput {
            owner,
            event: ProcessOutput::Read { pipe: OutputPipe::Stdout, bytes: TAIL.into(), at }
        })
        .is_empty()
    );
    let rows = h.step(Event::JobOutput {
        owner,
        event: ProcessOutput::Ended { ending: OutputEnding::Exited { code: 1 }, wall: skein_lib::Wall::EPOCH },
    });
    let [
        Request::Link(host::LinkUp::Output { output: bytes, .. }),
        Request::Link(host::LinkUp::Output { output: end, .. }),
    ] = &*rows
    else {
        panic!("the chunk and end: {rows:?}");
    };
    assert_eq!((bytes.process, end.process), (1, 1));
    let OutputPart::Chunk(chunk) = &bytes.part else { panic!("the refusal's printout") };
    assert_eq!(chunk.bytes.as_ref(), TAIL);
    let OutputPart::End(ended) = &end.part else { panic!("the process end") };
    assert_eq!(ended.ending, OutputEnding::Exited { code: 1 });
    assert!(
        h.step(Event::Link(host::LinkDown::OutputKept {
            run: fixtures::RUN,
            attempt: fixtures::ATTEMPT,
            output: end.number
        }))
        .is_empty()
    );
    let result = check_ended(&mut h, owner, tooling::Exit::Code(1), TAIL, &[]);
    let Request::EncodeFinish { answer, .. } = result else { panic!("refusal to encode: {result:?}") };
    assert_eq!(answer, wire::FinishAnswer::Refused { output: TAIL.into(), cut: 0 });
}
