//! A red's holding follows the verdict and the goal's ending (temper/docs/design/domain/finding-holdings.md, 11).
use super::*;
use forge_top::HoldingState;
use jig_domain_core::{CoreKey, CoreRecord, Key as Core, Record as Row};

#[test]
fn a_red_told_to_a_live_goal_is_heard_there_then_heard_by_the_triager() {
    let (mut world, triager, goal) = cleared_mode_red();
    let first_triager = world.assigned.iter().find(|run| run.task == triager).expect("first triager run").clone();
    let [red] = findings(&world).as_slice().try_into().expect("one red");
    assert_eq!(
        (red.kind, red.state, red.goal),
        (forge_top::FindingKind::Red, forge_top::FindingState::Routed, Some(goal.task))
    );
    assert_eq!(tier_runs::red_news(&world, goal.task).len(), 1);
    assert!(news(&world, goal.task).is_empty(), "the red news is the only filing news");
    assert!(task(&world, triager).connector_holdings.is_empty());
    let number = red.number;
    let subject = format!("finding 1/{number}");
    let first_entry = delivered(&world, goal.task, &subject, 1);

    // Park without taking the new holding on the old attempt. Both the page and
    // the fresh brief of the next goal run must offer this same generation.
    park_without_reading_more(&mut world, &goal);
    let goal = next_run(&mut world, &goal);
    assert!(goal.messages.iter().any(|word| word.number == first_entry && word.kind == tasks::MessageKind::Holding));
    let line = format!("{subject}: red, high, no area: Red after landing on main: tier slow");
    assert!(goal.sections.iter().any(|section| {
        section.kind == engine::BriefKind::Core(jig_domain_brief::Core::Holdings)
            && matches!(&section.body, engine::BriefBody::Text(text) if text.split(|&byte| byte == b'\n').any(|words| words == line.as_bytes()))
    }), "the fresh goal brief lists the routed red: {:?}", goal.sections);
    // Fence with no new inbox read: it is the brief, not the red news, that is taken.
    let (turn, last_taken) = committed_turn(&world, &goal);
    world.send(protocol::turn(
        Token::new(7),
        goal.task,
        goal.attempt,
        turn + 1,
        0,
        last_taken,
        b"I hold the landing red",
    ));
    world.until(Until::Ready);
    heard_by(&world, &goal);

    // The attempted repair lands without changing the failing test. The next
    // verdict decides its return, leaving an observable settled generation first.
    tiers::produce(&mut world, &goal, 95, b"file", b"attempted repair");
    park_without_reading_more(&mut world, &first_triager);
    finish_goal_with_landings(&mut world, &goal);
    let settled = findings(&world)[0].holding.as_ref().expect("ended goal keeps its generation");
    assert_eq!(
        (settled.holder, settled.generation, &settled.state, settled.due),
        (None, 1, &HoldingState::Settled, None)
    );
    assert!(task(&world, goal.task).connector_holdings.is_empty());
    assert!(task(&world, triager).connector_holdings.is_empty(), "still awaiting the landing verdict");

    filtered::judged(&mut world, 3);
    let rows = findings(&world);
    let [back] = rows.as_slice() else { panic!("the same red came back: {rows:?}") };
    assert_eq!((back.number, back.state, back.goal), (number, forge_top::FindingState::New, None));
    assert_eq!(
        tier(&world).record.failing,
        temper_engine_domain_forge_tiers::Failures::Tests(Box::new([b"suite.alpha".as_slice().into()]))
    );
    let next_entry = delivered(&world, triager, &subject, 2);
    assert_ne!(first_entry, next_entry);
    let triager = next_run(&mut world, &first_triager);
    assert!(triager.messages.iter().any(|word| word.number == next_entry && word.kind == tasks::MessageKind::Holding));
    world.scripted_read_inbox(&triager);
    heard_by(&world, &triager);
    world.close();
}

fn delivered(world: &World, holder: u64, subject: &str, generation: u64) -> u64 {
    let red = findings(world)[0];
    let kept = red.holding.as_ref().expect("finding keeps assignment's holding");
    assert_eq!((kept.holder, kept.generation, &kept.state), (Some(holder), generation, &HoldingState::Delivered));
    let [jig] = task(world, holder).connector_holdings.as_ref() else { panic!("one jig holding at task {holder}") };
    assert_eq!((jig.connector, jig.subject.as_ref(), jig.generation), (0, subject.as_bytes(), generation));
    jig.entry.expect("numbered entry")
}

fn committed_turn(world: &World, run: &engine::Assignment) -> (u32, Option<u64>) {
    let key = Key::Core(Core::Core(CoreKey::RunProof(run.task)));
    let Some(Record::Core(Row::Core(CoreRecord::RunProof(proof)))) = world.store.rows.get(&key) else {
        panic!("run proof for {}", run.task)
    };
    proof.turn.as_ref().map_or((0, None), |turn| (turn.turn, turn.read))
}

fn heard_by(world: &World, run: &engine::Assignment) {
    let (turn, _) = committed_turn(world, run);
    let key = Key::Core(Core::Core(CoreKey::Turn { task: run.task, attempt: run.attempt, turn }));
    let Some(Record::Core(Row::Core(CoreRecord::Turn(fence)))) = world.store.rows.get(&key) else {
        panic!("the fence committed")
    };
    let at = fence.at;
    let holding = findings(world)[0].holding.as_ref().expect("holding kept");
    assert_eq!(
        holding.state,
        HoldingState::Heard { attempt: u32::try_from(run.attempt).expect("bounded attempt"), at }
    );
    assert_eq!(holding.due, None);
}

fn park_without_reading_more(world: &mut World, run: &engine::Assignment) {
    let (turn, read) = committed_turn(world, run);
    park_after_turn(world, run, read, turn);
    world.until(Until::Ready);
}

fn next_run(world: &mut World, previous: &engine::Assignment) -> engine::Assignment {
    let newer = |run: &engine::Assignment| run.task == previous.task && run.attempt > previous.attempt;
    until(world, LANDING_TICKS, "the holding wakes the next run", |world| world.assigned.iter().any(newer));
    world.assigned.iter().find(|run| newer(run)).expect("the next assignment").clone()
}
