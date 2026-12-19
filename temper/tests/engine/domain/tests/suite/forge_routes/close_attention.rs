//! The goal part and change panel are live projections of the same close attempt.
use super::*;
use crate::root_routes::parts::{
    attention::{acknowledge, delivered_attention, read_attention, watch_attention},
    read_goal,
};
use jig_domain_core::documents::{Watched, Window};
use skein_lib::List;
use temper_client_protocol_wire::{CHANGE_PART, GOAL_PART, v1 as w};

const GOAL_WATCH: Token = Token::new(0x637);
const PANEL_WATCH: Token = Token::new(0x638);
const FAILURES: &[&str] = &[CLOSE_FAILURE, "test B::world rule_01"];
const OMITTED: u64 = 3; // More failures reported by the check, not dropped by the engine.

fn refused() -> w::Attention {
    let names = FAILURES.iter().map(|name| Box::from(name.as_bytes())).collect();
    w::Attention::CloseRepairing(Box::new(w::AttentionClose {
        refusal: Some(w::CloseFailures { names: List::from_boxed(names), more: OMITTED }),
    }))
}

fn preparing() -> w::Attention {
    w::Attention::CloseRepairing(Box::new(w::AttentionClose { refusal: None }))
}

fn watch_panel(world: &mut World, task: u64) {
    world.send(engine::Event::Party(engine::PartyInput::Watch {
        watcher: PANEL_WATCH,
        sign_in: world.signed_in.expect("owner"),
        subject: Watched::Application {
            scope: people::ApplicationScope::Project(1),
            connector: 1,
            subject: Token::new(task),
        },
        window: Window { rows: 1, after: None },
    }));
}

fn expect_panel(world: &mut World, expected: Option<change::Cause>) {
    for _ in 0..STEPS {
        if let Some(index) = world.panels.iter().position(|(watch, _)| *watch == PANEL_WATCH) {
            let (_, panel) = world.panels.remove(index);
            world.send(engine::Event::Party(engine::PartyInput::Delivered { watcher: PANEL_WATCH }));
            if panel.hold == expected {
                assert_eq!(panel.step, forge_top::PanelStep::Producing);
                return;
            }
        } else {
            world.tick();
        }
    }
    panic!("watched panel never redelivered with {expected:?}");
}

fn expect_attention(world: &mut World, goal: u64, expected: Option<&w::Attention>) {
    let mut last = None;
    for _ in 0..STEPS {
        if world.documents.iter().any(|(watch, _)| *watch == GOAL_WATCH) {
            let got = delivered_attention(world, GOAL_WATCH, GOAL_PART, goal);
            acknowledge(world, GOAL_WATCH);
            if got.as_ref() == expected {
                return;
            }
            last = Some(got);
        } else {
            world.tick();
        }
    }
    panic!(
        "watched goal never redelivered with {expected:?}; last delivery was {last:?}, cold read {:?}",
        read_attention(world, GOAL_PART, goal)
    );
}

#[test]
fn a_watched_close_refusal_prepares_until_the_replacement_job() {
    let (mut world, goal, closer, first, job, at) = goal_at_close();
    let branch = goal_branch::goal_branch(goal);
    watch_attention(&mut world, GOAL_WATCH, GOAL_PART, goal);
    watch_panel(&mut world, first);
    expect_attention(&mut world, goal, None);
    expect_panel(&mut world, None);

    let result = refusal_with(at.branch, Some((at.landing, CLOSE_COUNTS)), FAILURES, usize::try_from(OMITTED).unwrap());
    finish_with(&mut world, &job, &result);
    wait_held(&mut world, first, goal);
    let run = awakened(&mut world, goal);
    expect_attention(&mut world, goal, Some(&refused()));
    expect_panel(&mut world, Some(change::Cause::CloseRefused));
    assert!(matches!(live_task(&world, first).phase, tasks::Phase::Held { .. }), "the real task is held");

    let (work, producer) = make_change(&mut world, &run, 93, "Repair the refused close check");
    release(&mut world, &run, first, 94);
    expect_attention(&mut world, goal, Some(&preparing()));
    expect_panel(&mut world, None);
    let released = row(&world, first);
    assert!(matches!(released.change.state, change::State::Held { .. }), "the row keeps its held step");
    assert_eq!(released.change.released, Some(change::Cause::CloseRefused));
    assert!(world.jobs.is_empty(), "the repair still blocks admission");

    park_goal(&mut world, &run);
    land_close_repair(&mut world, &run, &branch, work, &producer, first);
    assert!(world.jobs.is_empty(), "the superseded change ended before the next job was assigned");
    expect_attention(&mut world, goal, Some(&preparing()));
    let (second, job) = replacement_close(&mut world, goal, closer, first, work);
    assert!(row(&world, second).close_at.is_some(), "the replacement has admitted its job");
    expect_attention(&mut world, goal, None);
    finish_replacement_close(&mut world, goal, &branch, closer, second, &job);
    world.close();
}

#[test]
fn a_confirmed_outside_move_expires_the_close_refusal_not_the_task_hold() {
    let RefusedClose { mut world, run, close, .. } =
        goal_with_refused_close(FAILURES, usize::try_from(OMITTED).unwrap(), Some(CLOSE_COUNTS));
    let branch = goal_branch::goal_branch(run.task);
    watch_panel(&mut world, close);
    expect_panel(&mut world, Some(change::Cause::CloseRefused));
    let revision = live_task(&world, close).revisions.hold;
    park_goal(&mut world, &run);
    fake::advance(&mut world.fake, &world.fake_env, b"org/repo", &branch, b"outside", b"moved", 2)
        .expect("outside movement");
    goal_branch::observe_goal_branch(&mut world, &branch);
    expect_panel(&mut world, None);
    assert_eq!(live_task(&world, close).revisions.hold, revision);
    assert!(matches!(live_task(&world, close).phase, tasks::Phase::Held { .. }));
    let saved = row(&world, close);
    assert!(matches!(saved.close_refresh, Some(forge_top::CloseRefresh::Preparing { .. })));
    let attention = read_goal(&mut world, run.task).attention;
    assert!(
        matches!(attention, Some(w::Attention::Held(ref held)) if held.task == run.task),
        "the goal's own drift hold takes precedence: {attention:?}"
    );
    let close_attention = read_attention(&mut world, CHANGE_PART, close);
    assert!(
        matches!(close_attention, Some(w::Attention::Held(ref held)) if held.task == close),
        "the close's own part keeps its task hold, not a repair: {close_attention:?}"
    );
    world.close();
}
