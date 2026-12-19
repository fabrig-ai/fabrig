//! A standing triager granted the ways `change` and `milestone` starts a change by its tool; the change is
//! reviewed and lands in main.
//! A port of `forge_routes/gallery/triage.rs`'s `the_triagers_granted_change_lands_by_hand_it_over`.
//!
//! The port drops the role-work record the tool's answer left on the triager (`assert_role_work`), the floor's
//! review held before the merge, the CI row's status and who the work is taken for (`assert_taken`): it keeps the story, that the granted change starts and
//! lands in main by a merged pull. The refusal of a way outside the grant stays in `gallery/triage.rs`, as a call
//! the kit's scripted calls cannot make: they take only the answers that are not errors.
use temper_engine_kit::{Act, Granted, Who, deploy};

#[test]
fn the_triagers_granted_change_lands_by_hand_it_over() {
    let mut d = deploy();
    let role = d.seat_standing_role(1, "Triage the project's findings.\n\nWays: change, milestone");
    d.next(Who::Task(role), Act::Start { way: Some("change"), words: "Improve the first example" });
    d.tell(role, "Start the change.");
    d.run_until_quiet();
    let [Granted::Started(change)] = d.granted() else { panic!("one change started: {:?}", d.granted()) };
    let change = *change;
    assert!(d.task(change).done, "the change ended done");
    assert!(d.file(b"main", format!("kit/{change}.md").as_bytes()).is_some(), "its file is in main");
    let pulls = d.pulls();
    let [pull] = pulls.as_slice() else { panic!("one pull: {pulls:?}") };
    assert!(pull.merged.is_some(), "the pull merged");
    d.close();
}
