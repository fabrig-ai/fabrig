//! Widening funds a closer without moving its tree (jig/docs/design/domain/authority-budgets.md, 1).
use super::goal_branch::{branch_tip, stock_defaults};
use super::goal_closer::{close_job, result_words, wait_ended, wait_landing};
use super::goal_closes::{awakened_by, closer_of, finish_close, goal_world_with_authority, park_goal, repair_landing};
use super::goal_landing::{ended, row};
use super::*;
use jig_domain_contract::ops::{Act, Actor, Amending, MessageKind, Op};
use jig_domain_core as core;
use temper_engine_domain_forge_change as change;

const GOAL_WAY: u32 = 4; // Stock goal with its own branch and a closer.
const AMEND_KEY: u8 = 97;
const MESSAGE_KEY: u8 = 98;
const RECORD_CALL: u64 = 99;
const WAKE_WORDS: &[u8] = b"Please continue closing.";
const STEPS: u32 = 1000;

fn owner_act(world: &mut World, project: u32, key: u8, op: Op) -> people::Reply {
    let reply = world.web_replies.len();
    world.send(engine::Event::Party(engine::PartyInput::Act {
        act: Box::new(Act::one(
            Actor::Party {
                reply: ReplyTo::new(Token::new(u64::from(key))),
                sign_in: world.signed_in.expect("owner signed in"),
                key: [key; 16],
            },
            people::ApplicationScope::Project(project),
            op,
        )),
        carrying: None,
        models: Box::new([]),
        kinds: Box::new([]),
    }));
    world.until(Until::Ready);
    world.web_replies.get(reply).expect("owner act answered").clone()
}

fn ledger(world: &World, funder: tasks::Funder) -> Option<tasks::FundingRecord> {
    let Some(Record::Core(core::Record::Tasks(tasks::Stored::Ledger(row)))) =
        world.store.rows.get(&Key::Core(core::Key::Tasks(tasks::Key::Ledger(funder))))
    else {
        return None;
    };
    Some(*row)
}

fn renew(world: &mut World, project: u32, first: u64) -> u64 {
    let budget =
        ledger(world, tasks::Funder::Period { project, period: first }).expect("opening period").numbers.budget;
    let period = first + 1;
    // Open the next period without advancing past the in-flight job's deadline.
    world.send(engine::Event::Party(engine::PartyInput::Period { project, period, budget, next: None }));
    world.until(Until::Ready);
    ledger(world, tasks::Funder::Period { project, period }).expect("renewed period");
    period
}

fn raise(world: &mut World, closer: u64, mut authority: people::Authority) {
    let row = live_task(world, closer);
    let (project, revision) = (row.project, row.revisions.spec);
    authority.spend = row.numbers.budget + stock_defaults().rules.minimum_run_spend;
    authority.delegation.depth = row.authority.delegation.depth;
    authority.delegation.tasks = row.authority.delegation.tasks;
    let reply = owner_act(
        world,
        project,
        AMEND_KEY,
        Op::Amend {
            task: closer,
            revision,
            change: Amending::People {
                amendment: Box::new(people::Amendment {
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
                    reason: b"Fund the next closing step".as_slice().into(),
                }),
                release: None,
            },
        },
    );
    assert_eq!(reply, people::Reply::Outcome(people::Outcome::Amended { task: closer, released: false }));
}

fn wake_and_park(world: &mut World, project: u32, goal: u64) {
    let reply = owner_act(
        world,
        project,
        MESSAGE_KEY,
        Op::Message { task: goal, words: WAKE_WORDS.into(), kind: MessageKind::Words },
    );
    let people::Reply::Outcome(people::Outcome::Said { task, message }) = reply else { panic!("{reply:?}") };
    assert_eq!(task, goal);
    let run = awakened_by(world, goal, tasks::Reasons::WORDS);
    assert!(run.messages.iter().any(|word| word.number == message && word.words.as_ref() == WAKE_WORDS));
    assert_eq!(
        world.scripted_call(&run, RECORD_CALL, engine::Tool::MarkRead { messages: Box::new([message]) }),
        engine::CallAnswer::WordsRecorded { recorded: Box::new([message]), unknown: Box::new([]) }
    );
    park_goal(world, &run);
    assert_eq!(live_task(world, goal).phase, tasks::Phase::Active(tasks::Active::Idle));
}

#[derive(Clone, Copy)]
enum Cut {
    SamePeriod,
    LaterPeriod,
    Restart,
}

