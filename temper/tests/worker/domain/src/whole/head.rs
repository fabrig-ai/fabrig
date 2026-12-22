//! Head assignments in the whole worker world.
use super::jobs::World;
use jig_domain_link::JobBound;
use skein_lib::{Duration, Token};
use temper_fake_checkout::git::Remote;
use temper_worker_checkout_world::translate;
use temper_worker_domain::{Event, host, tooling, wire};

const REMOTE: &[u8] = b"org/jobs";
const PUSH: &[u8] = b"topic";
const RUN: Token = Token::new(81);
const ATTEMPT: Token = Token::new(13);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Delivery {
    First,
    FirstUnchanged,
    Later,
    Directory,
    File,
    AlreadyPrepared,
    MovedBeforePrepare,
    MovedBeforePush,
    RefusedByForge,
}

fn world() -> World {
    world_with_limits(crate::limits())
}

fn world_with_limits(limits: temper_worker_domain::Limits) -> World {
    let kind = tooling::Kind {
        bound: JobBound { kind: tooling::HEAD_KIND, spec: 4096, result: 512, deadline: Duration::from_secs(600) },
        verb: b"head".as_slice().into(),
        delivers: true,
    };
    World::new(735, kind, limits)
}

fn hex(commit: u64) -> String {
    use std::fmt::Write as _;
    let mut digits = String::with_capacity(40);
    for byte in &translate::commit(commit).raw()[..20] {
        write!(digits, "{byte:02x}").expect("hex written");
    }
    digits
}

