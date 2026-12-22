//! Land jobs in the same worker, checkout and forge world as prepare.
use super::{HEAD_MESSAGE, REMOTE, World, temper_fake_id};
use jig_domain_link::JobBound;
use skein_lib::{Duration, Token};
use temper_fake_checkout::git::Remote;
use temper_worker_checkout_world::translate;
use temper_worker_domain::{Event, checkout::CandidateMember, host, tooling, wire};

const RUN: Token = Token::new(81);
const ATTEMPT: Token = Token::new(13);
const DESTINATION: &[u8] = b"topic";
const HEAD_BRANCH: &[u8] = b"member";
const MERGE_MESSAGE: &[u8] = b"Merge the member";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Case {
    Squash,
    Trailers,
    Merge,
    Upstream,
    Conflict,
    StaleCheckout,
    StalePush,
    Missing,
    Prefix,
    Unrelated,
    Denied,
    WrongItems,
}

/// The branch has its own edit unless the candidate is a proved prefix.
#[expect(clippy::too_many_lines, reason = "the one-member story keeps its lease, graph and receipt checks together")]
pub fn run(seed: u64, case: Case) -> Result<(), String> {
    let deadline = Duration::from_secs(600);
    let kind = tooling::Kind {
        bound: JobBound { kind: tooling::LAND_KIND, spec: 16_384, result: 8_192, deadline },
        verb: b"land".as_slice().into(),
        delivers: true,
    };
    let mut limits = crate::limits();
    limits.tooling.file_bytes = kind.bound.spec;
    limits.host.application_ask_bytes = 1024;
    limits.host.application_answer_bytes = 512;
    limits.host.detail_bytes = 512;
    limits.checkout.message_bytes = 4_096;
    limits.checkout.conflicts = 8;
    limits.checkout.path_bytes = 64;
    let mut world = World::new(seed, kind.clone(), limits);
    let original = world.forge.branch(REMOTE, DESTINATION).expect("landing branch");
    let conflict = case == Case::Conflict;
    let tip_path = if conflict { b"code".as_slice() } else { b"base" };
    let tip = world.forge.advance(REMOTE, DESTINATION, tip_path, b"base change\n");
    let head_base = if case == Case::Prefix { tip } else { original };
    world.forge.create_branch(REMOTE, HEAD_BRANCH, head_base).expect("member branch");
    let head_path = if conflict { b"code".as_slice() } else { b"feature" };
    let mut head_tree = world.forge.tree(head_base);
    head_tree.insert(head_path.to_vec(), b"head change\n".to_vec());
    head_tree.insert(b".temper/hooks/merge".to_vec(), b"must not run\n".to_vec());
    head_tree.insert(b".temper/hooks/pre-merge".to_vec(), b"must not run\n".to_vec());
    let upstream = if case == Case::Upstream {
        let upstream = world.forge.advance(REMOTE, b"main", b"upstream", b"upstream change\n");
        head_tree.insert(b"upstream".to_vec(), b"upstream change\n".to_vec());
        Some(upstream)
    } else {
        None
    };
    let head = world.forge.store(head_base, upstream, true, head_tree, HEAD_MESSAGE).expect("the member's head");
    world.forge.push(REMOTE, HEAD_BRANCH, head, None).expect("publish the head for fetch");
    let head_commit = translate::commit(head);
    let tip_commit = translate::commit(tip);
    let expected = if case == Case::StaleCheckout { translate::commit(original) } else { tip_commit };
    let branch = if case == Case::Missing { b"missing".as_slice() } else { DESTINATION };
    let squash = [b"SQUASH\n\nChange: 81\nHead: ", temper_fake_id(head).as_slice(), b"\nGoal: 7"].concat();
    let land = if matches!(case, Case::Prefix | Case::Unrelated) {
        wire::Land::Commit { commit: head_commit }
    } else {
        wire::Land::Member {
            member: CandidateMember {
                number: RUN.raw(),
                head: head_commit,
                message: MERGE_MESSAGE.into(),
                squash_message: squash.clone().into(),
                squash: case != Case::Merge,
                head_trailers: matches!(case, Case::Trailers | Case::Upstream | Case::Merge),
            },
            upstream: upstream.map(translate::commit),
        }
    };
    world.event(Event::Ready)?;
    assert_eq!(world.report.kinds.as_ref(), [kind.bound]);
    world.admission_answer = Some(if case == Case::Denied {
        wire::Answer::Unadmitted { words: b"no write record room".as_slice().into() }
    } else {
        wire::Answer::Admitted
    });
    world.event(Event::AssignJob {
        job: host::JobAssignment {
            run: RUN,
            attempt: ATTEMPT,
            kind: tooling::LAND_KIND,
            spec: b"encoded land spec".as_slice().into(),
            deadline,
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
                admit: true,
                tag: 42,
                name: b"work".as_slice().into(),
                address: wire::CheckoutAddress::Resolved(wire::GitAddress { remote: REMOTE.into(), git: None }),
                save: None,
                start: wire::Start::Commit { commit: expected.raw() },
                access: wire::Access::Writable {
                    offer: None,
                    push: if case == Case::WrongItems { HEAD_BRANCH } else { branch }.into(),
                    expected: Some(expected.raw()),
                    landing: None,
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
            warm: None,
            trial: None,
            land: Some(Box::new(wire::LandRequest { branch: branch.into(), tip: expected, land })),
            command: Box::new([]),
            request: Box::new([]),
            refusal: false,
            result: 8_192,
            outdated: false,
        }),
    })?;

    let asks =
        !matches!(case, Case::Conflict | Case::StaleCheckout | Case::Missing | Case::Unrelated | Case::WrongItems);
    let pushes = asks && case != Case::Denied;
    assert_eq!(world.report.pushes, u32::from(pushes), "{case:?}: {:#?}", world.report.trace);
    let proposed = if asks {
        let Some(wire::Ask::Admit {
            tag,
            branch,
            expected: before,
            commit,
            offer,
            rewind,
            claims,
            documents,
            documents_parent,
            merge_base,
            finish_hook,
        }) = world.admission_ask.take()
        else {
            panic!("a leased push must ask")
        };
        assert_eq!((tag, branch.as_ref(), before), (42, DESTINATION, Some(expected.raw())));
        assert!(offer.is_none() && !rewind && claims.is_none() && documents.is_none() && documents_parent.is_none());
        assert_eq!((merge_base, finish_hook), (None, false), "a land job is not a checked delivery");
        Some(commit)
    } else {
        assert!(world.admission_ask.is_none());
        None
    };
    if pushes {
        assert!(world.report.answer.is_none(), "the lease has not been used yet");
        assert_eq!(world.forge.branch(REMOTE, branch), Some(tip));
        world.pushed(case == Case::StalePush)?;
    }
    assert!(world.operations.is_empty(), "the land job never calls tooling");
    assert_eq!(world.message_reads, if case == Case::Trailers { vec![head_commit] } else { Vec::new() });
    let answer = world.report.answer.as_ref().expect("job answered");
    let current = world.forge.branch(REMOTE, branch);
    match case {
        Case::Squash | Case::Trailers | Case::Merge | Case::Upstream | Case::Prefix => {
            let current = current.expect("the job landed on the branch");
            let commit = translate::commit(current).raw();
            assert_eq!(proposed, Some(commit));
            assert_eq!(world.land_answer, Some(wire::LandAnswer::Landed { commit }));
            let host::JobEnding::Finished { result, work } = answer else { panic!("landed: {answer:?}") };
            assert_eq!(result.as_ref(), b"land answer");
            assert!(work.left.is_some());
            assert_eq!(world.forge.parent(current), Some(tip));
            if case == Case::Prefix {
                assert_eq!(current, head, "the proved prefix is pushed as it is");
            } else {
                let mut tree = world.forge.tree(tip);
                for (path, contents) in world.forge.tree(head) {
                    if path != b"code" {
                        tree.insert(path, contents);
                    }
                }
                assert_eq!(world.forge.tree(current), tree);
                let merged = matches!(case, Case::Merge | Case::Upstream);
                assert_eq!(world.forge.merge_parent(current), merged.then_some(head));
                let message = if merged {
                    MERGE_MESSAGE.to_vec()
                } else if case == Case::Trailers {
                    [
                        b"SQUASH\n\nLook-request: 12\nLook-landed: 3\nChange: 81\nHead: ",
                        temper_fake_id(head).as_slice(),
                        b"\nGoal: 7",
                    ]
                    .concat()
                } else {
                    squash
                };
                assert_eq!(world.forge.message(current), message);
            }
        }
        Case::Conflict => {
            assert_eq!(
                world.land_answer,
                Some(wire::LandAnswer::Conflict { files: Box::new([b"code".as_slice().into()]) })
            );
            assert!(matches!(answer, host::JobEnding::Finished { .. }));
            assert_eq!(current, Some(tip));
        }
        Case::StaleCheckout | Case::StalePush | Case::Missing => {
            let observed = current.map(|commit| translate::commit(commit).raw());
            assert_eq!(world.land_answer, Some(wire::LandAnswer::Stale { tip: observed }));
            assert!(matches!(answer, host::JobEnding::Finished { .. }));
            assert_ne!(observed, Some(expected.raw()));
            assert!(proposed.is_none() || observed != proposed, "a stale push did not write its candidate");
        }
        Case::Denied => {
            let host::JobEnding::Failed { failure, detail, .. } = answer else { panic!("undelivered: {answer:?}") };
            assert_eq!(*failure, host::JobFailure::Undelivered(host::DeliveryOutcome::Refused));
            assert!(detail.ends_with(b"no write record room"));
            assert_eq!(current, Some(tip));
            assert!(world.land_answer.is_none());
        }
        Case::Unrelated => {
            let host::JobEnding::Failed { detail, .. } = answer else { panic!("invalid prefix: {answer:?}") };
            assert_eq!(detail.as_ref(), b"land commit does not contain its expected tip");
            assert_eq!(current, Some(tip));
            assert!(world.land_answer.is_none());
        }
        Case::WrongItems => {
            assert!(matches!(answer, host::JobEnding::Refused(host::JobRefusal::Invalid(_))));
            assert_eq!(current, Some(tip));
            assert!(world.land_answer.is_none());
        }
    }
    assert_eq!(world.domain.workspaces(), 0);
    world.event(Event::Link(host::LinkDown::Acknowledge { run: RUN, attempt: ATTEMPT }))?;
    assert_eq!(world.domain.kept_answers(), 0);
    world.event(Event::Shutdown { drain: true })?;
    assert_eq!(world.stops, 1);
    Ok(())
}
