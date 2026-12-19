//! A goal change that two maintainers must approve, pushed to after the first has approved, holds naming the
//! move; released, it is asked afresh at the new head: the first approval is gone, the card the second
//! maintainer held is withdrawn, and the change lands only on two approvals of the new head.
//! A port of `direct_gates.rs`'s `a_direct_queue_waits_outside_and_a_new_head_asks_again`.
//!
//! The port drops the queue way and its place in the queue (the kit's stock lands by turn), the withdrawn card's
//! exact words and the panel's remaining count as rows. It keeps what the people see: the hold, the withdrawn
//! card refused, the asks and their answers, and the pushed file in main with the change's own.
use temper_engine_kit::{Ask, D, GOAL, Need, NeedKind, Role, deploy_with};

const TWO_MAINTAINERS: &[u8] = br#"format = 1

[[rules]]
pattern = { segments = ["branch", "temper"], last = "open", value = "" }
enforce = true
ci = false
up_to_date = false
pull_request = false
approvals = [{ role = 1, people = 2, freshness = "clean" }]
"#;

/// The change's open ask to the maintainers, other than those listed: a card is a delegate that waits for a
/// person.
fn ask(d: &mut D, change: u64, answered: &[u64]) -> Need {
    for _ in 0..200 {
        for child in d.children(change) {
            if !answered.contains(&child) && format!("{:?}", d.task(child).phase).starts_with("Person") {
                return Need { kind: NeedKind::Card, task: child, question: None, words: Box::new([]) };
            }
        }
        d.run_until_quiet();
    }
    panic!("the change asks no one")
}

#[test]
fn a_direct_change_pushed_to_after_an_approval_asks_both_again() {
    let mut d = deploy_with(|limits| limits.collaborator_roles = true);
    let owner = d.owner();
    let ana = d.sign_in_person("ana");
    let sam = d.sign_in_person("sam");
    d.set_roles(owner, &[(owner, Role::Owner), (ana, Role::Maintainer), (sam, Role::Maintainer)]).expect("roster");
    d.add_way(&[(b".temper/landing.toml", TWO_MAINTAINERS)]);
    let goal = d.work(&GOAL, Ask::words("Add a file").file("first.md", "one"));
    d.run_until_quiet();
    let change = d.children(goal).into_iter().find(|child| d.task(*child).recipe.is_some()).expect("the change");
    let first = ask(&mut d, change, &[]);
    d.take_ask(ana, &first).expect("a maintainer takes the ask");
    d.sign_off_as(ana, &first).expect("and approves it");
    let second = ask(&mut d, change, &[first.task]);
    let branch = d.branch_of(change).expect("the change's branch");
    d.push(&branch, "moved.md", "external push");
    d.run_until_quiet();
    let hold = d.task(change).hold.expect("the change is held");
    assert!(String::from_utf8_lossy(&hold).contains("branch moved"), "{:?}", String::from_utf8_lossy(&hold));
    d.release(change);
    d.run_until_quiet();
    assert!(d.take_ask(sam, &second).is_err(), "the card of the old head is withdrawn");
    let fresh = ask(&mut d, change, &[first.task, second.task]);
    assert!(d.signed(change).is_empty(), "the first approval stood for the old head");
    d.take_ask(ana, &fresh).expect("the first maintainer is asked again");
    d.sign_off_as(ana, &fresh).expect("and approves");
    let next = ask(&mut d, change, &[first.task, second.task, fresh.task]);
    assert!(!d.task(change).done, "one approval of two lands nothing");
    d.take_ask(sam, &next).expect("the second maintainer takes the ask");
    d.sign_off_as(sam, &next).expect("and approves");
    d.run_until("the goal lands", |d| d.task(goal).done);
    assert!(d.task(change).done, "the change landed: {:?}", d.task(change).result);
    assert_eq!(d.file(b"main", b"first.md").as_deref(), Some(b"one".as_slice()));
    assert_eq!(d.file(b"main", b"moved.md").as_deref(), Some(b"external push".as_slice()), "the new head landed");
}
