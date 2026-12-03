//! Prior builds' work tools at the root (temper/docs/design/domain/ways/roots.md, 3).
use super::work::use_tools::{assert_role_work, assigned, delegated, refused_tool, role, worker};
use super::{World, assigned_chat, engine, live_task, tasks, work};
use engine::{ChangeCall, RoleWork, StartCall, Tool};

const PROJECT: u32 = 1;
const CHAT_ACT: u8 = 150;
const GOAL_ACT: u8 = 151;
const GOAL_BUDGET: u64 = 190_000; // Fund the coordinator and its delegated work in the box profile.
const FIRST_CALL: u64 = 91;
const WORDS: &[u8] = b"Fix a typo in the docs";
const CHANGE: &[u8] = b"change";
const GOAL: &[u8] = b"goal";

fn change(recipe: Option<&[u8]>) -> Tool {
    Tool::Change {
        changes: Box::new([ChangeCall { recipe: recipe.map(Box::from), ..ChangeCall::words(WORDS.into(), None) }]),
    }
}

fn chat(world: &mut World) -> engine::Assignment {
    worker(world);
    assigned_chat(world, CHAT_ACT, world.chat(PROJECT, WORDS))
}

#[test]
fn a_template_chat_cannot_make_work_with_kept_tools() {
    for (setup, tool, expected) in [
        (
            work::world as fn() -> World,
            change(None),
            b"change: task 1 would be work, which starts in a way; Project 1 offers change, goal, milestone".as_slice(),
        ),
        (
            work::installed,
            Tool::Goal { work: RoleWork::default(), recipe: None, words: WORDS.into(), advisor: false, agree: true },
            b"goal: task 1 would be work, which starts in a way; Project 1 offers talk, give, grind, deliver, gather",
        ),
    ] {
        let mut world = setup();
        let chat = chat(&mut world);
        refused_tool(&mut world, &chat, FIRST_CALL, tool, expected);
        assert_eq!(world.call_errors.last().expect("tool refused").text.as_ref(), expected);
        world.oracle_settle();
    }
}

#[test]
fn a_roles_unnamed_change_starts_the_stock_default() {
    let mut world = work::world();
    worker(&mut world);
    let role = role(&mut world);
    let task = delegated(&mut world, &role, FIRST_CALL, change(None));
    assert_role_work(&world, role.task, task, CHANGE);
    world.oracle_settle();
}

fn coordinator() -> (World, engine::Assignment) {
    let mut world = work::world();
    worker(&mut world);
    let mut call = work::call(Some(GOAL));
    call.values.budget = Some(tasks::TemplateBudget::Amount(GOAL_BUDGET));
    let (task, _, _) = work::started(work::start(&mut world, GOAL_ACT, call), GOAL);
    let run = assigned(&mut world, task);
    (world, run)
}

#[test]
fn a_coordinators_kept_change_takes_the_held_recipe() {
    let (mut world, run) = coordinator();
    let task = delegated(&mut world, &run, FIRST_CALL, change(Some(CHANGE)));
    let change = live_task(&world, task);
    assert_eq!(change.requester, tasks::Party::Task(run.task));
    assert_eq!(change.work, run.task);
    assert_eq!(change.recipe.as_deref(), Some(CHANGE));
    world.oracle_settle();
}

#[test]
fn start_still_makes_an_advisor_as_a_leaf() {
    let (mut world, run) = coordinator();
    let call = StartCall { call: ChangeCall::words(WORDS.into(), None), advisor: Some(true), agree: None };
    let task = delegated(&mut world, &run, FIRST_CALL, Tool::Start { batch: Box::new([call]) });
    let advisor = live_task(&world, task);
    assert_eq!(advisor.requester, tasks::Party::Task(run.task));
    assert_eq!(advisor.recipe, None);
    assert_eq!(advisor.tracked, None);
    assert_eq!(advisor.authority.tools.0, jig_domain_core::ToolFamilies::JIG.read.0);
    assert!(advisor.authority.delegation.kinds.is_empty());
    world.oracle_settle();
}
