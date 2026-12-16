//! Merge jobs in the whole worker world (temper/docs/design/domain/worker/jobs.md).

use jig_domain_link::{JobBound, JobKind, OutputEnding, Phase};
use skein_lib::{Duration, Token};
use temper_fake_checkout::git::Remote;
use temper_worker_checkout_world::translate;
use temper_worker_domain::{Event, host, tooling, wire};

use super::jobs::{Report, World};

const RUN: Token = Token::new(81);
const ATTEMPT: Token = Token::new(13);
const REMOTE: &[u8] = b"org/jobs";
const SETTLED: &[u8] = b"{\"settled\":[\"code\"]}";
const LEFT: &[u8] = b"{\"settled\":[],\"left\":[\"code\"]}";
const HOOK_PATH: &[u8] = b".temper/hooks/merge";
const HOOK_COMMAND: &[u8] = b"fabrig/.temper/hooks/merge";
const HOOK_CONFLICT: &[u8] = b"hook `.temper/hooks/merge`: left in conflict";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Case {
    Settled,
    Left,
    Marked,
    ConflictedHook,
    NoHookConflicted,
    NoHookClean,
    PreMergeTrees,
    WrongCommand,
}

fn kind() -> tooling::Kind {
    tooling::Kind {
        bound: JobBound { kind: JobKind(3), spec: 4_096, result: 512, deadline: Duration::from_secs(600) },
        verb: b"merge".as_slice().into(),
        delivers: true,
    }
}

