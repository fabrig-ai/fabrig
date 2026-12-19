//! A chat offers a `land` and, on top of it, a `change`; its person accepts both. The change waits for the landing
//! and goes on once it lands; if the landing is cancelled instead, the change is held naming it.
//!
//! A port of `work/copies/delegate.rs`'s `handover_waits_for_a_landing_and_is_held_if_it_fails_or_closes`, its
//! landed and closed ends. The port drops the work's record (its dependencies, its handed documents, the started
//! row's state) and the absence of a change row while it waits: it reads the work's page and the files in main. The
//! failed end, a landing whose finish hook refuses, stays in the original, which keeps that end alone.
use temper_engine_kit::{Act, Ask, CHAT, D, Who, deploy};

/// A chat with its landing accepted, held in the queue, and the change offered after it accepted.
fn waiting() -> (D, u64, u64, u64) {
    let mut d = deploy();
    let chat = d.work(&CHAT, Ask::words("Fix a typo in the docs").file("chat.txt", "Draft in the repository"));
    d.next(Who::Charter("chat"), Act::Offer { way: "land", title: "The draft" });
    d.run_until_quiet();
    d.commit_files(chat, &[("further.txt", "Further work")]);
    d.next(Who::Charter("chat"), Act::Offer { way: "change", title: "The further work" });
    d.tell(chat, "Offer the further work");
    d.run_until_quiet();
    d.hold_landings(true);
    let landing = d.accept_offer(chat, 1);
    let work = d.accept_offer(chat, 2);
    d.next(Who::Charter("chat"), Act::Rest); // the work wakes the chat once it has news
    d.run_until_quiet();
    assert!(!d.task(work).done, "the change waits for the landing: {:?}", d.task(work).phase);
    assert_eq!(d.runs(work), 0, "no producer runs while it waits");
    (d, chat, landing, work)
}

#[test]
fn a_handover_waits_for_its_landing_and_holds_if_it_fails() {
    let (mut d, _, landing, work) = waiting();
    d.next(Who::Charter("chat"), Act::Rest); // the landing wakes the chat, and the change after it
    d.hold_landings(false);
    d.run_until_quiet();
    assert!(d.task(landing).done, "the landing ended done: {:?}", d.task(landing).result);
    assert!(d.task(work).done, "the change ended done: {:?}", d.task(work).result);
    assert_eq!(d.file(b"main", b"chat.txt").as_deref(), Some(b"Draft in the repository".as_slice()));
    assert_eq!(d.file(b"main", b"further.txt").as_deref(), Some(b"Further work".as_slice()));

    let (mut d, _, landing, work) = waiting();
    d.cancel(landing);
    d.run_until_quiet();
    let hold = d.task(work).hold.expect("the change is held");
    let words = String::from_utf8_lossy(&hold);
    assert!(words.contains(&landing.to_string()), "the hold names the landing: {words}");
    assert_eq!(d.runs(work), 0, "no producer ran");
    assert_eq!(d.file(b"main", b"further.txt"), None, "nothing landed");
}