fn land_with_raised_funds(cut: Cut) {
    let minimum = stock_defaults().rules.minimum_run_spend;
    // Close and landing each need room for a change and its delegate.
    let (mut world, goal, branch, authority) =
        goal_world_with_authority(GOAL_WAY, true, engine::LANDING_ATTEMPTS, Some(8 * minimum), None);
    park_goal(&mut world, &goal);
    // Use the parked goal's linked closer, not a manually delegated procedure.
    let closer = closer_of(&mut world, goal.task);
    assert_eq!(live_task(&world, closer).funder, tasks::Funder::Task(goal.task));
    let mut job = close_job(&mut world);
    let tasks::Party::Task(close) = live_task(&world, job.run.raw()).requester else { panic!("close change") };
    assert_eq!(live_task(&world, close).requester, tasks::Party::Task(closer));
    let tasks::Funder::Pool { project, person, period: first } = live_task(&world, goal.task).funder else {
        panic!("the person started their goal")
    };
    let period = match cut {
        Cut::LaterPeriod => renew(&mut world, project, first),
        Cut::SamePeriod | Cut::Restart => first,
    };
    let pool = tasks::Funder::Pool { project, person, period };
    let (reserved_before, spent_below_before) =
        ledger(&world, pool).map_or((0, 0), |row| (row.numbers.reserved, row.numbers.spent_below));
    raise(&mut world, closer, authority);
    assert_eq!(live_task(&world, closer).funder, pool);
    let raised = live_task(&world, closer).numbers;
    wake_and_park(&mut world, project, goal.task);
    assert_eq!(live_task(&world, closer).numbers, raised, "the goal run took none of the closer's funds");
    if matches!(cut, Cut::Restart) {
        for _ in 0..STEPS {
            if temper_engine_domain_world::tier_runs::restart_cut(&world) {
                break;
            }
            world.tick();
        }
        world.jobs.push(job); // Reconnect with the still-hosted close job.
        world.restart_same();
        world.until(Until::Ready);
        job = close_job(&mut world);
        assert_eq!(live_task(&world, closer).funder, pool);
    }

    finish_close(&mut world, close, &branch, &job);
    wait_ended(&mut world, close);
    assert!(matches!(row(&world, close).change.state, change::State::Landed { .. } | change::State::Cleared { .. }));
    let landing = wait_landing(&mut world, closer);
    // A paid repair makes the pool posting observable; the scripted close job itself is free.
    let (_, repair) = repair_landing(&mut world, &branch, landing, raw::Check::Passed);
    wait_ended(&mut world, closer);
    let closer_numbers = ended(&world, closer).expect("ended closer").numbers;
    let closer_spend = closer_numbers.spent + closer_numbers.spent_below;
    let repair_spend = ended(&world, repair).expect("ended repair").numbers.spent;
    assert!(repair_spend > 0);
    assert_eq!(closer_spend, repair_spend);
    let settled = ledger(&world, pool).expect("owner pool").numbers;
    assert_eq!(settled.reserved, reserved_before, "the closer released its reservation");
    assert_eq!(settled.spent_below - spent_below_before, closer_spend);
    wait_ended(&mut world, goal.task);
    let (change::State::Landed { merge, .. } | change::State::Cleared { merge }) = row(&world, landing).change.state
    else {
        panic!("landing did not land: {:?}", row(&world, landing).change.state);
    };
    assert_eq!(translate::commit(branch_tip(&mut world, b"main")), merge);
    assert_eq!(result_words(&world, goal.task), result_words(&world, closer));
    let goal = ended(&world, goal.task).expect("ended goal");
    assert_eq!((goal.numbers.reserved, closer_numbers.reserved), (0, 0));
    let after = ledger(&world, pool).expect("owner pool").numbers;
    let (goal_budget, goal_spend) = if goal.funder == pool {
        // In the same period the goal also releases its own reservation to this pool.
        (goal.numbers.budget, goal.numbers.spent + goal.numbers.spent_below)
    } else {
        (0, 0)
    };
    assert_eq!(after.reserved + goal_budget, reserved_before);
    assert_eq!(after.spent_below - spent_below_before, goal_spend + closer_spend);
    world.close();
}

#[test]
fn a_raised_closer_lands_in_the_same_period() {
    land_with_raised_funds(Cut::SamePeriod);
}

#[test]
fn a_raised_closer_lands_after_the_period_renews() {
    land_with_raised_funds(Cut::LaterPeriod);
}

#[test]
fn a_raised_closer_lands_after_restart() {
    land_with_raised_funds(Cut::Restart);
}
