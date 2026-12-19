//! Part asks join the nearest live goal even above the selected task row.

use super::*;
use crate::Limits;
use jig_domain_contract::{parts::LiveGoal, settings::Budgets};

const GOAL: u64 = FIRST;
const CHANGE: u64 = SECOND;
const HELD: u64 = 4;
const CLOSER: u64 = 5;
const INNER_GOAL: u64 = 6;
const TRACKED: u32 = 2;
const DEPTH: u32 = 3; // Milestone, goal, change, then its delegate.
const CLOSER_START: tasks::KeptStart = tasks::KeptStart { connector: 2, code: 1 };
const HELD_LABEL: u32 = 1;
const CHANGE_LABEL: u32 = 2;
const GOAL_HELD: Wall = Wall::from_nanos(10);
const WATCHER: Token = Token::new(14);
const BUDGET_HOLD: tasks::Hold = tasks::Hold::Budget;
const HELD_FACT: parts::TaskHold = parts::TaskHold { why: BUDGET_HOLD, since: Wall::EPOCH };
const LIVE_GOAL: LiveGoal = LiveGoal { task: GOAL, hold: None, closer: Some(CLOSER) };
const HELD_GOAL: LiveGoal =
    LiveGoal { hold: Some(parts::TaskHold { why: BUDGET_HOLD, since: GOAL_HELD }), ..LIVE_GOAL };

fn nested() -> (Engine, Env<Limits>) {
    // The change can be made while the closer is holding the goal's unused funding.
    let mut limits = limits();
    limits.tasks.depth = DEPTH;
    let (mut engine, env) = with_parent(GATHERING, Budgets::Off, limits, false);
    engine.core.tasks.set_kept_starts(Box::new([CLOSER_START]));
    let mut goal = new_row(&engine.core, GOAL, tasks::Funder::Task(PARENT), Some(TRACKED));
    goal.flags.ended_by =
        tasks::EndedBy::Closer(tasks::Closer { connector: CLOSER_START.connector, code: CLOSER_START.code });
    make(&mut engine, &env, PARENT, goal);
    park_goal(&mut engine, &env);
    send_task(&mut engine.core, &env.limits, tasks::Event::CloserBatch { task: GOAL, number: CLOSER });
    make_labelled(&mut engine, &env, GOAL, CHANGE, CHANGE_LABEL);
    make_labelled(&mut engine, &env, CHANGE, HELD, HELD_LABEL);
    send_task(&mut engine.core, &env.limits, tasks::Event::HoldTask { task: HELD, why: BUDGET_HOLD });
    (engine, env)
}

fn make(engine: &mut Engine, env: &Env<Limits>, parent: u64, row: tasks::New) {
    fixtures::make_batch(&mut engine.core, &env.limits, tasks::Party::Task(parent), Box::new([row]));
}

fn make_labelled(engine: &mut Engine, env: &Env<Limits>, parent: u64, number: u64, label: u32) {
    let mut row = new_row(&engine.core, number, tasks::Funder::Task(parent), None);
    row.label = label;
    make(engine, env, parent, row);
}

fn park_goal(engine: &mut Engine, env: &Env<Limits>) {
    const ATTEMPT: u64 = 1;
    const CLAIM_BUDGET: u64 = 1; // An agent must reserve a positive amount even when it spends nothing.
    let reasons = engine.core.tasks.run_context(GOAL).expect("goal to park").reasons;
    for event in [
        tasks::Event::Prepare { reply_to: ReplyTo::new(REPLY), task: GOAL },
        tasks::Event::Claim {
            sources: None,
            fresh: None,
            reply_to: ReplyTo::new(REPLY),
            task: GOAL,
            attempt: ATTEMPT,
            budget: CLAIM_BUDGET,
            session_end: None,
            resumed: false,
            account: None,
            writes: Box::new([]),
            reasons,
            offered: tasks::Reasons::ALL,
        },
        tasks::Event::Started { task: GOAL, attempt: ATTEMPT },
        tasks::Event::Activation {
            reads_project: false,
            reply_to: ReplyTo::new(REPLY),
            task: GOAL,
            attempt: ATTEMPT,
            end: tasks::End::Parked,
            saved: None,
            cause: tasks::Cause::Priced { cumulative: 0 },
            stopped: jig_domain_tasks::RunStop::empty(),
        },
    ] {
        send_task(&mut engine.core, &env.limits, event);
    }
}

fn query_label(engine: &Engine, label: u32, phase: documents::PhaseClass) -> documents::TaskQuery {
    documents::TaskQuery { requester: None, label: Some(label), phase: Some(phase), ..parent_query(engine) }
}

#[test]
fn parts_name_the_nearest_goal_for_each_live_descendant() {
    let (mut engine, env) = nested();
    let inner = new_row(&engine.core, INNER_GOAL, tasks::Funder::Task(CHANGE), Some(TRACKED));
    make(&mut engine, &env, CHANGE, inner);
    let change = query_label(&engine, CHANGE_LABEL, documents::PhaseClass::Working);
    let milestone = parent_query(&engine);
    let inner = Some(LiveGoal { task: INNER_GOAL, hold: None, closer: None });
    for (query, selected, goal, descendants) in [
        (
            milestone,
            PARENT,
            None,
            &[
                (GOAL, Some(LIVE_GOAL)),
                (CLOSER, Some(LIVE_GOAL)),
                (CHANGE, Some(LIVE_GOAL)),
                (HELD, Some(LIVE_GOAL)),
                (INNER_GOAL, inner),
            ][..],
        ),
        (change, CHANGE, Some(LIVE_GOAL), &[(HELD, Some(LIVE_GOAL)), (INNER_GOAL, inner)][..]),
    ] {
        let (_, ask) = ask(request(&mut engine, &env, Read::Tasks { query, live: None, ended: None }));
        let facts = row_facts(&ask);
        assert_eq!((facts.task, facts.live_goal), (selected, goal));
        let mut joined = List::with_capacity(facts.descendants.len());
        for row in &facts.descendants {
            joined.push((row.task, row.live_goal)).unwrap();
        }
        assert_eq!(joined.as_slice(), descendants);
    }
}

