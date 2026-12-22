//! A milestone's last landing and end survive a restart; its helpers serve the world's other modules.
use super::goal_landing::{ended, finish_goal, mine, row};
use super::*;
use temper_engine_domain_world::observed_run::ObservedRun;
const STEPS: u32 = 1000;

pub(super) fn ask(world: &mut World, key: u8, ask: jig_domain_people::PartyIntent) -> people::Outcome {
    world.send(engine::Event::Party(engine::PartyInput::Act {
        act: Box::new({
            let intent = ask;
            jig_domain_contract::ops::Act {
                by: jig_domain_contract::ops::Actor::Party {
                    reply: ReplyTo::new(Token::new(u64::from(key))),
                    sign_in: world.signed_in.expect("owner"),
                    key: [key; 16],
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
    world.until(Until::Ready);
    world
        .store
        .rows
        .values()
        .find_map(|record| match record {
            Record::Core(jig_domain_core::Record::People(people::Stored::Answer { key: request, outcome, .. }))
                if request.key == [key; 16] =>
            {
                Some(outcome.clone())
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("party request {key} answered: {:?}", world.web_replies))
}
const MILESTONE: &[u8] = b"milestone";
const WIDE_MILESTONE: &[u8] = b"branch-milestone";

pub(crate) fn milestone(world: &mut World, words: &[u8]) -> u64 {
    milestone_with_budget(world, 180, words, 400)
}

pub(super) fn milestone_with_budget(world: &mut World, key: u8, words: &[u8], budget: u64) -> u64 {
    start_milestone(world, key, words, budget, MILESTONE)
}

pub(crate) fn branch_milestone(world: &mut World, words: &[u8]) -> u64 {
    start_milestone(world, 180, words, 400, WIDE_MILESTONE)
}

fn start_milestone(world: &mut World, key: u8, words: &[u8], budget: u64, way: &[u8]) -> u64 {
    let mut call = work::call(Some(way));
    call.words = words.into();
    call.values.budget = Some(tasks::TemplateBudget::AsAllowed { cap: Some(budget) });
    call.values.priority = Some(1);
    let task = goal_branch::start_goal(world, key, call);
    world.until(Until::Ready);
    task
}

pub(super) fn stored(world: &World, task: u64) -> &forge_top::MilestoneRow {
    let Some(Record::Forge { row }) = world.store.rows.get(&Key::Forge(forge_top::Key::Milestone(task))) else {
        panic!("milestone {task} stored")
    };
    let forge_top::Stored::Milestone(row) = row.as_ref() else { panic!("milestone row") };
    row
}
pub(crate) fn conclude_with_goal(world: &mut World, milestone: u64, goal: &engine::Assignment) {
    ask(
        world,
        182,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Conclude { task: milestone },
        ),
    );
    finish_goal(world, goal);
}
fn goal(world: &mut World, milestone: u64, own_branch: bool) -> ObservedRun {
    goal_with_words(world, milestone, own_branch, b"Make a small fix on my branch")
}
pub(super) fn goal_with_words(world: &mut World, milestone: u64, own_branch: bool, words: &[u8]) -> ObservedRun {
    goal_with_budget(world, 181, milestone, own_branch, words, 300)
}
pub(crate) fn goal_with_budget(
    world: &mut World,
    key: u8,
    milestone: u64,
    own_branch: bool,
    words: &[u8],
    budget: u64,
) -> ObservedRun {
    goal_with_room(world, key, milestone, own_branch, words, budget, 10)
}

pub(super) fn goal_with_room(
    world: &mut World,
    key: u8,
    milestone: u64,
    own_branch: bool,
    words: &[u8],
    budget: u64,
    room: u32,
) -> ObservedRun {
    let mut call = gathered_goal(milestone, words, budget, Box::new([]));
    call.values.priority = Some(0);
    let task = temper_engine_domain_world::starting::task(
        world,
        key,
        call,
        if own_branch { WIDE_MILESTONE } else { MILESTONE },
    );
    world.until(Until::ForgeReplies);
    let run = world.assigned.iter().find(|run| run.task == task).expect("goal assigned").clone();
    let delegation = &live_task(world, task).authority.delegation;
    assert!(delegation.tasks >= room, "room for the story's children: expected {room}, got {delegation:?}");
    run
}

fn gathered_goal(milestone: u64, words: &[u8], budget: u64, after: Box<[u64]>) -> engine::StartWork {
    let mut call = work::call(None);
    call.into = Some(milestone);
    call.words = words.into();
    call.after = after;
    call.values.budget = Some(tasks::TemplateBudget::AsAllowed { cap: Some(budget) });
    call
}

pub(crate) fn world() -> World {
    world_with_tree(None)
}

fn world_with_tree(tree_tasks: Option<u32>) -> World {
    let world = World::configured_limits(
        true,
        true,
        true,
        STEPS,
        Gate::default(),
        None,
        goal_branch::with_goals(StoryLimits {
            slots: Some(2),
            tree_tasks,
            spec_bytes: Some(1024),
            delegation_depth: Some(5),
            ..StoryLimits::default()
        }),
    );
    let mut world = method(world);
    world.send(protocol::hello_slots(Token::new(7), 2, Box::new([])));
    world
}

pub(super) fn method(mut world: World) -> World {
    goal_branch::method_room(&mut world);
    let held = milestone_way(true);
    let direct = milestone_way(false);
    work::method_world(
        world,
        &[
            (
                b".temper/ways.toml",
                b"offer = ['milestone', 'branch-milestone']\n[defaults]\ngates = { base = [], held = [] }\n",
            ),
            (b".temper/ways/milestone.toml", direct.as_bytes()),
            (b".temper/ways/branch-milestone.toml", held.as_bytes()),
            goal_branch::COORDINATOR,
            goal_branch::BUILDER,
        ],
    )
}

fn milestone_way(held: bool) -> String {
    let holds = if held { "holds = ['branch']\nlands = 'whole'\ninto = 'base'\ngates = []" } else { "" };
    let into = if held { "parent" } else { "base" };
    format!(
        r#"
headline = "Milestone"
start = "milestone"
[tasks.milestone]
executor = "gathering"
gathers = "goal"
[tasks.goal]
executor = {{ agent = "coordinator" }}
contract = "report"
tracked = true
priority = 0
{holds}
delegates = {{ change = {{}} }}
[tasks.change]
executor = "change"
into = "{into}"
producer = "build"
gates = []
[tasks.build]
executor = {{ agent = "builder" }}
contract = "change"
"#
    )
}

fn land(world: &mut World, goal: &engine::Assignment, call: u64, landing: Option<&str>) -> u64 {
    let before = world.assigned.len();
    let input = match landing {
        Some(landing) => format!("{{\"words\":\"Small fix\",\"landing\":\"{landing}\"}}"),
        None => r#"{"words":"Small fix"}"#.into(),
    };
    let answer = mine(world, goal, call, input.as_bytes());
    let Some(engine::CallAnswer::Delegated(made)) = answer else {
        panic!(
            "change {call}: {answer:?}; errors={:?}; replies={:?}; goal={:?}",
            world.call_errors,
            world.answers,
            live_task(world, goal.task).phase
        )
    };
    let task = made[0].task;
    let producer = reviews::next_assignment(world, before);
    let base = goal_branch::branch_tip(world, &row(world, task).base);
    let head = early_start::push(world, &producer, base, format!("file-{call}").as_bytes());
    goal_landing::status(world, head, raw::Check::Passed);
    early_start::finish(world, &producer, b"Small fix");
    await_landed(world, task);
    task
}
fn await_landed(world: &mut World, task: u64) {
    for _ in 0..STEPS {
        world.tick();
        if ended(world, task).is_some() {
            break;
        }
    }
    assert!(
        matches!(row(world, task).change.state, temper_engine_domain_forge_change::State::Landed { .. }),
        "{:?}",
        row(world, task)
    );
    world.until(Until::Ready);
}
fn land_goal_branch(world: &mut World, milestone: u64, goal: &engine::Assignment) -> (u64, u64) {
    let branch = format!("temper/{milestone}/g{}", goal.task);
    let head = goal_branch::branch_tip(world, branch.as_bytes());
    let landing = super::goal_closer::start_landing(world, goal);
    let record = row(world, landing);
    goal_landing::pass_landing_ci(world, &record, translate::commit(head));
    await_landed(world, landing);
    super::goal_closer::wait_ended(world, goal.task);
    (landing, head)
}

#[test]
fn only_a_goals_default_branch_landings_replace_its_milestones_landing_across_restart() {
    // The rules of which landing counts are rows of the forge's landing log tests, and the Changes page's lists
    // are a kit story's: this keeps the milestone's landing, read as its page reads it, across a restart.
    let mut world = world_with_tree(Some(24));
    let milestone = branch_milestone(&mut world, b"Store shape\nThe way root names the work");
    let goal = goal(&mut world, milestone, true);
    land(&mut world, &goal, 101, Some("goal"));
    assert_eq!(super::milestone_branch::totals(&mut world, milestone).last_landing, None, "a held branch's landing");
    let (first, _) = land_goal_branch(&mut world, milestone, &goal);
    let temper_engine_domain_forge_change::State::Landed { since, .. } = row(&world, first).change.state else {
        panic!("landed")
    };
    let landing = forge_top::MilestoneLanding { at: since, goal: goal.task, change: first };
    assert_eq!(super::milestone_branch::totals(&mut world, milestone).last_landing, Some(landing.clone()));
    let keys = [
        Key::Forge(forge_top::Key::Milestone(milestone)),
        Key::Forge(forge_top::Key::ChangeCold(first)),
        Key::Forge(forge_top::Key::ChangeHot(first)),
        Key::Forge(forge_top::Key::ProjectFacts { project: 1 }),
    ];
    let rows = keys.each_ref().map(|key| world.store.rows.get(key).expect("coexisting restart rows").clone());
    restart(&mut world);
    world.until(Until::Ready);
    assert!(world.root.ready(), "the mixed-family startup walk completes");
    for (key, expected) in keys.iter().zip(&rows) {
        assert_eq!(world.store.rows.get(key), Some(expected), "restart keeps {key:?}");
    }
    world.sign_in();
    assert_eq!(super::milestone_branch::totals(&mut world, milestone).last_landing, Some(landing.clone()));
    let next = goal_with_budget(&mut world, 184, milestone, true, b"Second goal", 300);
    land(&mut world, &next, 102, Some("goal"));
    let (second, _) = land_goal_branch(&mut world, milestone, &next);
    let later = super::milestone_branch::totals(&mut world, milestone).last_landing.expect("later landing");
    assert!(later.at > landing.at);
    assert_eq!((later.goal, later.change), (next.task, second));
    world.signed_in = None;
    world.sign_in();
    conclude_with_goal(&mut world, milestone, &next);
    world.close();
}
fn restart(world: &mut World) {
    for _ in 0..STEPS {
        if world.pending.is_empty() && world.events.is_empty() && world.store.pending.is_empty() {
            break;
        }
        world.tick();
    }
    world.restart_same();
}
fn settled(world: &World, task: u64) {
    use jig_domain_core::{CoreKey, Key as CoreKeyKind, ProjectionKey};
    assert!(
        !world.store.rows.contains_key(&Key::Core(CoreKeyKind::Core(CoreKey::Projection(ProjectionKey::Goal(task))))),
        "milestone projection settled"
    );
}
#[test]
fn a_milestones_end_keeps_its_counts_and_spend_across_restart() {
    // Each outcome's counts and words are rows of the projection's tests; this keeps the ended milestone's page.
    let mut world = world();
    let milestone = milestone(&mut world, b"Store shape");
    let goal = goal(&mut world, milestone, false);
    assert!(matches!(
        ask(
            &mut world,
            182,
            jig_domain_people::PartyIntent::one(
                jig_domain_contract::requests::ApplicationScope::Project(1),
                jig_domain_contract::ops::Op::Conclude { task: milestone }
            )
        ),
        people::Outcome::Concluded { .. }
    ));
    assert!(super::milestone_branch::totals(&mut world, milestone).ended.is_none(), "concluded waits for its goal");
    finish_goal(&mut world, &goal);
    world.until(Until::Ready);
    let task = ended(&world, milestone).expect("milestone ended");
    let (ended_at, spent) = (task.ended_at, task.numbers.spent + task.numbers.spent_below);
    let totals = super::milestone_branch::totals(&mut world, milestone);
    assert_eq!(totals.ended, ended_at);
    assert_eq!((totals.done, totals.failed, totals.closed, totals.live), (1, 0, 0, 0));
    assert_eq!(totals.spent, spent);
    assert!(totals.spent > 0, "settled goal spend is retained");
    settled(&world, milestone);
    restart(&mut world);
    world.until(Until::Ready);
    world.sign_in();
    assert_eq!(super::milestone_branch::totals(&mut world, milestone), totals);
    settled(&world, milestone);
    world.close();
}
