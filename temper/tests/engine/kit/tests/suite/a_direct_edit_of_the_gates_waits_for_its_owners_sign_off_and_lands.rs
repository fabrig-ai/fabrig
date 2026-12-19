//! A goal's change that edits `.temper/ci.toml` is put to its owner before it lands, as a card in Needs you that
//! names the file and the head. When the goal's branch moves on under the change, the change takes the branch
//! first and the owner is asked again about the head it will land: the answer to the old head lands nothing.
//! A port of `direct_change.rs`'s `a_direct_temper_edit_merges_its_base_before_owner_sign_off_and_landing` and
//! `direct_gates.rs`'s `a_direct_temper_edit_counts_the_owners_ask_alone`.
//!
//! The port drops the merge job's request, the ask's pinned head as a row, the land request's tip and the pull
//! traffic. It keeps what a person sees: the card, that nothing is in main before the answer to the new head, and
//! after it the change's page, which says it landed squashed and names the owner, and main, which holds both the
//! edit and the goal's own move. The owner's push to the goal's branch is outside the goal, so the goal holds for
//! it, and a release lets it go on. The goal's own pull into main touches the same file, so its owner is asked
//! once more for that.
use temper_engine_kit::{Ask, D, GOAL, NeedKind, deploy};

const CI: &str = ".temper/ci.toml";
const EDIT: &str = "format = 1\n# Keep the gates.\n";

/// The one card in Needs you.
fn card(d: &mut D) -> temper_engine_kit::Need {
    let needs: Vec<_> = d.needs().into_iter().filter(|need| need.kind == NeedKind::Card).collect();
    let [ask] = needs.as_slice() else { panic!("the owner's card alone: {needs:?}") };
    ask.clone()
}

/// The head a card names: the words after `Its head is`, up to the comma.
fn head(card: &temper_engine_kit::Need) -> String {
    let words = String::from_utf8_lossy(&card.words).into_owned();
    let (_, after) = words.split_once("Its head is ").expect("the card names the head");
    after.split(',').next().expect("a head").to_owned()
}

#[test]
fn a_direct_edit_of_the_gates_waits_for_its_owners_sign_off_and_lands() {
    let mut d = deploy();
    let goal = d.work(&GOAL, Ask::words("Keep the gates").file(CI, EDIT));
    d.hold_landings(true);
    d.run_until_quiet();
    let change = d.children(goal).into_iter().find(|child| d.task(*child).recipe.is_some()).expect("the change");
    let branch = d.branch_of(goal).expect("the goal's branch");
    d.push(&branch, "design.md", "the base moved");
    d.hold_landings(false);
    d.run_until_quiet();
    d.release(goal);
    d.run_until_quiet();
    let first = card(&mut d);
    let words = String::from_utf8_lossy(&first.words).into_owned();
    assert!(words.starts_with("Approve this change's landing as an owner?"), "{words}");
    assert!(words.contains(CI), "the card names the file: {words}");
    assert!(!d.task(change).done, "the change waits for the owner");
    assert!(d.signed(change).is_empty(), "no one has signed");
    let owner = d.owner();
    d.sign_off(owner, &first).expect("the owner answers the first ask");
    d.run_until_quiet();
    assert!(!d.task(change).done, "the answer to the old head lands nothing");
    assert_eq!(d.file(b"main", CI.as_bytes()), None, "nothing is in main");
    let second = card(&mut d);
    assert_ne!(head(&second), head(&first), "the change took the moved branch and is asked about its new head");
    d.sign_off(owner, &second).expect("the owner approves the new head");
    d.run_until("the change ends", |d| d.task(change).done);
    // The goal's own pull into main touches the same file, so its owner is asked once more.
    d.run_until_quiet();
    let last = card(&mut d);
    assert!(String::from_utf8_lossy(&last.words).contains("pull request #"), "the goal's pull is asked");
    d.sign_off(owner, &last).expect("the owner approves the goal's pull");
    d.run_until("the goal lands", |d| d.task(goal).done);
    let view = d.task(change);
    assert!(view.done, "the change ended done: {:?}", view.result);
    let result = String::from_utf8_lossy(&view.result.expect("a result")).into_owned();
    assert!(result.contains("Landed: squashed into"), "{result}");
    assert!(!result.contains("pull request"), "{result}");
    let owner = d.owner();
    assert_eq!(d.signed(change), [format!("person {}", owner.party)], "the page names the owner who signed");
    assert_eq!(d.file(b"main", CI.as_bytes()).as_deref(), Some(EDIT.as_bytes()));
    assert_eq!(d.file(b"main", b"design.md").as_deref(), Some(b"the base moved".as_slice()));
    assert_eq!(d.pulls().len(), 1, "the goal's pull alone");
}