#[test]
fn an_ended_nearest_goal_does_not_expose_an_outer_goal() {
    let (mut engine, env) = fixture(AGENT, &[Some(TRACKED)]);
    let ended = cancel(&mut engine, &env, FIRST, GOAL_HELD);
    let facts = super::super::facts::task(&engine.core, &env.limits, &ended);
    assert_eq!((facts.goal, facts.live_goal), (Some(FIRST), None));
}

#[test]
fn part_facts_do_not_join_a_goal_from_another_project() {
    let (engine, env) = fixture(AGENT, &[]);
    let mut line = live_line(&engine, &env, PARENT);
    // Even a line that names a live tracked task cannot join it from another project.
    line.project = OTHER_PROJECT;
    let facts = super::super::facts::from_line(&engine.core, &env.limits, &line);
    assert_eq!((facts.goal, facts.live_goal), (Some(PARENT), None));
}

fn step_task(engine: &mut Engine, env: &Env<Limits>, event: tasks::Event) -> Queue<Request> {
    let mut out = Queue::uncapped();
    test_access::step_core(engine, env, test_access::CoreEvent::Tasks(event), &mut out);
    // Projection writes go out before the finishing pass that remakes watches.
    engine::finish(engine, env, &mut out);
    engine::finish(engine, env, &mut out);
    out
}

fn refreshed(out: &Queue<Request>) -> Option<(jig_domain_contract::Connector, &PartsAsk)> {
    for request in out {
        if let Request::Ask(connector, Ask::Parts(parts::Ask::Lines(ask))) = request {
            return Some((*connector, ask));
        }
    }
    None
}

#[test]
fn a_goal_hold_and_release_refresh_a_held_descendants_part() {
    let (mut engine, env) = watched_descendant();
    let held = engine.core.tasks.task(HELD).unwrap();
    let (phase, revision) = (held.phase.clone(), held.revisions.hold);
    let env = Env { wall: GOAL_HELD, ..env };
    for (event, expected) in [
        (tasks::Event::HoldTask { task: GOAL, why: BUDGET_HOLD }, HELD_GOAL),
        (
            tasks::Event::Release {
                reply_to: ReplyTo::new(REPLY),
                by: tasks::Party::Task(PARENT),
                operation: tasks::Release { task: GOAL, revision: None, again: None, message: None },
            },
            LIVE_GOAL,
        ),
    ] {
        let out = step_task(&mut engine, &env, event);
        let Some((connector, ask)) = refreshed(&out) else { panic!("a new parts ask for {expected:?}") };
        let facts = row_facts(ask);
        assert_eq!((facts.task, facts.hold, facts.live_goal), (HELD, Some(HELD_FACT), Some(expected)));
        let row = engine.core.tasks.task(HELD).unwrap();
        assert_eq!((&row.phase, row.revisions.hold), (&phase, revision));
        deliver_part(&mut engine, &env, WATCHER, connector, ask.token);
    }
}

fn watched_descendant() -> (Engine, Env<Limits>) {
    let (mut engine, env) = nested();
    let query = query_label(&engine, HELD_LABEL, documents::PhaseClass::Held);
    let (connector, first) = watch_query(&mut engine, &env, query, WATCHER);
    deliver_part(&mut engine, &env, WATCHER, connector, first.token);
    (engine, env)
}

#[test]
fn a_closer_ending_refreshes_the_descendants_watched_part() {
    let (mut engine, env) = watched_descendant();
    let out = step_task(
        &mut engine,
        &env,
        tasks::Event::Cancel {
            reply_to: ReplyTo::new(REPLY),
            by: tasks::Party::Task(GOAL),
            operation: tasks::Cancel { task: CLOSER, reason: Box::new([]), grace: None, message: None },
        },
    );
    let (_, ask) = refreshed(&out).expect("a new parts ask when the goal's closer ends");
    let facts = row_facts(ask);
    assert_eq!((facts.task, facts.live_goal), (HELD, Some(LiveGoal { closer: None, ..LIVE_GOAL })));
}

#[test]
fn reprioritizing_a_goal_does_not_refresh_its_descendants_part() {
    const PRIORITY: u32 = 3;
    const AMENDMENT_WORD: u64 = 1;
    let (mut engine, env) = watched_descendant();
    let out = step_task(
        &mut engine,
        &env,
        tasks::Event::Amend {
            reply_to: ReplyTo::new(REPLY),
            by: tasks::Party::Task(PARENT),
            operation: tasks::Amend {
                task: GOAL,
                message: AMENDMENT_WORD,
                stop_run: false,
                funder: None,
                amendment: Box::new(tasks::Amendment {
                    wake_mark: None,
                    cadence: None,
                    tracked: Some(tasks::Tracking::Tracked { priority: PRIORITY }),
                    addressed: None,
                    instructions: None,
                    release: None,
                    spec: None,
                    wake: None,
                    dependencies: None,
                    authority: None,
                    llm: None,
                    reason: Box::new([]),
                    name: None,
                }),
            },
            places: Box::new([]),
            reads_project: false,
        },
    );
    assert_eq!((engine.core.tasks.task(GOAL).unwrap().tracked, refreshed(&out).is_some()), (Some(PRIORITY), false));
}
