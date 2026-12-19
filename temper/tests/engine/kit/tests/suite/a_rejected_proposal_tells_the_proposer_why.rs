//! A person rejects a standing role's proposal in words; the role is told it was rejected, and why.
//!
//! Carries the words of `root_routes.rs`'s `a_proposal_rejected_tells_the_proposer_why` for a person who decides;
//! that test stays for a covering task that does.
use temper_engine_kit::{Act, Decision, Granted, Who, deploy};

#[test]
fn a_rejected_proposal_tells_the_proposer_why() {
    let mut d = deploy();
    let role = d.seat_standing_role(1, "Triage the project's findings.\n\nWays: change, milestone");
    d.next(Who::Task(role), Act::Propose { way: "milestone", words: "Ship the next release" });
    d.tell(role, "Propose the release.");
    d.run_until_quiet();
    let [Granted::Proposed { proposal, task, .. }] = d.granted() else { panic!("one proposal: {:?}", d.granted()) };
    let (proposal, milestone) = (*proposal, *task);
    d.decide_proposal(role, proposal, Decision::Reject("after the freeze"));
    assert!(!d.is_made(milestone), "a rejected milestone is not made");
    let told = d.told_of_proposal(role, proposal).expect("the role is told");
    assert!(!told.accepted);
    assert_eq!(told.words.as_ref(), b"after the freeze");
    d.close();
}