fn request(source: u64, base: u64) -> String {
    format!(r#"{{"version": 1, "goal": 7, "source": "{}", "base": "{}"}}"#, hex(source), hex(base))
}

fn repository(name: &[u8], expected: u64) -> wire::Repository {
    let expected = translate::commit(expected).raw();
    wire::Repository {
        qualified: None,
        admit: false,
        tag: 0,
        name: name.into(),
        address: wire::CheckoutAddress::Resolved(wire::GitAddress { remote: REMOTE.into(), git: None }),
        save: None,
        copy: false,
        start: wire::Start::Commit { commit: expected },
        access: wire::Access::Writable {
            push: PUSH.into(),
            expected: Some(expected),
            landing: None,
            delivered: None,
            pin: None,
            offer: None,
        },
        identity: 7,
        account: None,
    }
}

fn assign(request: &str, expected: u64) -> Event {
    Event::AssignJob {
        job: host::JobAssignment {
            run: RUN,
            attempt: ATTEMPT,
            kind: tooling::HEAD_KIND,
            spec: b"encoded spec".as_slice().into(),
            deadline: Duration::from_secs(600),
            grants: Box::new([]),
            workspace: Some(host::Workspace { workstream: 81, items: Token::new(0) }),
        },
        items: Ok(wire::Workspace {
            confined: false,
            files: None,
            documents: None,
            hook_timeout_max_seconds: 3600,
            rerun: None,
            repositories: Box::new([repository(b"work", expected)]),
        }),
        spec: Ok(wire::JobSpec {
            command: Box::new([]),
            request: request.as_bytes().into(),
            refusal: false,
            result: 512,
            outdated: false,
            finish: None,
            write: None,
            land: None,
            warm: None,
            trial: None,
        }),
    }
}

fn end(world: &mut World) -> Result<(), String> {
    assert!(world.operations.is_empty(), "head jobs never ask for project files or a process");
    assert_eq!(world.domain.workspaces(), 0);
    world.event(Event::Link(host::LinkDown::Acknowledge { run: RUN, attempt: ATTEMPT }))?;
    assert_eq!(world.domain.kept_answers(), 0);
    world.event(Event::Shutdown { drain: true })?;
    assert_eq!(world.stops, 1);
    Ok(())
}

/// A job's projection and guarded delivery from its declared assignment to release.
pub fn delivery(case: Delivery) -> Result<(), String> {
    let mut world = world();
    let initial = world.forge.branch(REMOTE, b"main").expect("main");
    world.forge.create_branch(REMOTE, b"goal", initial).expect("goal branch");
    let code = world.forge.advance(REMOTE, b"goal", b"src/x.rs", b"source code");
    let source = if case == Delivery::FirstUnchanged {
        code
    } else {
        world.forge.advance(REMOTE, b"goal", b".goal/a.md", b"private plan")
    };
    world.forge.push(REMOTE, PUSH, source, Some(initial)).expect("first head starts at source");
    let mut projected = world.forge.tree(source);
    projected.remove(b".goal/a.md".as_slice());
    let (source, tip) = if matches!(case, Delivery::Later | Delivery::AlreadyPrepared) {
        let first = world.forge.store(source, None, true, projected.clone(), b"first projection").expect("first head");
        world.forge.push(REMOTE, PUSH, first, Some(source)).expect("first projection published");
        if case == Delivery::Later {
            let source = world.forge.advance(REMOTE, b"goal", b"src/x.rs", b"later source");
            projected.insert(b"src/x.rs".to_vec(), b"later source".to_vec());
            (source, first)
        } else {
            (source, first)
        }
    } else {
        (source, source)
    };
    // B has other changes that are not part of S. Only its .goal entry is projected.
    let mut base = world.forge.advance(REMOTE, b"main", b"base-only", b"not in source");
    if let Some(path) = match case {
        Delivery::Directory => Some(b".goal/b.md".as_slice()),
        Delivery::File => Some(b".goal".as_slice()),
        _ => None,
    } {
        base = world.forge.advance(REMOTE, b"main", path, b"base entry");
        projected.insert(path.to_vec(), b"base entry".to_vec());
    }
    if case == Delivery::MovedBeforePrepare {
        world.forge.advance(REMOTE, PUSH, b"code", b"another writer\n");
    }
    world.title = format!("Prepare goal 7's landing at {}", &hex(source)[..12]).into_bytes().into();
    world.event(Event::Ready)?;
    world.event(assign(&request(source, base), tip))?;
    match case {
        Delivery::AlreadyPrepared | Delivery::MovedBeforePrepare => assert_eq!(world.report.pushes, 0),
        Delivery::RefusedByForge => world.refused_push()?,
        _ => world.pushed(case == Delivery::MovedBeforePush)?,
    }
    let pushed = world.forge.branch(REMOTE, PUSH).expect("head branch");
    let answer = world.report.answer.as_ref().expect("head job answered");
    match case {
        Delivery::MovedBeforePrepare | Delivery::MovedBeforePush | Delivery::RefusedByForge => {
            let host::JobEnding::Failed { failure, detail, .. } = answer else {
                panic!("undelivered head: {answer:?}")
            };
            let outcome = if case == Delivery::RefusedByForge {
                assert_eq!(pushed, tip);
                assert!(detail.windows(7).any(|word| word == b"Refused"), "{detail:?}");
                host::DeliveryOutcome::Failed
            } else {
                assert_ne!(pushed, tip, "the other writer remains on the branch");
                assert_eq!(
                    world.forge.tree(pushed).get(b"code".as_slice()).map(Vec::as_slice),
                    Some(b"another writer\n".as_slice())
                );
                host::DeliveryOutcome::Stale
            };
            assert_eq!(*failure, host::JobFailure::Undelivered(outcome));
        }
        Delivery::First
        | Delivery::FirstUnchanged
        | Delivery::Later
        | Delivery::Directory
        | Delivery::File
        | Delivery::AlreadyPrepared => {
            let host::JobEnding::Finished { result, .. } = answer else { panic!("finished head: {answer:?}") };
            assert!(result.is_empty());
            if case == Delivery::AlreadyPrepared {
                assert_eq!(pushed, tip);
            } else {
                assert_eq!(world.report.pushes, 1);
                assert_ne!(pushed, tip);
                assert_eq!(world.forge.parent(pushed), Some(tip));
                assert_eq!(world.forge.merge_parent(pushed), (tip != source).then_some(source));
                assert_eq!(world.forge.message(pushed), world.title.as_ref());
            }
            assert_eq!(world.forge.tree(pushed), projected);
            assert_eq!(world.forge.branch(REMOTE, b"goal"), Some(source));
            assert_eq!(world.forge.branch(REMOTE, b"main"), Some(base));
        }
    }
    end(&mut world)
}

/// Refusals happen before there is a checkout or process.
pub fn invalid(request: &str) -> Result<(), String> {
    let mut world = world();
    let tip = world.forge.branch(REMOTE, PUSH).expect("tip");
    // Even a stale destination is not examined for an invalid request.
    world.forge.advance(REMOTE, PUSH, b"code", b"another writer\n");
    world.event(Event::Ready)?;
    world.event(assign(request, tip))?;
    let answer = world.report.answer.as_ref().expect("refused head job");
    let host::JobEnding::Refused(host::JobRefusal::Invalid(host::JobInvalid::Start { why })) = answer else {
        panic!("invalid head request: {answer:?}");
    };
    assert_eq!(why.as_ref(), b"head request");
    assert_eq!(world.workspace, None, "the invalid request does not allocate a workspace");
    assert_eq!(world.report.pushes, 0);
    end(&mut world)
}

pub fn invalid_items() -> Result<(), String> {
    for (case, expected) in [
        ("empty", b"head repository count".as_slice()),
        ("multiple", b"head repository count".as_slice()),
        ("read only", b"head repository must be writable".as_slice()),
        ("unleased", b"head expected tip is missing".as_slice()),
        ("other commit", b"head start does not match lease".as_slice()),
        ("other branch", b"head start does not match lease".as_slice()),
        ("title", b"head title exceeds message bound".as_slice()),
    ] {
        let mut limits = crate::limits();
        if case == "title" {
            limits.checkout.message_bytes = 39;
        }
        let mut world = world_with_limits(limits);
        let tip = world.forge.branch(REMOTE, PUSH).expect("tip");
        let mut event = assign(&request(tip, tip), tip);
        let Event::AssignJob { items: Ok(items), .. } = &mut event else { unreachable!("head job fixture") };
        let item = &mut items.repositories[0];
        match case {
            "empty" => items.repositories = Box::new([]),
            "multiple" => {
                let mut repositories = std::mem::take(&mut items.repositories).into_vec();
                repositories.push(repository(b"other", tip));
                items.repositories = repositories.into_boxed_slice();
            }
            "read only" => item.access = wire::Access::ReadOnly,
            "unleased" => {
                let wire::Access::Writable { expected, .. } = &mut item.access else { unreachable!() };
                *expected = None;
            }
            "other commit" => item.start = wire::Start::Commit { commit: [1; 32] },
            "other branch" => item.start = wire::Start::Branch { branch: b"main".as_slice().into() },
            "title" => {}
            _ => unreachable!("head items case"),
        }
        world.event(Event::Ready)?;
        world.event(event)?;
        let answer = world.report.answer.as_ref().expect("refused head job");
        let host::JobEnding::Refused(host::JobRefusal::Invalid(host::JobInvalid::Start { why })) = answer else {
            panic!("{case}: {answer:?}");
        };
        assert_eq!(why.as_ref(), expected, "{case}");
        assert_eq!(world.domain.job_why(RUN, ATTEMPT).as_deref(), Some(expected), "{case}");
        assert_eq!(world.workspace, None, "{case}");
        assert_eq!(world.report.pushes, 0, "{case}");
        end(&mut world)?;
    }
    Ok(())
}

/// A SHA-256-shaped request is admitted and reaches the destination comparison.
pub fn accepts_sha256() -> Result<(), String> {
    let mut world = world();
    let tip = world.forge.branch(REMOTE, PUSH).expect("tip");
    let request = format!(r#"{{"source":"{}","goal":7,"base":"{}","version":1}}"#, "a".repeat(64), "b".repeat(64));
    world.forge.advance(REMOTE, PUSH, b"code", b"another writer\n");
    world.event(Event::Ready)?;
    world.event(assign(&request, tip))?;
    let answer = world.report.answer.as_ref().expect("head job answered");
    assert!(
        matches!(
            answer,
            host::JobEnding::Failed { failure: host::JobFailure::Undelivered(host::DeliveryOutcome::Stale), .. }
        ),
        "SHA-256 passes the request check: {answer:?}"
    );
    assert!(world.workspace.is_some());
    assert_eq!(world.report.pushes, 0);
    end(&mut world)
}
