//! A chat offers its copy by a goal way that holds its branch; main moves on before the person accepts. The goal's
//! branch starts at the offered commit, not at main's tip, and is caught up from main once a change lands there.
//!
//! Told beside `work/copies/branches.rs`'s `accepted_goal_recovers_its_offered_start_and_catches_up_from_main`,
//! which stays for the restart it plays between the accept and the branch's making. This story drops that
//! restart, the held branch's rows and the paused read of it, and the gathering's twin: it reads the branch as a
//! person sees it on the forge, and keeps that a landing in main, not the owner's push, catches the goal up.
use temper_engine_kit::{Act, Ask, CHAT, PLAIN, Who, deploy_catching_up_offered};

#[test]
fn an_accepted_goal_starts_at_its_offered_commit_and_catches_up_from_main() {
    let mut d = deploy_catching_up_offered();
    let chat = d.work(&CHAT, Ask::words("Start the goal from my edit").file("chat.txt", "The offered edit"));
    d.next(Who::Charter("chat"), Act::Offer { way: "held", title: "The held goal" });
    d.next(Who::Charter("chat"), Act::Rest); // the goal wakes the chat once it has news
    d.run_until_quiet();
    d.push(b"main", "base.md", "Main moved after the offer");
    d.hold_landings(true);
    let goal = d.accept_offer(chat, 1);
    d.work(&PLAIN, Ask::words("Add main's file").file("main.md", "beside"));
    d.run_until_quiet();
    let branch = d.branch_of(goal).expect("the goal holds a branch");
    assert_eq!(d.file(&branch, b"chat.txt").as_deref(), Some(b"The offered edit".as_slice()), "the offered edit");
    assert_eq!(d.file(&branch, b"base.md"), None, "the branch starts at the offered commit, not at main's tip");
    d.hold_landings(false);
    d.run_until_quiet();
    assert!(d.task(goal).done, "the goal ended done: {:?}", d.task(goal).result);
    for (path, bytes) in
        [("base.md", "Main moved after the offer"), ("main.md", "beside"), ("chat.txt", "The offered edit")]
    {
        assert_eq!(d.file(b"main", path.as_bytes()).as_deref(), Some(bytes.as_bytes()), "{path} reached main");
    }
    let kids = d.children(goal);
    let unwayed: Vec<_> = kids.into_iter().filter(|kid| d.task(*kid).recipe.is_none()).collect();
    assert!(unwayed.len() >= 2, "a catch-up and a landing at least: {unwayed:?}");
    assert!(unwayed.iter().all(|kid| d.task(*kid).done && d.runs(*kid) == 0), "no agent caught the goal up");
    d.close();
}
