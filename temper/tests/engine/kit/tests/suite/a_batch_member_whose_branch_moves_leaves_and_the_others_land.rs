//! A goal whose three changes are proving together hears the middle one leave when its branch is moved from
//! outside, naming the head it moved to, while the other two land.
//!
//! A port of `landing/news.rs`'s `batch_goals_hear_member_leaves_and_each_members_landing_hold`, moved-head half.
//! The port drops the hold half, which the forge's unit tests keep (`round_ends`: every member hears a hold;
//! `unreported`: the hold's words and their bound).
use temper_engine_kit::{Ask, GOAL, deploy_batching};

#[test]
fn a_batch_member_whose_branch_moves_leaves_and_the_others_land() {
    let mut d = deploy_batching();
    let goal = d.work(&GOAL, Ask::words("Make three fixes").file("a.md", "a").file("b.md", "b").file("c.md", "c"));
    d.hold_landings(true);
    d.run_until_quiet();
    d.hold_landings(false);
    d.run_until("the batch proves", |d| d.landing_news(goal).iter().any(|line| line.contains(" proving at ")));
    let news = d.landing_news(goal);
    let joined: Vec<&String> = news.iter().filter(|line| line.contains(" joined, into ")).collect();
    assert_eq!(joined.len(), 3, "the three changes joined one landing: {news:#?}");
    let middle: u64 = joined[1]
        .split_once("change ")
        .and_then(|(_, rest)| rest.split(' ').next())
        .and_then(|number| number.parse().ok())
        .expect("the middle change");
    let branch = d.branch_of(middle).expect("the change's branch");
    let moved = d.push(&branch, "moved.md", "from outside");
    d.run_until_quiet();
    let news = d.landing_news(goal);
    let left = format!("change {middle} left: head moved to {}", d.commit_named_in_news(moved));
    assert!(news.iter().any(|line| line.ends_with(&left)), "the goal hears the leave: {news:#?}");
    let first_landing = news[0].split(": ").next().expect("a landing").to_owned();
    let landed_first = news
        .iter()
        .filter(|line| line.starts_with(&first_landing) && line.contains(" landed at "))
        .filter(|line| !line.contains(&format!("change {middle} ")))
        .count();
    assert_eq!(landed_first, 2, "the two members that stayed landed in the first landing: {news:#?}");
    assert!(
        !news.iter().any(|line| line.starts_with(&first_landing) && line.contains(&format!("change {middle} landed"))),
        "the one that left did not land with them: {news:#?}"
    );
}
