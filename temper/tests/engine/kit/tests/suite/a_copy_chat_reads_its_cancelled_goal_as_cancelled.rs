//! A chat's accepted goal is at work; its person cancels it and the chat's page reads the goal cancelled.
//!
//! A port of the cancelled half of `work/copies/delegate/hearing.rs`'s
//! `an_accepted_goal_reads_cancelled_or_failed_after_it_ends`. The stock deployment closes a goal whose run failed
//! and ends it done, so only the world, which has no closer, shows the failed half. The port drops the goal's
//! phase and ending rows: it reads the work's state on the chat's page.
use temper_engine_kit::{Act, Ask, CHAT, Who, deploy};

#[test]
fn a_copy_chat_reads_its_cancelled_goal_as_cancelled() {
    let mut d = deploy();
    let chat = d.work(&CHAT, Ask::words("Improve the store").file("chat.txt", "Checked edit"));
    d.next(Who::Charter("chat"), Act::Offer { way: "goal", title: "The chat's goal" });
    d.next(Who::Charter("chat"), Act::Call(vec![])); // the landing of its edit wakes it
    d.next(Who::Charter("chat"), Act::Rest); // and so does the goal's end
    d.run_until_quiet();
    let goal = d.accept_offer(chat, 1);
    d.next(Who::Task(goal), Act::Wait);
    d.run_until_quiet();
    assert_eq!(d.chat_page(chat).started[0].state.as_ref(), b"working", "the goal is at work");
    d.cancel(goal);
    d.run_until_quiet();
    let started = d.chat_page(chat).started;
    let [work] = started.as_slice() else { panic!("one accepted goal: {started:?}") };
    assert_eq!((work.task, work.state.as_ref()), (goal, b"cancelled".as_slice()), "the page reads the goal cancelled");
}
