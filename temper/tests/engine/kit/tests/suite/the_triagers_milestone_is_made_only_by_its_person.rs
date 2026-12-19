//! A standing triager granted the way `milestone` does not make one: it proposes it to its person, and the
//! milestone is made when they accept.
//! A port of `forge_routes/gallery/triage.rs`'s `the_triagers_milestone_is_made_only_by_its_person`.
//!
//! The port drops the proposal's reason words, its batch's recipes and the requester and executor rows of the
//! made milestone: it keeps that the proposal waits for the owner, that nothing is made before they accept, and
//! that the accepted milestone is the one proposed, in the stock `milestone` way.
use temper_engine_kit::{Act, Decision, Granted, Who, deploy};

#[test]
fn the_triagers_milestone_is_made_only_by_its_person() {
    let mut d = deploy();
    let role = d.seat_standing_role(1, "Triage the project's findings.\n\nWays: change, milestone");
    d.next(Who::Task(role), Act::Propose { way: "milestone", words: "Ship the next release" });
    d.tell(role, "Propose the release.");
    d.run_until_quiet();
    let [Granted::Proposed { proposal, task, owner }] = d.granted() else { panic!("one proposal: {:?}", d.granted()) };
    let (proposal, milestone) = (*proposal, *task);
    assert!(owner, "the proposal waits for the triager's person");
    assert!(!d.is_made(milestone), "the milestone is only proposed until the person accepts");
    d.decide_proposal(role, proposal, Decision::Accept { moves: false });
    assert!(d.is_made(milestone), "the accepted milestone is made");
    assert_eq!(d.task(milestone).recipe.as_deref(), Some(b"milestone".as_slice()));
    d.close();
}
