//! A chat has a goal at work and hands a patch over beside it. The patch waits in review, then lands; the chat's
//! page says so at each step and the chat is not woken, because the goal it started is still at work. When the
//! goal records a red, the chat is told both in the order they happened, once its person next speaks.
//!
//! A port of `work/copies/delegate/hearing.rs`'s `a_copy_chat_reads_a_handover_landing_then_its_goals_red` and
//! `a_copy_chat_hears_its_handover_land_with_a_fitted_title`. The port drops the activity rows and the fitting
//! of a long title at the message bound (`copy_hearing`'s unit tests hold both): it reads the chat's page, how
//! many runs it had, and the words it was handed.
use temper_engine_kit::{Act, Ask, CHAT, RedCall, Tool, Who, deploy};

const KEY: &str = "test world restores";

#[test]
fn a_copy_chat_hears_its_handover_land_while_its_goal_is_at_work() {
    let mut d = deploy();
    let chat = d.work(&CHAT, Ask::words("Improve the store").file("chat.txt", "Checked edit"));
    d.next(Who::Charter("chat"), Act::Offer { way: "goal", title: "The chat's goal" });
    d.next(Who::Charter("chat"), Act::Call(vec![])); // the landing of its edit wakes it
    d.run_until_quiet();
    let goal = d.accept_offer(chat, 1);
    d.next(Who::Task(goal), Act::Wait);
    d.run_until_quiet();
    d.next(Who::Charter("chat"), Act::Offer { way: "change", title: "Hand over a patch" });
    d.next(Who::Charter("chat"), Act::Call(vec![]));
    d.tell(chat, "Hand a patch over");
    d.run_until_quiet();
    let change = d.accept_offer(chat, 2);
    let woken = d.runs(chat);
    let state = |d: &mut temper_engine_kit::D, task: u64| {
        d.chat_page(chat)
            .started
            .into_iter()
            .find(|work| work.task == task)
            .map(|work| String::from_utf8_lossy(&work.state).into_owned())
    };
    d.run_until("the handover waits for its review", |d| state(d, change).as_deref() == Some("in review"));
    d.run_until_quiet();
    assert_eq!(state(&mut d, change).as_deref(), Some("landed"));
    assert_eq!(state(&mut d, goal).as_deref(), Some("working"), "the goal is still at work");
    assert_eq!(d.runs(chat), woken, "the landing did not wake a chat whose goal is at work");
    d.call_from(
        goal,
        Tool::Red(RedCall::Record {
            key: KEY.as_bytes().into(),
            at: Box::new([0xab; 20]),
            why: b"Still needs a retry".as_slice().into(),
        }),
    );
    assert_eq!(d.runs(chat), woken, "nor did the red");
    d.next(Who::Charter("chat"), Act::Call(vec![]));
    d.tell(chat, "Any news?");
    d.run_until_quiet();
    let told: Vec<String> = d
        .told(Who::Task(chat))
        .iter()
        .map(|words| String::from_utf8_lossy(words).into_owned())
        .filter(|words| words.starts_with("Your work") && !words.contains("The chat's goal"))
        .collect();
    let landed = format!("Your work landed: task {change}, `Add files`, into main at ");
    let red =
        format!("Your work's goal {goal} recorded red {KEY} at {} (offer 1): Still needs a retry", "ab".repeat(20));
    let [first, second] = told.as_slice() else { panic!("the handover and the red: {told:#?}") };
    assert!(first.starts_with(&landed) && first.ends_with(" (offer 2)."), "the handover first: {first}");
    assert_eq!(second, &red, "then the goal's red");
}
