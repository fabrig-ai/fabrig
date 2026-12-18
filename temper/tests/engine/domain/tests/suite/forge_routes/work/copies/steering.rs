//! The accepted milestone of a chat and its goals, as the worlds that steer it (the fuzzy steering run) start them. The
//! chat's steering stories are the kit's (`temper/tests/engine/kit`).
pub(crate) use super::milestone::push_goal_work;
use super::{
    delegate::next_chat,
    milestone::{Offered, accept_milestone, act, offered_goals},
    *,
};
use temper_engine_domain_world::fixtures::task_amendment;

const GOALS: &[u8] =
    b"# Goals\n\n## a: Store layout\nBudget: 20\n\n## b: Store reader\nBudget: 20\n\n## c: Pages\nBudget: 20\n";
// All three independent goals and the chat can hold an assignment at once.
const SLOTS: u32 = 4;
// Main, the copy's three refs, two per live goal and room for a change.
const BRANCHES: u32 = 12;
// Three goal heads and room for the closer's checks on updated heads.
const STATUSES: u32 = 12;
const STEER: u8 = 188;
const DEPENDENCY_REASON: &[u8] = b"Follow the agreed order";

pub(crate) struct Story {
    pub(crate) world: World,
    chat: u64,
    pub(crate) milestone: u64,
    pub(crate) goals: [u64; 3],
}

impl Story {
    pub(crate) fn new() -> Self {
        let timing =
            StoryLimits { forge_branches: Some(BRANCHES), forge_statuses: Some(STATUSES), ..StoryLimits::default() };
        let Offered { mut world, call, .. } = offered_goals(GOALS, SLOTS, timing);
        let chat = call.task;
        let (milestone, goals) = accept_milestone(&mut world, call);
        let goals = goals.as_ref().try_into().expect("three goals started");
        Self { world, chat, milestone, goals }
    }

    pub(crate) fn steer(&mut self) -> engine::Assignment {
        let first = first_turn(&mut self.world, self.chat);
        wake_chat(&mut self.world, &first, STEER)
    }
}

fn wake_chat(world: &mut World, previous: &engine::Assignment, key: u8) -> engine::Assignment {
    let task = previous.task;
    act(world, key, Op::Message { task, words: b"Go on".as_slice().into(), kind: MessageKind::Words });
    next_chat(world, task, previous.attempt)
}

fn plan(chat: &engine::Assignment) -> String {
    let section = chat
        .sections
        .iter()
        .map(temper_engine_smith::section)
        .find(|section| section.title.as_ref() == b"Plan")
        .expect("Plan section");
    String::from_utf8(section.text.into_vec()).expect("Plan is text")
}

fn goal_line(goal: u64, milestone: u64) -> String {
    format!("delegate {goal} of {milestone}: ")
}

pub(crate) fn add_after(
    world: &mut World,
    chat: &engine::Assignment,
    milestone: u64,
    target: u64,
    after: u64,
    call: u64,
) {
    let brief = plan(chat);
    let prefix = goal_line(target, milestone);
    let revision: u64 = brief
        .lines()
        .find_map(|line| line.strip_prefix(&prefix))
        .and_then(|line| line.split_once(", spec revision "))
        .and_then(|(_, revision)| revision.split(',').next())
        .unwrap_or_else(|| panic!("expected goal {target}'s specification revision in Plan: {brief:?}"))
        .parse()
        .expect("numbered revision");
    let mut amendment = task_amendment(None, None, DEPENDENCY_REASON);
    amendment.dependencies = Some(Box::new([after]));
    let answer =
        world.scripted_call(chat, call, engine::Tool::Amend { keep_parameters: true, target, revision, amendment });
    assert!(
        matches!(answer, engine::CallAnswer::Amended { task, revision: next, .. } if task == target && next == revision + 1),
        "{answer:?}"
    );
}
