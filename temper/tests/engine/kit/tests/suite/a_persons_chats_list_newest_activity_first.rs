//! A person's chats list shows each of their live chats with its title and where it stands, the chat with the
//! newest activity first; their words to an older chat move it to the top, the list a page watches is the one it
//! reads, and a chat that handed in its copy shows the change it made.
//!
//! Carries the world's `work/copies/chats.rs` tests `chats_read_and_watch_order_rows_by_activity_across_projects`
//! (one project here: that a chat's project does not order the list is `chats_of_two_projects_are_ordered_by_
//! activity_alone`'s, in `temper-engine-domain-views`) and `chats_read_uses_the_chat_task_header_and_its_own_change`.
use temper_engine_kit::{Act, Ask, CHAT, ChatLine, Duration, Who, deploy};

fn order(list: &[ChatLine]) -> Vec<u64> {
    list.iter().map(|line| line.chat).collect()
}

#[test]
fn a_persons_chats_list_newest_activity_first() {
    let mut d = deploy();
    let owner = d.owner();
    let first = d.work(&CHAT, Ask::words("First chat"));
    d.run_until_quiet();
    d.pass(Duration::from_secs(1));
    let second = d.work(&CHAT, Ask::words("Second chat"));
    d.run_until_quiet();

    let list = d.chats(owner, None).expect("the owner reads their chats");
    assert_eq!(order(&list), [second, first], "the chat made last has the newest activity");
    let titles: Vec<_> = list.iter().map(|line| line.title.as_str()).collect();
    assert_eq!(titles, ["Second chat", "First chat"], "each row carries its chat's title");
    assert!(list.iter().all(|line| line.change.is_none() && line.started.is_empty() && !line.cut), "{list:?}");
    let watch = d.watch_chats(owner, None);
    assert_eq!(d.chats_seen(watch), list, "the watched list is the read one");
    assert_eq!(d.chats(owner, Some(list[0].project)).as_deref(), Some(list.as_slice()), "the project's own list");

    d.pass(Duration::from_secs(1));
    d.next(Who::Task(first), Act::Wait);
    d.tell(first, "Latest words");
    d.run_until_quiet();
    let moved = d.chats(owner, None).expect("the owner reads their chats");
    assert_eq!(order(&moved), [first, second], "words to the older chat give it the newest activity");
    assert_eq!(d.chats_seen(watch), moved, "the watch follows the move");

    // A chat that handed its copy in by an exit shows the change it made.
    let handing = d.work(&CHAT, Ask::words("Fix a typo in the docs").file("chat.txt", "Checked edit"));
    d.next(Who::Charter("chat"), Act::Offer { way: "land", title: "The chat's edit" });
    d.next(Who::Charter("chat"), Act::Rest);
    d.run_until_quiet();
    let landing = d.accept_offer(handing, 1);
    d.run_until_quiet();
    let list = d.chats(owner, None).expect("the owner reads their chats");
    let row = list.iter().find(|line| line.chat == handing).expect("the handing chat's row");
    assert_eq!(row.change.as_ref().map(|change| change.0), Some(landing), "the row names the chat's own change");
    assert!(row.change.as_ref().is_some_and(|change| !change.1.is_empty()), "and where it stands");
    assert!(row.started.is_empty(), "a landing offer starts no work of its own");
}