/// A merge in progress, the scripted command, delivery, answer and teardown
/// (temper/docs/design/domain/worker/jobs.md).
pub fn run(seed: u64, case: Case) -> Result<Report, String> {
    let mut limits = crate::limits();
    limits.checkout.conflicts = 1;
    limits.checkout.path_bytes = 64;
    if case == Case::ConflictedHook {
        limits.host.detail_bytes = u32::try_from(HOOK_CONFLICT.len()).expect("room for the hook failure line");
    }
    let mut world = World::new(seed, kind(), limits);
    world.repository = b"fabrig".as_slice().into();
    let program = if case == Case::WrongCommand { b"fabrig/tools/merge".as_slice() } else { HOOK_COMMAND };
    if matches!(case, Case::Settled | Case::Left | Case::Marked) {
        world.forge.advance(REMOTE, b"topic", HOOK_PATH, b"command\n");
    }
    let path = if case == Case::ConflictedHook { HOOK_PATH } else { b"code" };
    let main_path = if case == Case::NoHookClean { b"from-main".as_slice() } else { path };
    if case == Case::PreMergeTrees {
        let original = world.forge.branch(REMOTE, b"main").expect("initial merge base");
        world.forge.advance(REMOTE, b"topic", b".temper/hooks/pre-merge", b"checked hook\n");
        let ours = world.forge.advance(REMOTE, b"topic", b"left-only", b"left\n");
        world.forge.advance(REMOTE, b"main", b"right-only", b"right\n");
        let theirs = world.forge.advance(REMOTE, b"main", b"code", b"replayed\n");
        world.pre_merge_trees = Some(temper_worker_domain::checkout::git::Trees {
            head: translate::commit(ours),
            theirs: translate::commit(theirs),
            base: translate::commit(original),
        });
    }
    let head = world.forge.advance(REMOTE, b"topic", path, b"head\n");
    let base = world.forge.advance(REMOTE, b"main", main_path, b"base\n");
    world.event(Event::Ready)?;
    assert_eq!(world.report.kinds.as_ref(), [kind().bound]);
    assign(&mut world, head, base, program)?;
    match case {
        Case::WrongCommand => world.hook_path_refused(),
        Case::ConflictedHook => conflicted_hook(&mut world)?,
        Case::NoHookConflicted | Case::NoHookClean | Case::PreMergeTrees => {
            world.absent(program, case != Case::NoHookConflicted)?;
        }
        Case::Settled | Case::Left | Case::Marked => {
            let owner = world.start(program)?;
            command(&mut world, owner, head, base, case)?;
        }
    }
    let commit = world.forge.branch(REMOTE, b"topic").expect("delivery branch");
    let answer = world.report.answer.as_ref().expect("one terminal answer");
    let delivered = case == Case::Settled || case == Case::NoHookClean || case == Case::PreMergeTrees;
    match case {
        Case::Settled | Case::Left | Case::NoHookConflicted | Case::NoHookClean | Case::PreMergeTrees => {
            let host::JobEnding::Finished { result: received, work } = answer else { panic!("finished: {answer:?}") };
            let expected = match case {
                Case::Settled => SETTLED,
                Case::Left => LEFT,
                Case::NoHookConflicted => br#"{"settled":[],"hook":"none"}"#,
                Case::NoHookClean => br#"{"settled":[]}"#,
                Case::PreMergeTrees => br#"{"pre-merge":"replayed the split","settled":[]}"#,
                Case::Marked | Case::ConflictedHook | Case::WrongCommand => unreachable!("the job finished"),
            };
            assert_eq!(received.as_ref(), expected);
            assert!(work.saved.is_none());
            assert_eq!(work.left.is_some(), delivered);
        }
        Case::ConflictedHook => {
            assert_eq!(
                answer,
                &host::JobEnding::Failed {
                    failure: host::JobFailure::Failed,
                    detail: HOOK_CONFLICT.into(),
                    work: host::Work { left: None, saved: None },
                }
            );
        }
        Case::Marked => {
            let host::JobEnding::Failed { failure: host::JobFailure::Undelivered(_), work, .. } = answer else {
                panic!("marked file refuses delivery: {answer:?}");
            };
            assert_eq!(*work, host::Work { left: None, saved: None });
        }
        Case::WrongCommand => {} // Checked at assignment, before any tooling operation.
    }
    if delivered {
        assert_eq!(world.report.pushes, 1);
        assert_eq!(world.forge.parent(commit), Some(head));
        assert_eq!(world.forge.merge_parent(commit), Some(base));
    } else {
        assert_eq!(world.report.pushes, 0);
        assert_eq!(commit, head);
    }
    world.report.tree = world.forge.tree(commit);
    assert_eq!(world.domain.workspaces(), 0);
    assert_eq!(world.domain.agent().agents(), 0);
    world.event(Event::Link(host::LinkDown::Acknowledge { run: RUN, attempt: ATTEMPT }))?;
    assert_eq!(world.domain.kept_answers(), 0);
    world.event(Event::Shutdown { drain: true })?;
    assert_eq!(world.stops, 1);
    Ok(world.report)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PreparationOutput {
    Ready,
    Failed,
    Cancelled,
}

/// The preparation is complete locally while the hub still holds its credit.
pub fn output(seed: u64, case: PreparationOutput) -> Result<Report, String> {
    let mut limits = crate::limits();
    limits.checkout.conflicts = 1;
    limits.checkout.path_bytes = 64;
    // Any two records cost more than this room. Until the engine keeps the
    // Begin, the chunk is still waiting for OutputTaken, so End cannot be told.
    limits.host.output_room_bytes = 100;
    if case == PreparationOutput::Failed {
        // Observe the bounded tail of the checkout failure, as before.
        limits.host.detail_bytes = u32::try_from(b"plain merge failed".len()).expect("fixed failure tail");
    }
    let mut world = World::new(seed, kind(), limits);
    world.repository = b"fabrig".as_slice().into();
    world.pre_merge_fails = case == PreparationOutput::Failed;
    world.take_output = false;
    world.forge.advance(REMOTE, b"topic", b".temper/hooks/pre-merge", b"command\n");
    world.forge.advance(REMOTE, b"topic", HOOK_PATH, b"command\n");
    let head = world.forge.advance(REMOTE, b"topic", b"code", b"head\n");
    let base = world.forge.advance(REMOTE, b"main", b"code", b"base\n");
    world.event(Event::Ready)?;
    assign(&mut world, head, base, HOOK_COMMAND)?;
    assert!(world.operations.is_empty(), "the merge command cannot start before pre-merge's end is told");
    assert_eq!(
        world
            .domain
            .hosting()
            .as_slice()
            .first()
            .unwrap_or_else(|| panic!("job still hosted: {:?}", world.report.answer))
            .phase,
        Phase::Preparing
    );
    assert_eq!(world.report.output.len(), 1, "only the Begin has room");
    if case == PreparationOutput::Cancelled {
        world.event(Event::Link(host::LinkDown::Cancel { run: RUN, attempt: ATTEMPT }))?;
    }
    world.take_last_output()?;
    assert_eq!(world.report.output.len(), 2, "End has been told but still has no room");
    assert_eq!(world.operations.is_empty(), case != PreparationOutput::Ready);
    world.take_last_output()?;
    world.take_last_output()?;
    if case == PreparationOutput::Ready {
        world.take_output = true;
        let owner = world.start_output(HOOK_COMMAND, b"hook `.temper/hooks/merge`")?;
        world.end_output(owner, OutputEnding::Exited { code: 0 })?;
        command(&mut world, owner, head, base, Case::Settled)?;
    }
    assert!(world.report.answer.is_some());
    world.event(Event::Link(host::LinkDown::Acknowledge { run: RUN, attempt: ATTEMPT }))?;
    world.event(Event::Shutdown { drain: true })?;
    assert_eq!(world.stops, 1);
    Ok(world.report)
}

fn conflicted_hook(world: &mut World) -> Result<(), String> {
    let owner = world.spawning_with_conflict(HOOK_COMMAND, Some(tooling::Conflict::Path))?;
    world.event(Event::Job {
        owner,
        event: tooling::Event::Exited { owner, exit: tooling::Exit::NotRun, tail: HOOK_CONFLICT.into() },
    })?;
    assert!(world.operations.is_empty(), "the failed check does not read a result");
    world.event(Event::Job { owner, event: tooling::Event::Gone { owner } })
}

fn assign(world: &mut World, head: u64, base: u64, program: &[u8]) -> Result<(), String> {
    world.event(Event::AssignJob {
        job: host::JobAssignment {
            run: RUN,
            attempt: ATTEMPT,
            kind: JobKind(3),
            spec: b"encoded spec".as_slice().into(),
            deadline: Duration::from_secs(5),
            grants: Box::new([]),
            workspace: Some(host::Workspace { workstream: 81, items: Token::new(0) }),
        },
        items: Ok(wire::Workspace {
            confined: false,
            files: None,
            documents: None,
            rerun: None,
            hook_timeout_max_seconds: 3600,
            repositories: Box::new([wire::Repository {
                copy: false,
                qualified: None,
                admit: false,
                tag: 0,
                name: b"fabrig".as_slice().into(),
                remote: REMOTE.into(),
                save: None,
                git: None,
                start: wire::Start::Merge { branch: b"topic".as_slice().into(), base: translate::commit(base).raw() },
                access: wire::Access::Writable {
                    offer: None,
                    push: b"topic".as_slice().into(),
                    landing: None,
                    expected: Some(translate::commit(head).raw()),
                    delivered: None,
                    pin: None,
                },
                identity: 7,
                account: None,
            }]),
        }),
        spec: Ok(wire::JobSpec {
            finish: None,
            write: None,
            land: None,
            warm: None,
            trial: None,
            command: program.into(),
            request: b"request".as_slice().into(),
            refusal: false,
            result: 512,
            outdated: false,
        }),
    })?;
    Ok(())
}

fn command(world: &mut World, owner: Token, head: u64, base: u64, case: Case) -> Result<(), String> {
    let workspace = world.workspace.expect("merge checkout prepared");
    let directory = translate::dir(workspace);
    let repository = [directory.as_slice(), b"/fabrig"].concat();
    let code = [repository.as_slice(), b"/code"].concat();
    let marked = world.disk.content(&code).expect("conflicting file").to_vec();
    assert!(marked.starts_with(b"<<<<<<<"));
    assert!(marked.windows(b"head\n".len()).any(|part| part == b"head\n"));
    assert!(marked.windows(b"base\n".len()).any(|part| part == b"base\n"));
    assert_eq!(
        world.disk.content(&[repository.as_slice(), b"/.git/MERGE_HEAD"].concat()),
        Some(base.to_le_bytes().as_slice())
    );
    assert_eq!(world.forge.branch(REMOTE, b"topic"), Some(head));
    if case == Case::Settled {
        // The scripted command edits the file and records its staged snapshot on the fake disk.
        world.disk.write(&code, b"settled\n");
        world.disk.write(&[repository.as_slice(), b"/.git/index"].concat(), b"code\0settled\n");
    }
    let result = if case == Case::Left { LEFT } else { SETTLED };
    world.disk.write(&[directory.as_slice(), b"/result.json"].concat(), result);
    world.event(Event::Job {
        owner,
        event: tooling::Event::Exited {
            owner,
            exit: tooling::Exit::Code(if case == Case::Left { 3 } else { 0 }),
            tail: Box::new([]),
        },
    })?;
    let (read_owner, op) = world.operations.pop_front().expect("read command result");
    assert_eq!(read_owner, owner);
    let tooling::Request::Read { owner: inner, path, most } = op else { panic!("read result") };
    assert_eq!(inner, owner);
    assert_eq!(path.as_ref(), format!("workspaces/{}/result.json", workspace.raw()).as_bytes());
    assert_eq!(most, 512);
    world.event(Event::Job { owner, event: tooling::Event::Read { owner, bytes: Some(result.into()) } })?;
    if case == Case::Settled {
        assert!(world.report.answer.is_none(), "push before answer");
        world.pushed(false)?;
    }
    assert!(world.report.answer.is_none(), "process gone before answer");
    world.event(Event::Job { owner, event: tooling::Event::Gone { owner } })?;
    assert!(world.operations.is_empty());
    Ok(())
}
