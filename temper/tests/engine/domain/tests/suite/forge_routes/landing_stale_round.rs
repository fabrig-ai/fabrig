//! Preparation crossing a stale-round boundary (temper/docs/design/domain/landing-prepare.md, 1.1–1.2, and temper/docs/design/domain/landing.md, 15).
use super::*;

use temper_protocol_worker_wire::v1::{self, Record as WorkerRecord};

const REPREPARE_TICKS: u32 = 600; // The root fixture's horizon for one prepare assignment.
const FINISH_TICKS: u32 = 2 * REPREPARE_TICKS;
const WAYS_FILE: &[u8] = b".temper/ways.toml";
const NEW_WAYS: &[u8] = b"offer = ['small']\n[defaults]\ncombine = { main = 'squash' }\n";
const SMALL_WAY: &[u8] = b"headline = 'Small'\nstart = 'start'\n[tasks.start]\nexecutor = 'person'\n";

fn prepare_request(job: &host::JobAssignment) -> serde_json::Value {
    let spec = v1::JobSpec::decode(&v1::CEILINGS, &mut skein_lib::Reader::new(&job.spec)).expect("prepare spec");
    serde_json::from_slice(&spec.request).expect("prepare request")
}

#[test]
fn a_stale_round_reprepares_using_the_new_home_combine() {
    let (mut world, change) = produced_turn_change(None);
    world.manual_prepare_jobs();
    let landing = super::restarts::await_prepare(&mut world);
    let first = prepare_request(&world.jobs[0]);
    fake::advance(&mut world.fake, &world.fake_env, b"org/repo", b"main", b".temper/ways/small.toml", SMALL_WAY, 2)
        .expect("publish the offered way");
    let base = fake::advance(&mut world.fake, &world.fake_env, b"org/repo", b"main", WAYS_FILE, NEW_WAYS, 2)
        .expect("main moves while prepare runs");
    world.send(engine::Event::Forge(Box::new(forge_top::Event::Hint {
        hint: api::Hint {
            repository: forge_world::REPO,
            change: api::Change::Branch(b"main".as_slice().into()),
            key: None,
        },
    })));
    let commit = translate::commit(base);
    for _ in 0..REPREPARE_TICKS {
        if world.root.project_temper_revision(1).is_some_and(|row| row.commit == Some(commit)) {
            break;
        }
        world.tick();
    }
    assert_eq!(world.root.project_temper_revision(1).and_then(|row| row.commit), Some(commit));
    super::restarts::answer_prepare(&mut world);
    let second_landing = super::restarts::await_prepare(&mut world);
    let second = prepare_request(&world.jobs[0]);
    assert_eq!(second_landing, landing);
    assert_eq!((first["combine"].as_str(), second["combine"].as_str()), (Some("merge"), Some("squash")));
    world.automatic_prepare_jobs();
    for _ in 0..FINISH_TICKS {
        world.tick();
        if ended(&world, landing) && ended(&world, change) {
            break;
        }
    }
    assert_fresh_landing(&world, landing, change, base);
}

#[test]
fn a_released_prepare_ending_on_a_stale_base_starts_a_fresh_round() {
    let (mut world, change) = produced_turn_change(None);
    world.manual_prepare_jobs();
    let mut child = None;
    for _ in 0..1200 {
        world.tick();
        if let Some(job) = world.jobs.pop() {
            let task = landing_rows(&world)[0].job.as_ref().expect("admitted prepare").step.task;
            child = Some(task);
            let event = world.protocol.answer_job(
                Token::new(7),
                job.run.raw(),
                job.attempt.raw(),
                host::JobEnding::Failed {
                    failure: host::JobFailure::Failed,
                    detail: b"prepare failed".as_slice().into(),
                    work: host::Work { left: None, saved: None },
                },
            );
            world.send(event);
        }
        if child.is_some_and(|child| matches!(task_row(&world, child).expect("child").phase, tasks::Phase::Held { .. }))
            && matches!(landing_rows(&world)[0].landing.phase, forge_top::LandingPhase::Held { .. })
        {
            break;
        }
    }
    let child = child.expect("prepare child");
    assert!(matches!(task_row(&world, child).expect("child").phase, tasks::Phase::Held { .. }));
    let landing = landing_rows(&world)[0].landing.task;
    assert!(matches!(landing_rows(&world)[0].landing.phase, forge_top::LandingPhase::Held { .. }));
    let base = fake::advance(&mut world.fake, &world.fake_env, b"org/repo", b"main", b"outside", b"new base", 2)
        .expect("main advances while prepare is held");
    let revision = task_row(&world, child).expect("held child").revisions.hold;
    world.send(engine::Event::Party(engine::PartyInput::Act {
        act: Box::new({
            let intent = jig_domain_people::PartyIntent::one(
                jig_domain_contract::requests::ApplicationScope::Project(1),
                jig_domain_contract::ops::Op::Release { task: child, revision, again: None },
            );
            jig_domain_contract::ops::Act {
                by: jig_domain_contract::ops::Actor::Party {
                    reply: ReplyTo::new(Token::new(94)),
                    sign_in: world.signed_in.expect("owner"),
                    key: [94; 16],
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
    world.automatic_prepare_jobs();
    for _ in 0..600 {
        world.tick();
        if ended(&world, child) {
            break;
        }
    }
    assert!(ended(&world, child), "retried prepare ends before its landing resumes");
    let revision = task_row(&world, landing).expect("held landing").revisions.hold;
    world.send(engine::Event::Party(engine::PartyInput::Act {
        act: Box::new({
            let intent = jig_domain_people::PartyIntent::one(
                jig_domain_contract::requests::ApplicationScope::Project(1),
                jig_domain_contract::ops::Op::Release { task: landing, revision, again: None },
            );
            jig_domain_contract::ops::Act {
                by: jig_domain_contract::ops::Actor::Party {
                    reply: ReplyTo::new(Token::new(95)),
                    sign_in: world.signed_in.expect("owner"),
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
    for _ in 0..1200 {
        world.tick();
        if ended(&world, landing) && ended(&world, change) {
            break;
        }
    }
    assert_fresh_landing(&world, landing, change, base);
}

fn assert_fresh_landing(world: &World, landing: u64, change: u64, base: u64) {
    let row = landing_rows(world).into_iter().find(|row| row.landing.task == landing).expect("landing");
    assert_eq!(row.landing.phase, forge_top::LandingPhase::Landed, "{row:?}");
    assert_eq!(row.landing.preparation, 2);
    assert_eq!(row.landing.stale_proofs, 1);
    assert_eq!(row.landing.members[0].base, Some(translate::commit(base)));
    assert!(ended(world, change));
    assert_eq!(
        world.writes.iter().filter(|write| matches!(write, api::Write::Dispatch { .. })).count(),
        1,
        "only the fresh round is proved"
    );
    let prepares = world
        .store
        .rows
        .values()
        .filter(|record| {
            matches!(record,
        Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(task) | tasks::Stored::Ended(task)))
        if task.requester == tasks::Party::Task(landing)
            && task.executor() == tasks::Executor::Job { kind: 1 })
        })
        .count();
    assert_eq!(prepares, 2, "one prepare child per round; retries keep their child");
}
