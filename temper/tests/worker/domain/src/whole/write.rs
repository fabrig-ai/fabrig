//! Write assignments in the whole worker world (temper/docs/design/domain/worker/jobs.md, 2).
use super::jobs::World;
use jig_domain_link::{JobBound, JobKind};
use skein_lib::{Duration, Token};
use temper_fake_checkout::git::Remote;
use temper_worker_checkout_world::translate;
use temper_worker_domain::{Event, checkout::write, host, tooling, wire};

const REMOTE: &[u8] = b"org/jobs";
const PUSH: &[u8] = b"topic";
const RUN: Token = Token::new(81);
const ATTEMPT: Token = Token::new(13);
const MESSAGE: &[u8] = b"Write the team's ways";
const WAYS: &[u8] = b".temper/ways.toml";
const WAY: &[u8] = b".temper/ways/hand-it-over.toml";
const CHARTER: &[u8] = b".temper/charters/implementer.md";
const HOOK: &[u8] = b".temper/hooks/deliver";
const INDEX: &[u8] = b"[ways]\n";
const BATCH: &[(&[u8], &[u8])] = &[(WAYS, INDEX), (WAY, b"[name]\n"), (CHARTER, b"# Implementer\n")];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Delivery {
    Add,
    Replace,
    Identical,
    MovedBeforePush,
    RefusedByForge,
}

fn world() -> World {
    let bound = JobBound { kind: JobKind(7), spec: 131_072, result: 512, deadline: Duration::from_secs(600) };
    let mut limits = crate::limits();
    limits.tooling.file_bytes = bound.spec;
    limits.host.detail_bytes = 512;
    let mut world = World::new(718, tooling::Kind { bound, verb: b"write".as_slice().into(), delivers: true }, limits);
    world.title = MESSAGE.into();
    world
}

