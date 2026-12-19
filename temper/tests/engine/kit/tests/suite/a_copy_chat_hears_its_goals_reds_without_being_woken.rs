//! A chat's accepted goal records a red and later ends it; the chat's page lists the red while it is open and the
//! chat is not woken by either. When its person next speaks, the chat is told each in one line.
//!
//! A port of `work/copies/delegate/hearing.rs`'s `a_copy_chat_keeps_both_goal_reds_in_activity_without_waking`.
//! The port drops the activity rows, their news class and the fitting of a long why at the message bound
//! (`copy_hearing`'s unit tests hold both): it reads the chat's page, how many runs it had, and the words it
//! was handed.
use temper_engine_kit::{Act, Ask, CHAT, RedCall, Tool, Who, deploy};

const KEY: &str = "test world restores";
const HEAD: [u8; 20] = [0xab; 20];

fn recorded(why: &str) -> Tool {
    Tool::Red(RedCall::Record { key: KEY.as_bytes().into(), at: Box::new(HEAD), why: why.as_bytes().into() })
}

fn ended(why: &str) -> Tool {
    Tool::Red(RedCall::End { key: KEY.as_bytes().into(), why: why.as_bytes().into() })
}

#[test]
fn a_copy_chat_hears_its_goals_reds_without_being_woken() {
    let mut d = deploy();
    let chat = d.work(&CHAT, Ask::words("Improve the store").file("chat.txt", "Checked edit"));
    d.next(Who::Charter("chat"), Act::Offer { way: "goal", title: "The chat's goal" });
    d.next(Who::Charter("chat"), Act::Call(vec![])); // the landing of its edit wakes it
    d.next(Who::Charter("chat"), Act::Call(vec![]));
    d.run_until_quiet();
    let goal = d.accept_offer(chat, 1);
    d.next(Who::Task(goal), Act::Wait);
    d.run_until_quiet();
    d.call_from(goal, recorded("Restoring still fails"));
    let started = d.chat_page(chat).started;
    assert_eq!(
        (started[0].state.as_ref(), started[0].reds.as_slice()),
        (b"working".as_slice(), [KEY.to_owned()].as_slice())
    );
    let woken = d.runs(chat);
    d.call_from(goal, ended("Restoring now passes"));
    assert!(d.chat_page(chat).started[0].reds.is_empty(), "the ended red leaves the page");
    assert_eq!(d.runs(chat), woken, "neither red woke the chat");
    d.next(Who::Charter("chat"), Act::Call(vec![]));
    d.tell(chat, "Any news?");
    d.run_until_quiet();
    let told: Vec<String> = d
        .told(Who::Task(chat))
        .iter()
        .map(|words| String::from_utf8_lossy(words).into_owned())
        .filter(|words| words.starts_with("Your work's goal"))
        .collect();
    let head = "ab".repeat(20);
    let expected = [
        format!("Your work's goal {goal} recorded red {KEY} at {head} (offer 1): Restoring still fails"),
        format!("Your work's goal {goal} ended red {KEY} (offer 1): Restoring now passes"),
    ];
    assert_eq!(told, expected, "the woken chat hears each red once, in order");
}
