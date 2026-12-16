//! A party's release retires a failed resolution and reads the goal anew
//! (temper/docs/design/domain/forge/change/repairs.md, A release).
use super::goal_branch::{branch_tip, running_goal_in};
use super::goal_landing::{ended, finish_run, land_into_goal, row, status};
use super::*;
use temper_engine_domain_forge_change::{Cause, Delegate, State};

const STEPS: u32 = 1000;
const CHANNEL: Token = Token::new(7);

fn goal_world(merge_job: bool) -> (World, engine::Assignment, Box<[u8]>) {
    let world = World::configured_limits(
        true,
        true,
        true,
        1000,
        Gate { agent: true, ..Gate::default() },
        None,
        goal_branch::with_goals(StoryLimits {
            merge_kind: merge_job,
            merge_authority: merge_job,
            // These cases release one landing in place, with room for its next delegate.
            landing_attempts: Some(1),
            forge_peer_calls: Some(8), // A scripted status or ancestry probe may overlap the engine's reads.
            request_retention: Some(Duration::from_secs(600)),
            ..StoryLimits::default()
        }),
    );
    let mut world = goal_branch::method(world);
    super::goal_landing::project_plan(&mut world);
    world.send(protocol::hello_slots(CHANNEL, 2, Box::new([])));
    running_goal_in(world)
}

fn wait_held(world: &mut World, task: u64) {
    for _ in 0..STEPS {
        world.tick();
        if matches!(live_task(world, task).phase, tasks::Phase::Held { .. }) && world.store.pending.is_empty() {
            break;
        }
    }
    assert!(
        matches!(
            row(world, task).change.state,
            State::Held { hold: temper_engine_domain_forge_change::Hold { cause: Cause::Failed, .. }, .. }
        ),
        "{:?}",
        row(world, task)
    );
    assert!(matches!(live_task(world, task).phase, tasks::Phase::Held { .. }));
}

fn release(world: &mut World, task: u64, revision: u64) {
    world.renew_sign_in();
    world.send(engine::Event::Party(engine::PartyInput::Act {
        act: Box::new({
            let intent = jig_domain_people::PartyIntent::one(
                jig_domain_contract::requests::ApplicationScope::Project(1),
                jig_domain_contract::ops::Op::Release { task, revision, again: None },
            );
            jig_domain_contract::ops::Act {
                by: jig_domain_contract::ops::Actor::Party {
                    reply: ReplyTo::new(Token::new(960)),
                    sign_in: world.signed_in.expect("owner signed in"),
                    key: [96; 16],
                },
                scope: intent.scope,
                ops: intent.ops,
                compound: intent.compound,
            }
        }),
        carrying: None,
        models: Box::new([]),
        kinds: Box::new([]),
    }));
}

fn fail_delegate(world: &mut World, task: u64, merge_job: bool, head: u64, base: u64) -> (u64, u64) {
    let mut reviewed = None;
    for _ in 0..STEPS {
        world.tick();
        if let Some((child, Delegate::Gate { .. })) = row(world, task).delegate {
            if reviewed != Some(child)
                && let Some(gate) = world.assigned.iter().find(|run| run.task == child).cloned()
            {
                reviewed = Some(child);
                reviews::finish_review(
                    world,
                    &gate,
                    tasks::TaskResult::Verdict {
                        raised: Box::new([]),
                        code: 1,
                        fields: Box::new([]),
                        words: b"approved".as_slice().into(),
                    },
                );
            }
            continue;
        }
        if row(world, task).delegate.is_some_and(|(child, _)| {
            world.assigned.iter().any(|run| run.task == child) || world.jobs.iter().any(|job| job.run.raw() == child)
        }) {
            break;
        }
    }
    let (child, kind) = row(world, task).delegate.expect("conflict delegate");
    assert!(if merge_job { matches!(kind, Delegate::Merge { .. }) } else { matches!(kind, Delegate::Resolve { .. }) });
    let tree = world.files_with(head, &[(b"plan", b"saved work needs a fix")]);
    let saved = fake::merge_commit(&mut world.fake, &world.fake_env.limits, head, base, tree, b"Saved resolution")
        .expect("saved merge contains its inputs");
    let branch = row(world, task).branch.clone();
    if merge_job {
        let index = world.jobs.iter().position(|job| job.run.raw() == child).expect("merge job assigned");
        let job = world.jobs.remove(index);
        world.job_push(CHANNEL, &job, &branch, saved, 1);
        world.jobs.insert(index, job);
    } else {
        let resolver = world.assigned.iter().find(|run| run.task == child).expect("resolver assigned").clone();
        world.run_push(&resolver, &branch, saved, 1);
    }
    status(world, saved, raw::Check::Passed);
    let reason = format!(
        "delivery refused at saved head {}",
        String::from_utf8(forge_top::commit_text(&translate::commit(saved)).to_vec()).expect("head text")
    );
    // This world runs no delivery checks: the worker scripts a failed terminal,
    // not a successful resolution whose pushed head merely has red CI.
    if merge_job {
        fail_merge_job(world, child, reason.as_bytes());
    } else {
        let resolver = world.assigned.iter().find(|run| run.task == child).expect("resolver assigned").clone();
        finish_run(world, &resolver, tasks::TaskResult::Failure { reason: reason.as_bytes().into() });
    }
    wait_held(world, task);
    let tasks::Phase::Held { source: Some(source), .. } = &live_task(world, task).phase else {
        panic!("failed delegate account")
    };
    let tasks::HoldSource::Account { words, .. } = source.as_ref() else { panic!("failure words") };
    assert!(contains(words, reason.as_bytes()), "{}", String::from_utf8_lossy(words));
    (child, saved)
}

