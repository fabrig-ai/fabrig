//! A started way and a finite Smith plan across both real roots.

use super::{Script, VecDeque, World, call, engine, tasks};
use temper_engine_domain_world::ends::{Bound, Expect};

fn planner() -> Script {
    Script {
        pace: None,
        cue: b"@goalplan".as_slice().into(),
        turns: Box::new([
            call(b"start", br#"{"words":"@report Complete the goal's first task","recipe":"child"}"#),
            call(b"wait", b"{}"),
            call(b"finish", br#"{"report":"The goal's first task is complete."}"#),
        ]),
    }
}

pub(super) fn config(seed: u64) -> engine::Config {
    let mut config = super::agreement::config(seed);
    let goal = config.core.defaults.charters.iter_mut().find(|charter| charter.number == 5).expect("goal charter");
    goal.policy.resume = true;
    goal.wake.results = tasks::ResultsWake::LastOrFailure;
    config
}

pub(super) const REPORT: &str = r#"
headline = "Report"
start = "report"
takes = ["words"]
[tasks.report]
executor = { agent = "goal" }
contract = "report"
"#;

fn start_goal() -> (World, u64) {
    let mut world = World::configured_limits(903, planner(), true, config, |limits| limits.fleet.slots = 1);
    let recipe = [
        REPORT,
        r#"
delegates = { child = {} }
[tasks.child]
executor = { agent = "goal" }
contract = "report"
"#,
    ]
    .concat();
    super::work_start::goal_recipe(&mut world, &recipe);
    world.work_start.entry = Some(super::work_start::work(b"goal", b"@goalplan Ship the goal", 150));
    world.scripts = VecDeque::from([
        planner(),
        Script {
            pace: None,
            cue: b"@report".as_slice().into(),
            turns: Box::new([call(b"finish", br#"{"report":"The child is complete."}"#)]),
        },
    ]);
    for _ in 0..super::STEPS {
        world.wait_tick();
        if let Some(task) = world.party.last_task {
            assert!(
                world.store.rows.contains_key(&engine::Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Live(task))))
            );
            return (world, task);
        }
    }
    panic!("the reporting way did not start");
}

#[test]
fn a_composed_smith_goal_is_started_planned_and_done() {
    let (mut world, goal) = start_goal();
    // The complete story takes 133 ticks / 133 ms; allow three times its work.
    world.ends.expect(goal, Expect::Ends, Bound { minutes: 1, steps: 400 }).expect("nonzero goal bound");
    world.run();
    let key = engine::Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Ended(goal)));
    assert!(matches!(world.store.rows.get(&key),
        Some(engine::Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Ended(row))))
        if matches!(row.phase, tasks::Phase::Ended(tasks::Ending::Done(_)))));
    assert_eq!(world.observed.assignments, 3, "planner, child, resumed planner");
    eprintln!("goal {goal}: {} ns, {} ticks", world.env.now.as_nanos(), world.iteration);
}

#[test]
fn a_composed_goal_past_its_step_bound_is_a_named_finding() {
    let (mut world, goal) = start_goal();
    world.ends.expect(goal, Expect::Ends, Bound { minutes: 1, steps: 1 }).expect("nonzero goal bound");
    let finding = world.try_run().expect_err("the live goal cannot end in one tick");
    assert!(finding.contains(&format!("engine task {goal}:")), "{finding}");
    assert!(finding.contains("within 1 minutes and 1 steps"), "{finding}");
    assert_eq!(world.try_run(), Err(finding), "the first finding is retained");
}
