//! A direct landing made below its goal and refused for what the goal holds is held at once
//! (temper/docs/design/domain/landing-forming.md, 3, *Refused below its goal*).
use super::direct_change;
use super::direct_turn::{await_landing_end, candidate, hello, land_job, landing, move_train, ready_change};
use super::goal_branch::branch_tip;
use super::goal_landing::{mine, row};
use super::milestones::{ask, branch_milestone, goal_with_budget, goal_with_room, method};
use super::*;
use jig_domain_contract::settings::Budgets;
use temper_engine_domain_forge_change::{State, Way};

const BATCH: u16 = 2;
const STEPS: u32 = 1000;
const CHANGE: &[u8] = br#"{"words":"Add a file","landing":"goal"}"#;

/// A milestone's world whose landing rule asks no pull request, so a goal's changes land directly.
fn world() -> World {
    let mut world = World::configured_limits(
        true,
        true,
        true,
        1200,
        Gate::default(),
        None,
        goal_branch::with_goals(StoryLimits {
            slots: Some(3),
            spec_bytes: Some(1024),
            delegation_depth: Some(5),
            turn: true,
            land_job: true,
            goal_report_words: Some(512),
            result_bytes: Some(512),
            person_executor: true,
            merge_kind: true,
            merge_authority: true,
            batch: Some(BATCH),
            forge_branches: Some(8),
            forge_commits: Some(48),
            ..StoryLimits::default()
        }),
    )
    .with_landing_deployment(Box::new([]));
    let file = format!("{}batch = {BATCH}\n", direct_change::file(Way::Turn, false, false));
    world.configure_home_landing_file(1, file.as_bytes());
    let mut world = method(world);
    let event = hello(&world);
    world.send(event);
    world.root.hold_landings(true);
    world
}

/// The goal's task room is spent by its one change: its landing's make is refused `Tree`.
fn refused_below_goal() -> (World, engine::Assignment, u64) {
    let mut world = world();
    let milestone = branch_milestone(&mut world, b"Store shape");
    let goal = goal_with_room(&mut world, 181, milestone, true, b"Make a small fix on my branch", 300, 2);
    let change = ready_change(&mut world, &goal, 94, CHANGE, b"first");
    assert_ne!(row(&world, change).base.as_ref(), b"main", "the change lands below its goal");
    set_room(&mut world, 76, goal.task, 2);
    world.release_landings();
    world.until(Until::Ready);
    (world, goal, change)
}

/// Amend the goal's own authority, as its requester may.
fn amend_authority(world: &mut World, key: u8, goal: u64, edit: impl FnOnce(&mut people::Authority)) {
    let live = live_task(world, goal);
    let mut authority = jig_domain_core::authority_to_people(&jig_domain_core::tasks_authority(&live.authority))
        .expect("a person's grant");
    edit(&mut authority);
    let amendment = people::Amendment {
        cadence: None,
        name: None,
        tracked: None,
        addressed: None,
        instructions: None,
        spec: None,
        wake: None,
        dependencies: None,
        authority: Some(authority),
        llm: None,
        reason: b"Set the goal's terms".as_slice().into(),
    };
    let reply = ask(
        world,
        key,
        people::PartyIntent::one(
            people::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Amend {
                task: goal,
                revision: live.revisions.spec,
                change: jig_domain_contract::ops::Amending::People { amendment: Box::new(amendment), release: None },
            },
        ),
    );
    assert_eq!(reply, people::Outcome::Amended { task: goal, released: false });
}

fn set_room(world: &mut World, key: u8, goal: u64, room: u32) {
    amend_authority(world, key, goal, |authority| authority.delegation.tasks = room);
    assert_eq!(live_task(world, goal).authority.delegation.tasks, room);
}