fn fail_merge_job(world: &mut World, child: u64, reason: &[u8]) {
    // A job's failed attempts end in a hold, not a failed terminal; cancelling
    // the held job gives the change its failed-or-cancelled delegate release.
    for _ in 0..=world.env.limits.tasks.retries.permanent.retries {
        for _ in 0..STEPS {
            if !world.jobs.is_empty() {
                break;
            }
            world.tick();
        }
        let job = world.jobs.remove(0);
        assert_eq!(job.run.raw(), child);
        let event = world.protocol.answer_job(
            CHANNEL,
            child,
            job.attempt.raw(),
            host::JobEnding::Failed {
                failure: host::JobFailure::Undelivered(host::DeliveryOutcome::Refused),
                detail: reason.into(),
                work: host::Work { left: None, saved: None },
            },
        );
        world.send(event);
    }
    for _ in 0..STEPS {
        world.tick();
        if matches!(
            live_task(world, child).phase,
            tasks::Phase::Held { why: tasks::Hold::Failures(tasks::Class::Permanent), .. }
        ) {
            break;
        }
    }
    assert!(matches!(
        live_task(world, child).phase,
        tasks::Phase::Held { why: tasks::Hold::Failures(tasks::Class::Permanent), .. }
    ));
    world.renew_sign_in();
    world.send(engine::Event::Party(engine::PartyInput::Act {
        act: Box::new({
            let intent = jig_domain_people::PartyIntent::one(
                jig_domain_contract::requests::ApplicationScope::Project(1),
                jig_domain_contract::ops::Op::Cancel { task: child, reason: reason.into(), grace: None },
            );
            jig_domain_contract::ops::Act {
                by: jig_domain_contract::ops::Actor::Party {
                    reply: ReplyTo::new(Token::new(950)),
                    sign_in: world.signed_in.expect("owner signed in"),
                    key: [95; 16],
                },
                scope: intent.scope,
                ops: intent.ops,
                compound: intent.compound,
            }
        }),
        carrying: None,
        models: Box::new([]),
        kinds: Box::new([]),
    }));
}

fn fresh_resolution(world: &mut World, task: u64, old: u64, fresh: u64, base: u64, resolutions: usize) {
    for _ in 0..STEPS {
        if row(world, task).delegate.is_some() {
            break;
        }
        world.tick();
    }
    let (child, delegate) = row(world, task).delegate.expect("fresh resolution");
    assert_ne!(child, old);
    assert_eq!(delegate, Delegate::Resolve { base: translate::commit(base) });
    for _ in 0..STEPS {
        world.tick();
        if world.assigned.iter().any(|run| run.task == child) && world.store.pending.is_empty() {
            break;
        }
    }
    let resolver = world.assigned.iter().find(|run| run.task == child).expect("fresh resolution assigned");
    assert!(
        matches!(resolver.workspace.repositories[0].start, engine::ForgeStart::Merge { base: pinned, .. } if pinned == translate::commit(base))
    );
    let hex = forge_top::commit_text(&translate::commit(fresh));
    let pin = format!("Resolve the conflict from change head {}", String::from_utf8(hex.to_vec()).expect("head text"));
    assert!(
        resolver
            .sections
            .iter()
            .any(|section| matches!(&section.body, engine::BriefBody::Text(words) if contains(words, pin.as_bytes())))
    );
    world.restart_same();
    world.advance_ticks(100);
    assert_eq!(row(world, task).delegate, Some((child, delegate)));
    assert_eq!(row(world, task).resolution_tasks.len(), resolutions + 1);
}

