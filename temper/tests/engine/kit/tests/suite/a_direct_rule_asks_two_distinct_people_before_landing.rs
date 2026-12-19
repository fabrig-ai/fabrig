//! A home rule that asks two maintainers to approve a goal change's landing puts the ask to the role, one ask at
//! a time: neither the owner nor a maintainer who has already approved can answer it, and the change lands once
//! two different maintainers have.
//! A port of `direct_gates.rs`'s `a_direct_rule_asks_two_distinct_people_before_ready`.
//!
//! The port drops the card's exact words and address, the change panel's remaining count and the kept sign-offs
//! as rows: the unit tests of the ask's words and refusals hold them. It keeps what the people do: who may take
//! each card, what a repeated approval is told, and that main has nothing before the second maintainer and the
//! file after.
use temper_engine_kit::{Ask, GOAL, Need, NeedKind, Role, deploy_with};

const TWO_MAINTAINERS: &[u8] = br#"format = 1

[[rules]]
pattern = { segments = ["branch", "temper"], last = "open", value = "" }
enforce = true
ci = false
up_to_date = false
pull_request = false
approvals = [{ role = 1, people = 2, freshness = "clean" }]
"#;

#[test]
fn a_direct_rule_asks_two_distinct_people_before_landing() {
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
    assert!(d.take_ask(owner, &first).is_err(), "the owner holds no maintainer's role");
    d.take_ask(ana, &first).expect("a maintainer takes the ask");
    d.sign_off_as(ana, &first).expect("and approves it");
    d.run_until_quiet();
    assert!(!d.task(change).done, "one approval of two lands nothing");
    assert_eq!(d.file(b"main", b"first.md"), None, "nothing is in main");
    let second = ask(&mut d, change, &[first.task]);
    let again = d.take_ask(ana, &second).expect_err("the same maintainer is not asked twice");
    let again = told(&again);
    assert_eq!(again, "you have approved this head already");
    assert!(d.sign_off_as(ana, &second).is_err(), "nor may they approve it");
    d.take_ask(sam, &second).expect("the other maintainer takes it");
    d.sign_off_as(sam, &second).expect("and approves it");
    d.run_until("the goal lands", |d| d.task(goal).done);
    assert!(d.task(change).done, "the change landed on the second maintainer: {:?}", d.task(change).result);
    assert_eq!(d.file(b"main", b"first.md").as_deref(), Some(b"one".as_slice()));
    assert_eq!(d.signed(change).len(), 2, "the page names both who signed");
}

/// The change's open ask to the maintainers, other than those answered: a card is the change's one delegate that
/// waits for a person.
fn ask(d: &mut temper_engine_kit::D, change: u64, answered: &[u64]) -> Need {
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

/// The words of a refusal the kit reports with its words as bytes.
fn told(refusal: &str) -> String {
    let (_, bytes) = refusal.split_once('[').expect("the refusal's words");
    let bytes = bytes.split(']').next().expect("their end");
    let bytes: Vec<u8> = bytes.split(", ").map(|byte| byte.parse().expect("a byte")).collect();
    String::from_utf8_lossy(&bytes).into_owned()
}
