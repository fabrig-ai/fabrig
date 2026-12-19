use super::{Refusal, moving, tasks};
use crate::Decision;
use temper_engine_step_kit::goal_hold;

const PERSON: u64 = 1; // The requester of the step kit's goal.

fn refusal(person: u64, row: &tasks::RunContext) -> Option<Box<[u8]>> {
    let (mut domain, env) = crate::tests::resume_fixture::root();
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    let Err(refusal) = moving(&mut domain, &env, &mut decision, person, row) else { return None };
    let Refusal::Words(words) = refusal else { panic!("a refusal in words") };
    Some(words)
}

#[test]
fn only_a_works_requester_moves_its_root_task_and_only_while_it_has_a_way() {
    let goal = goal_hold::holder(Box::new([]));
    let by_task = tasks::RunContext { requester: tasks::Party::Task(goal_hold::HOLDER + 1), ..goal.clone() };
    let inside = tasks::RunContext { work_root: Some(goal_hold::HOLDER + 1), ..goal.clone() };
    let wayless = tasks::RunContext { recipes: None, ..goal.clone() };
    for (case, person, row, words) in [
        ("another person", PERSON + 1, &goal, "only the work's requester can move it"),
        ("a goal made by a milestone", PERSON, &by_task, "only the work's requester can move it"),
        ("a task inside the work", PERSON, &inside, "name the work's root task to move it"),
        ("a task with no way", PERSON, &wayless, "the task has no way"),
    ] {
        assert_eq!(refusal(person, row).as_deref(), Some(words.as_bytes()), "{case}");
    }
}
