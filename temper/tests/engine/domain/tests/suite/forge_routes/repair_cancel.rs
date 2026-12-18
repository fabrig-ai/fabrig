//! A cancelled delegate's account and release (temper/docs/design/domain/forge/change/repairs.md).
use super::*;

const STEPS: u32 = 200;
const REASON: &[u8] = b"try a different approach";

fn change_row(world: &World, task: u64) -> forge_top::ChangeRow {
    world.store.change(task).expect("durable change")
}

fn change_task(world: &World, delegate: u64) -> u64 {
    let tasks::Party::Task(task) = live_task(world, delegate).requester else { panic!("change's delegate") };
    task
}

#[test]
fn a_released_failed_repair_receives_the_job_log_again_and_merges_nothing() {
    let (mut world, first, head) = super::change_tool::pull_request_ci_repair();
    let change = change_task(&world, first.task);
    super::change_tool::check_pull_repair_brief(&first);
    super::reviews::finish_review(&mut world, &first, tasks::TaskResult::Failure { reason: REASON.into() });
    for _ in 0..STEPS {
        world.tick();
        if matches!(live_task(&world, change).phase, tasks::Phase::Held { .. }) {
            break;
        }
    }
    assert!(matches!(live_task(&world, change).phase, tasks::Phase::Held { .. }), "failed repair holds its change");
    let revision = live_task(&world, change).revisions.hold;
    world.send(engine::Event::Party(engine::PartyInput::Act {
        act: Box::new({
            let intent = jig_domain_people::PartyIntent::one(
                jig_domain_contract::requests::ApplicationScope::Project(1),
                jig_domain_contract::ops::Op::Release { task: change, revision, again: None },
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
    for _ in 0..STEPS {
        world.tick();
        if world.assigned.len() == 4 {
            break;
        }
    }
    let replacement = world.assigned.get(3).expect("replacement repair assigned").clone();
    assert_ne!(replacement.task, first.task);
    super::change_tool::check_pull_repair_brief(&replacement);
    assert_eq!(ci_words(&first), ci_words(&replacement), "the same failed step and diagnostic");
    assert_eq!(change_row(&world, change).change.repairs, 2, "the replacement counts on from the failed repair");
    super::reviews::finish_review(&mut world, &replacement, tasks::TaskResult::Failure { reason: REASON.into() });
    world.advance_ticks(STEPS);
    assert!(matches!(live_task(&world, change).phase, tasks::Phase::Held { .. }), "replacement's failure holds again");
    assert_eq!(world.assigned.len(), 4, "exactly one replacement asked");
    assert_eq!(live_task(&world, change).made, 4, "change, producer and exactly two repairs");
    assert_eq!(world.fake.branch(b"org/repo", &change_row(&world, change).branch), Some(head), "no repair pushed");
    assert_eq!(world.merges, 0, "CI has not passed at this head");
    world.close();
}
