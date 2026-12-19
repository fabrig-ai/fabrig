//! A person's chats list holds the live chats they hold a conversation in: not the chats of another person, not
//! the work they made that is no chat, and not a chat that has begun to close; a person with no role in a
//! project cannot read or watch its list.
//!
//! Carries the world's `work/copies/chats.rs` test `chats_exclude_unowned_ask_temper_and_closing_chats`.
use jig_domain_core::documents::PhaseLine;
use temper_engine_kit::{Act, Ask, CHAT, Duration, GOAL, Who, deploy};

const GRACE: Duration = Duration::from_secs(5);

#[test]
fn a_persons_chats_list_holds_only_their_own_live_chats() {
    let mut d = deploy();
    let owner = d.owner();
    let chat = d.work(&CHAT, Ask::words("A chat of the owner"));
    d.work(&GOAL, Ask::words("Work that is no chat"));
    d.run_until_quiet();
    let own = d.chats(owner, None).expect("the owner reads their chats");
    assert_eq!(own.iter().map(|line| line.chat).collect::<Vec<_>>(), [chat], "the goal is no chat");
    let project = own[0].project;

    // Another person, with no role in the project, sees no chat of the owner's and cannot ask for its list.
    let outside = d.sign_in_person("outside");
    assert_eq!(d.chats(outside, None), Some(Vec::new()), "no chat is theirs");
    assert_eq!(d.chats(outside, Some(project)), None, "no project role, no project list");
    let watch = d.watch_chats(outside, None);
    assert!(d.chats_seen(watch).is_empty(), "the list they watch is empty too");
    assert!(d.try_watch_chats(outside, Some(project)).is_err(), "a project's list needs a role in it");

    // The owner's watch follows the chat out of the list as soon as it begins to close.
    let watch = d.watch_chats(owner, None);
    assert_eq!(d.chats_seen(watch).iter().map(|line| line.chat).collect::<Vec<_>>(), [chat]);
    d.next(Who::Task(chat), Act::Wait);
    d.tell(chat, "Still going");
    d.run_until_quiet();
    d.close_chat_within(chat, GRACE);
    d.run_until_quiet();
    assert!(!matches!(d.task(chat).phase, PhaseLine::Ended), "the chat's grace has not run out");
    assert!(d.chats_seen(watch).is_empty(), "a closing chat leaves the watched list");
    assert_eq!(d.chats(owner, None), Some(Vec::new()), "and the read one");
}
