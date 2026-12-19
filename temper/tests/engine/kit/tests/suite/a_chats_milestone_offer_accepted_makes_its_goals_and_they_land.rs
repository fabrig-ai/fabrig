//! A chat offers a milestone; its person accepts the offer, the milestone makes its goals, and they land in main.
//!
//! A port of `work/copies/milestone.rs`'s `the_copy_counts_milestone_goals_and_hears_its_goals_landing` and
//! `steering.rs`'s `a_goals_landing_is_kept_news_not_a_chat_wake`. The chat's run offers its goals file by the
//! `milestone` exit; the world plays each goal it makes as a goal does, making the files the test named for it.
//! The port drops the budgets, the documents and the closer's rows: it reads the chat's page (the work it
//! started and its goals landed), the files in main, and what the chat is told. A landing is news the chat
//! hears the next time it is woken; it does not wake it.
use temper_engine_kit::{Act, Ask, CHAT, Offer, Who, deploy};

const GOALS: &str = "# Goals\n\n## store: Store layout\n\nRewrite the store.\n\n## reads: Readers\nAfter: store\n";

#[test]
fn a_chats_milestone_offer_accepted_makes_its_goals_and_they_land() {
    let mut d = deploy();
    let chat = d.work(&CHAT, Ask::words("Plan the store").file("documents/goals.md", GOALS));
    d.next(Who::Charter("chat"), Act::Offer { way: "milestone", title: "The store" });
    d.next(Who::Charter("chat"), Act::Rest);
    d.run_until_quiet();
    let expected = Offer { number: 1, way: b"milestone".as_slice().into(), title: b"The store".as_slice().into() };
    assert_eq!(d.chat_page(chat).offers, [expected], "the chat's page shows its offer");
    let milestone = d.accept_offer(chat, 1);
    let [store, reads] = d.children(milestone)[..] else { panic!("the milestone made two goals") };
    d.commit_files(store, &[("store.md", "the layout")]);
    d.commit_files(reads, &[("reads.md", "the readers")]);
    d.run_until_quiet();
    assert!(d.task(store).done && d.task(reads).done, "both goals ended done");
    assert_eq!(d.file(b"main", b"store.md").as_deref(), Some(b"the layout".as_slice()));
    assert_eq!(d.file(b"main", b"reads.md").as_deref(), Some(b"the readers".as_slice()));
    let started = d.chat_page(chat).started;
    assert_eq!(started.len(), 1);
    assert_eq!((started[0].task, started[0].goals), (milestone, Some((2, 2))), "the page counts the landed goals");
    assert_eq!(d.runs(chat), 2, "the chat ran to offer and to hear its work start, not for a landing");
    d.next(Who::Charter("chat"), Act::Rest);
    d.tell(chat, "Go on");
    d.run_until_quiet();
    let told: Vec<String> =
        d.told(Who::Task(chat)).iter().map(|words| String::from_utf8_lossy(words).into_owned()).collect();
    for title in ["Store layout", "Readers"] {
        let landed = "Your work landed: task ";
        let heard = told.iter().any(|words| words.starts_with(landed) && words.contains(&format!("`{title}`")));
        assert!(heard, "the woken chat hears `{title}` landed");
    }
}