fn checked_without_resolution(world: &mut World, task: u64, fresh: u64, made: u32, resolutions: usize) {
    for _ in 0..100 {
        world.tick();
        assert!(!matches!(row(world, task).change.state, State::Held { .. }));
    }
    assert_eq!(row(world, task).change.last_head, Some(translate::commit(fresh)));
    assert_eq!(row(world, task).resolution_tasks.len(), resolutions);
    assert_eq!(live_task(world, task).made, made + 1, "only the fresh gate is asked");
    assert!(
        matches!(row(world, task).delegate, Some((_, Delegate::Gate { head, .. })) if head == translate::commit(fresh))
    );
    let pull = row(world, task).pull.expect("landing pull");
    assert!(
        world.forge_reads.as_ref().expect("recorded reads").iter().any(|(_, read)| {
            matches!(read, skein_forge::api::Read::Checks { commit } if *commit == translate::commit(fresh))
                || matches!(read, skein_forge::api::Read::Pull { number, ci: true } if *number == pull)
        }),
        "H2 is checked before its fresh gate"
    );
}

#[test]
fn a_released_goal_landing_uses_fresh_facts_once_including_after_restart() {
    for (merge_job, restart, conflict) in
        [(false, false, false), (false, true, false), (false, true, true), (true, true, false)]
    {
        let (mut world, goal, branch) = goal_world(merge_job);
        let head = land_into_goal(&mut world, &goal, &branch, 93, b"plan");
        let base = fake::advance(&mut world.fake, &world.fake_env, b"org/repo", b"main", b"plan", b"main differs", 1)
            .expect("main conflicts");
        status(&mut world, base, raw::Check::Passed);
        let task = super::goal_closer::start_landing(&mut world, &goal);
        let goal = super::goal_closer::wake_goal(&mut world, goal.task, 104);
        let (old, saved) = fail_delegate(&mut world, task, merge_job, head, base);
        let fresh = land_into_goal(&mut world, &goal, &branch, 95, b"fix");
        assert_ne!(fresh, saved);
        assert_eq!(
            world.external(1, raw::Op::Read(raw::Read::Commits { before: fresh, after: saved })),
            raw::Answer::Commits { commits: Box::new([]) },
            "H2 contains H1"
        );
        status(&mut world, fresh, raw::Check::Passed);
        let base = if conflict {
            let tip = fake::advance(
                &mut world.fake,
                &world.fake_env,
                b"org/repo",
                b"main",
                b"fix",
                b"main conflicts again",
                1,
            )
            .expect("base advanced");
            status(&mut world, tip, raw::Check::Passed);
            tip
        } else {
            base
        };
        let revision = live_task(&world, task).revisions.hold;
        let made = live_task(&world, task).made;
        let resolutions = row(&world, task).resolution_tasks.len();
        world.forge_reads = Some(Vec::new());
        release(&mut world, task, revision);
        // The release can start a fresh branch read before the store settles.
        let drained = (0..STEPS).any(|_| {
            world.tick();
            row(&world, task).task_release.as_ref().is_some_and(|r| r.revision == revision)
                && world.store.pending.is_empty()
                && world.pending.is_empty()
                && world.events.is_empty()
        });
        assert_eq!(row(&world, task).task_release.as_ref().map(|r| r.revision), Some(revision));
        assert!(drained, "release replies settled before the cut");
        assert_ne!(
            row(&world, task).change.last_head,
            Some(translate::commit(fresh)),
            "cut precedes the fresh decision"
        );
        if restart {
            world.restart_same();
        }
        for _ in 0..STEPS {
            world.tick();
            assert!(
                !matches!(row(&world, task).change.state, State::Held { .. }),
                "no old refusal: {:?}",
                row(&world, task)
            );
            if row(&world, task).change.last_head == Some(translate::commit(fresh)) && world.store.pending.is_empty() {
                break;
            }
        }
        assert_eq!(row(&world, task).change.last_head, Some(translate::commit(fresh)));
        assert!(!matches!(live_task(&world, task).phase, tasks::Phase::Held { .. }));
        // Deliver the same release to the connector again, as after replay.
        let before = row(&world, task);
        world.send(engine::Event::Forge(Box::new(forge_top::Event::ReleaseChange {
            task,
            release: before.task_release.clone(),
        })));
        assert_eq!(row(&world, task), before);
        if conflict {
            fresh_resolution(&mut world, task, old, fresh, base, resolutions);
        } else {
            checked_without_resolution(&mut world, task, fresh, made, resolutions);
        }
        assert!(world.jobs.is_empty(), "no new merge job");
        assert!(ended(&world, old).is_some(), "failed delegate is durable");
        assert_eq!(branch_tip(&mut world, &branch), fresh);
        world.close();
    }
}
