//! A chat reads the result of a goal still at work and is given the goal's specification, marked as no result
//! yet.
//!
//! A port of `host_calls.rs`'s `a_goal_reads_its_live_changes_result_as_its_specification`, with a chat and its
//! milestone's goal in the place of a goal and its change: both ask a task they requested. The port drops the
//! rendered text of the answer, which `temper-engine-smith` tests.
use jig_domain_core::reads::TaskTextField;
use jig_domain_core::reads::run_task::TaskState;
use temper_engine_kit::{Act, Ask, CHAT, CallAnswer, Tool, Who, deploy};

#[test]
fn a_chat_reads_its_live_goals_result_as_its_specification() {
    let mut d = deploy();
    let chat = d.work(&CHAT, Ask::words("Plan the store").file("documents/goals.md", "## a: Store layout\n"));
    d.next(Who::Charter("chat"), Act::Offer { way: "milestone", title: "The store" });
    d.run_until_quiet();
    let milestone = d.accept_offer(chat, 1);
    let [goal] = d.children(milestone)[..] else { panic!("one goal") };
    d.next(Who::Task(goal), Act::Wait);
    d.run_until_quiet();
    d.next(Who::Charter("chat"), Act::Call(vec![Tool::ReadTask { task: goal, field: TaskTextField::Result, from: 0 }]));
    d.tell(chat, "Go on");
    d.run_until_quiet();
    let [called] = d.called() else { panic!("one call: {:?}", d.called()) };
    let CallAnswer::TaskRead(read, _) = &called.answer else { panic!("a task read: {:?}", called.answer) };
    let Ok(read) = read.as_ref() else { panic!("the read was refused: {read:?}") };
    assert!(read.result_pending, "a live goal has no result yet");
    assert!(matches!(read.state, TaskState::Active(_)), "the goal is at work: {:?}", read.state);
    assert!(String::from_utf8_lossy(&read.words.bytes).contains("Store layout"), "its specification: {read:?}");
}
