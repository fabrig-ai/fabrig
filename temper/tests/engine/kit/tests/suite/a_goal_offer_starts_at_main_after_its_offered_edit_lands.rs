//! A chat offers its copy by the `goal` exit; its person accepts the offer, the copy's edit lands in main first,
//! and the goal starts at main once it has.
//!
//! A port of `work/copies/land_first.rs`'s `a_stock_goal_starts_at_main_after_its_offered_edit_lands`. The port
//! drops the landing change's record (its way policy, its kept head) and the goal's waits: it reads the goal's page
//! and the file in main.
use temper_engine_kit::{Act, Ask, CHAT, Who, deploy};

#[test]
fn a_goal_offer_starts_at_main_after_its_offered_edit_lands() {
    let mut d = deploy();
    let chat = d.work(&CHAT, Ask::words("Fix a typo in the docs").file("chat.txt", "Checked edit"));
    d.next(Who::Charter("chat"), Act::Offer { way: "goal", title: "The chat's goal" });
    d.run_until_quiet();
    assert_eq!(d.file(b"main", b"chat.txt"), None, "the offer lands nothing by itself");
    d.next(Who::Charter("chat"), Act::Rest); // the landing wakes the chat once it has news
    d.next(Who::Charter("chat"), Act::Rest); // and again once the goal has landed
    let goal = d.accept_offer(chat, 1);
    d.run_until_quiet();
    assert_eq!(d.file(b"main", b"chat.txt").as_deref(), Some(b"Checked edit".as_slice()));
    assert!(d.task(goal).done, "the goal ended done: {:?}", d.task(goal).result);
}
