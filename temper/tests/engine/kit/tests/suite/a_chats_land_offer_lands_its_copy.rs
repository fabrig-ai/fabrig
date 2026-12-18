//! A chat offers its copy by the `land` exit; its person accepts the offer, and the copy lands in main as it is.
//!
//! A port of `work/copies/land_first.rs`'s `a_stock_goal_starts_at_main_after_its_offered_edit_lands`, with the
//! `land` exit in the goal's place: the stock goal needs a project's own way to offer, and the landing it starts
//! first is what the story tells. The port drops the landing change's record (its way policy, its kept head) and
//! the goal waiting on it: it reads the landing's page and the file in main.
use temper_engine_kit::{Act, Ask, CHAT, Who, deploy};

#[test]
fn a_chats_land_offer_lands_its_copy() {
    let mut d = deploy();
    let chat = d.work(&CHAT, Ask::words("Fix a typo in the docs").file("chat.txt", "Checked edit"));
    d.next(Who::Charter("chat"), Act::Offer { way: "land", title: "The chat's edit" });
    d.next(Who::Charter("chat"), Act::Rest); // the landing wakes the chat
    d.run_until_quiet();
    assert_eq!(d.file(b"main", b"chat.txt"), None, "the offer lands nothing by itself");
    let landing = d.accept_offer(chat, 1);
    d.run_until_quiet();
    assert!(d.task(landing).done, "the landing ended done: {:?}", d.task(landing).result);
    assert_eq!(d.file(b"main", b"chat.txt").as_deref(), Some(b"Checked edit".as_slice()));
}