fn repository(expected: u64) -> wire::Repository {
    let expected = translate::commit(expected).raw();
    wire::Repository {
        qualified: None,
        admit: false,
        tag: 0,
        name: b"work".as_slice().into(),
        remote: REMOTE.into(),
        save: None,
        copy: false,
        git: None,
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

fn assign(files: &[(&[u8], &[u8])], expected: u64) -> Event {
    Event::AssignJob {
        job: host::JobAssignment {
            run: RUN,
            attempt: ATTEMPT,
            kind: tooling::WRITE_KIND,
            spec: b"encoded spec".as_slice().into(),
            deadline: Duration::from_secs(600),
            grants: Box::new([]),
            workspace: Some(host::Workspace { workstream: 81, items: Token::new(0) }),
        },
        items: Ok(wire::Workspace {
            documents: None,
            hook_timeout_max_seconds: 3600,
            rerun: None,
            repositories: Box::new([repository(expected)]),
        }),
        spec: Ok(wire::JobSpec {
            command: Box::new([]),
            request: Box::new([]),
            refusal: false,
            result: 512,
            outdated: false,
            finish: None,
            write: Some(Box::new(write::Request {
                message: MESSAGE.into(),
                files: files
                    .iter()
                    .map(|(path, text)| write::File { path: (*path).into(), text: (*text).into() })
                    .collect(),
            })),
        }),
    }
}

fn end(world: &mut World) -> Result<(), String> {
    assert!(world.operations.is_empty(), "write jobs never ask for project files or a tooling process");
    assert_eq!(world.domain.workspaces(), 0);
    world.event(Event::Link(host::LinkDown::Acknowledge { run: RUN, attempt: ATTEMPT }))?;
    assert_eq!(world.domain.kept_answers(), 0);
    world.event(Event::Shutdown { drain: true })?;
    assert_eq!(world.stops, 1);
    Ok(())
}

pub fn delivery(case: Delivery) -> Result<(), String> {
    let mut world = world();
    let main = world.forge.branch(REMOTE, b"main").expect("main");
    let files = if case == Delivery::Replace {
        for (path, text) in [
            (WAYS, b"old ways".as_slice()),
            (b".temper/ci.toml", b"ci"),
            (HOOK, b"deliver-script"),
            (b".temper/areas.toml", b"areas"),
        ] {
            world.forge.advance(REMOTE, PUSH, path, text);
        }
        world.write_link = Some(HOOK.into());
        &BATCH[..1]
    } else {
        if case == Delivery::Identical {
            for (path, contents) in BATCH {
                world.forge.advance(REMOTE, PUSH, path, contents);
            }
        }
        BATCH
    };
    let tip = world.forge.branch(REMOTE, PUSH).expect("initial destination");
    let mut expected = world.forge.tree(tip);
    for (path, text) in files {
        expected.insert(path.to_vec(), text.to_vec());
    }
    world.event(Event::Ready)?;
    world.event(assign(files, tip))?;
    if case == Delivery::RefusedByForge {
        world.refused_push()?;
    } else if case != Delivery::Identical {
        world.pushed(case == Delivery::MovedBeforePush)?;
    }
    let head = world.forge.branch(REMOTE, PUSH).expect("delivery branch");
    let answer = world.report.answer.as_ref().expect("write job answered once");
    match case {
        Delivery::Add | Delivery::Replace | Delivery::Identical => {
            let host::JobEnding::Finished { result, .. } = answer else { panic!("write job failed: {answer:?}") };
            assert!(result.is_empty());
            assert_eq!(world.report.pushes, u32::from(case != Delivery::Identical));
            if case == Delivery::Identical {
                assert_eq!(head, tip);
            } else {
                assert_ne!(head, tip);
                assert_eq!(world.forge.parent(head), Some(tip));
                assert_eq!(world.forge.merge_parent(head), None);
                assert_eq!(world.forge.message(head), MESSAGE);
            }
            assert_eq!(world.forge.tree(head), expected);
            if case == Delivery::Replace {
                assert_eq!(world.written_links, [HOOK.to_vec()].into());
            }
        }
        Delivery::MovedBeforePush | Delivery::RefusedByForge => {
            let host::JobEnding::Failed { failure, detail, .. } = answer else {
                panic!("undelivered write: {answer:?}")
            };
            let outcome = if case == Delivery::MovedBeforePush {
                assert_ne!(head, tip);
                let mut other = world.forge.tree(tip);
                other.insert(b"code".to_vec(), b"another writer\n".to_vec());
                assert_eq!(world.forge.tree(head), other);
                host::DeliveryOutcome::Stale
            } else {
                assert_eq!(head, tip);
                assert!(detail.windows(7).any(|word| word == b"Refused"), "{detail:?}");
                host::DeliveryOutcome::Failed
            };
            assert_eq!(*failure, host::JobFailure::Undelivered(outcome));
        }
    }
    assert_eq!(world.forge.branch(REMOTE, b"main"), Some(main));
    end(&mut world)
}

pub fn blocked_directory() -> Result<(), String> {
    let mut world = world();
    let blocked = b".temper/ways";
    let tip = world.forge.advance(REMOTE, PUSH, blocked, b"a file at the directory path");
    world.event(Event::Ready)?;
    world.event(assign(BATCH, tip))?;
    let answer = world.report.answer.as_ref().expect("write job answered");
    let host::JobEnding::Failed { detail, .. } = answer else { panic!("expected a failure: {answer:?}") };
    assert!(detail.windows(blocked.len()).any(|part| part == blocked), "{detail:?}");
    assert_eq!(world.forge.branch(REMOTE, PUSH), Some(tip));
    assert_eq!(world.report.pushes, 0);
    end(&mut world)
}

pub fn invalid_request(files: Option<&[(&[u8], &[u8])]>) -> Result<(), String> {
    let mut world = world();
    let tip = world.forge.branch(REMOTE, PUSH).expect("destination");
    let mut event = assign(files.unwrap_or(&[]), tip);
    if files.is_none() {
        let Event::AssignJob { spec, .. } = &mut event else { unreachable!("job fixture") };
        *spec = Err(wire::Undecodable);
    }
    refused(&mut world, event, b"write request")
}

pub fn invalid_items() -> Result<(), String> {
    for (case, expected) in [
        ("empty", b"write repository count".as_slice()),
        ("multiple", b"write repository count".as_slice()),
        ("read only", b"write requires one writable branch".as_slice()),
        ("extra branch", b"write requires one writable branch".as_slice()),
        ("unleased", b"write expected tip is missing".as_slice()),
        ("other commit", b"write start does not match lease".as_slice()),
        ("other branch", b"write start does not match lease".as_slice()),
    ] {
        let mut world = world();
        let tip = world.forge.branch(REMOTE, PUSH).expect("destination");
        let mut event = assign(BATCH, tip);
        let Event::AssignJob { items: Ok(items), .. } = &mut event else { unreachable!("job fixture") };
        let item = &mut items.repositories[0];
        match case {
            "empty" => items.repositories = Box::new([]),
            "multiple" => {
                let mut other = repository(tip);
                other.name = b"other".as_slice().into();
                let mut repositories = std::mem::take(&mut items.repositories).into_vec();
                repositories.push(other);
                items.repositories = repositories.into_boxed_slice();
            }
            "read only" => item.access = wire::Access::ReadOnly,
            "extra branch" => item.save = Some(b"save".as_slice().into()),
            "unleased" => {
                let wire::Access::Writable { expected, .. } = &mut item.access else { unreachable!("writable item") };
                *expected = None;
            }
            "other commit" => item.start = wire::Start::Commit { commit: [1; 32] },
            "other branch" => item.start = wire::Start::Branch { branch: b"main".as_slice().into() },
            _ => unreachable!("write items case"),
        }
        refused(&mut world, event, expected)?;
    }
    Ok(())
}

fn refused(world: &mut World, event: Event, expected: &[u8]) -> Result<(), String> {
    world.event(Event::Ready)?;
    world.event(event)?;
    let answer = world.report.answer.as_ref().expect("invalid write answered");
    let host::JobEnding::Refused(host::JobRefusal::Invalid(host::JobInvalid::Start { why })) = answer else {
        panic!("invalid write job: {answer:?}")
    };
    assert_eq!(why.as_ref(), expected);
    assert_eq!(world.domain.job_why(RUN, ATTEMPT).as_deref(), Some(expected));
    assert_eq!(world.workspace, None, "write admission refuses before allocating a workspace");
    assert_eq!(world.report.pushes, 0);
    end(world)
}