#[test]
fn a_landing_refused_for_its_goals_task_room_holds_its_members_at_once() {
    let (mut world, goal, change) = refused_below_goal();
    let made = world.root.deployment().tasks;
    let state = row(&world, change).change.state;
    let State::Held { hold, .. } = state else { panic!("the member is held at once: {state:?}") };
    let branch = row(&world, change).base;
    let words =
        format!("landing {made} into {} not formed: its goal refused its make: Tree", String::from_utf8_lossy(&branch));
    assert_eq!(hold.words.as_ref(), words.as_bytes());
    assert!(matches!(live_task(&world, change).phase, tasks::Phase::Held { .. }));
    let tasks::Escalation::Waiting { holder, revision, .. } = live_task(&world, change).escalation else {
        panic!("the hold escalates: {:?}", live_task(&world, change).escalation)
    };
    assert_eq!(holder, tasks::EscalationHolder::Task(goal.task));
    assert_eq!(revision, live_task(&world, change).revisions.hold);

    let mut refused = Vec::new();
    while let Some(fact) = world.root.pop_fact() {
        if let engine::Fact::LandingRefused { task, why, changes, .. } = fact {
            refused.push((task, why, changes));
        }
    }
    assert_eq!(refused.len(), 1, "the refusal is still logged once");
    assert_eq!(refused[0].1.as_ref(), b"Tree");
    assert_eq!(refused[0].2.as_ref(), [change]);

    // No second make is asked a queue window later, nor the step figure after it.
    world.jump(world.env.limits.forge.queue_window);
    world.jump(world.env.limits.forge.queue_window);
    assert!(matches!(row(&world, change).change.state, State::Held { .. }), "still held, not retried");
    let changed = row(&world, change);
    assert_eq!(
        world.root.forge().forming_refusal(changed.repository, &changed.base),
        None,
        "with no member waiting the refusal is erased"
    );

    // Widened, the goal's release lets the member form its train again, and it lands.
    set_room(&mut world, 78, goal.task, 3);
    let revision = live_task(&world, change).revisions.hold;
    let released = ask(
        &mut world,
        77,
        people::PartyIntent::one(
            people::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Release { task: change, revision, again: None },
        ),
    );
    assert_eq!(released, people::Outcome::Released { task: change });
    for _ in 0..STEPS {
        if !matches!(row(&world, change).change.state, State::Held { .. }) {
            break;
        }
        world.tick();
    }
    let before = branch_tip(&mut world, &branch);
    let (job, _, task) = land_job(&mut world);
    assert!(landing(&world, task).direct);
    assert_eq!(live_task(&world, task).requester, tasks::Party::Task(goal.task));
    let commit = candidate(&world, task);
    move_train(&mut world, &job, &branch, commit);
    prepared_landing::landed(&mut world, change);
    assert_ne!(branch_tip(&mut world, &branch), before);
    await_landing_end(&mut world, task);
    world.close();
}

#[test]
fn a_landing_refused_for_what_its_goal_does_not_hold_keeps_its_retry_below_the_goal() {
    let mut world = world();
    let milestone = branch_milestone(&mut world, b"Store shape");
    let goal = goal_with_room(&mut world, 181, milestone, true, b"Make a small fix on my branch", 300, 2);
    let change = ready_change(&mut world, &goal, 94, CHANGE, b"first");
    // The goal's delegates fill its slots: a refusal (`Delegates`) that its widening does not free.
    for call in 95..98 {
        let answer = mine(&mut world, &goal, call, CHANGE);
        assert!(matches!(answer, Some(engine::CallAnswer::Delegated(_))), "{answer:?}");
    }
    world.release_landings();
    world.until(Until::Ready);
    let waiting = row(&world, change);
    assert!(matches!(waiting.change.state, State::Ready { .. }), "no hold: {:?}", waiting.change.state);
    let (refusal, _) = world.root.forge().forming_refusal(waiting.repository, &waiting.base).expect("a stored refusal");
    let temper_engine_domain_forge::FormingRefusal::Jig { why, retry, .. } = &refusal.cause else {
        panic!("jig refused the make: {refusal:?}")
    };
    assert_eq!(why.as_ref(), b"Delegates");
    let first = *retry;
    world.advance_to(Time::from_nanos(first.as_nanos()));
    world.advance_ticks(20);
    assert!(matches!(row(&world, change).change.state, State::Ready { .. }), "still waiting for its retry");
    let again =
        world.root.forge().forming_refusal(waiting.repository, &waiting.base).expect("refused again").0.cause.clone();
    let temper_engine_domain_forge::FormingRefusal::Jig { retry, .. } = again else { panic!("jig refused again") };
    assert!(retry > first, "the make was asked again at its retry");
}

#[test]
fn a_landing_refused_for_its_goals_funding_holds_its_members_at_once() {
    let mut world = world();
    set_budgets(&mut world, 179, Budgets::On);
    let milestone = branch_milestone(&mut world, b"Store shape");
    // A goal with nothing left after its change cannot fund its landing.
    let goal = goal_with_budget(&mut world, 181, milestone, true, b"Make a small fix on my branch", 40);
    let change = ready_change(&mut world, &goal, 94, CHANGE, b"first");
    let numbers = live_task(&world, goal.task).numbers;
    amend_authority(&mut world, 76, goal.task, |authority| {
        authority.spend = numbers.spent + numbers.spent_below + numbers.reserved;
    });
    world.release_landings();
    world.until(Until::Ready);
    let held = row(&world, change);
    let State::Held { hold, .. } = held.change.state else { panic!("held at once: {:?}", held.change.state) };
    let words = format!(
        "landing {} into {} not formed: its goal refused its make: Funding",
        world.root.deployment().tasks,
        String::from_utf8_lossy(&held.base)
    );
    assert_eq!(hold.words.as_ref(), words.as_bytes());
}
