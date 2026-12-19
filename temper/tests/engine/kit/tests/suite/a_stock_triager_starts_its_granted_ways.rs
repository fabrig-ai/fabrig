//! A standing triager granted `goal` and `change` starts work in either, and in the first granted way where its
//! call names none.
//! A port of `forge_routes/gallery/triage.rs`'s `a_stock_triager_starts_its_granted_ways_and_its_first_as_default`.
//!
//! The port drops the role-work record of each start and the executor of each task made: the way a task was made
//! in is the recipe its page shows.
use temper_engine_kit::{Act, Granted, Who, deploy};

#[test]
fn a_stock_triager_starts_its_granted_ways() {
    let mut d = deploy();
    let role = d.seat_standing_role(1, "Triage the project's findings.\n\nWays: goal, change");
    for way in [Some("goal"), Some("change"), None] {
        d.next(Who::Task(role), Act::Start { way, words: "Improve the first example" });
        d.tell(role, "Start the next.");
        d.run_until_quiet();
    }
    let started: Vec<u64> = d
        .granted()
        .iter()
        .map(|called| match called {
            Granted::Started(task) => *task,
            other => panic!("a start was not made: {other:?}"),
        })
        .collect();
    let [goal, change, default] = started.as_slice() else { panic!("three starts: {started:?}") };
    let recipes: Vec<_> = [goal, change, default].iter().map(|task| d.task(**task).recipe).collect();
    assert_eq!(recipes[0].as_deref(), Some(b"goal".as_slice()));
    assert_eq!(recipes[1].as_deref(), Some(b"change".as_slice()));
    assert_eq!(recipes[2].as_deref(), Some(b"goal".as_slice()), "the first granted way is the default");
    d.close();
}
