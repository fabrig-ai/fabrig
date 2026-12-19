//! A proposal of a project's own settings, made by an asking chat, names that project and waits in its Needs you;
//! the owner's accept makes the revision, and the project's Needs you is empty.
//!
//! The carrier of the world's `asking_chat` test `an_asking_proposal_of_project_areas_reaches_its_needs_and_its_rail`,
//! as to the engine's rows. The rail's count is `temper-client-domain`'s
//! (`the_rail_counts_a_settings_proposal_in_each_project_it_shows_in`).
use temper_engine_kit::{Act, D, Decision, Proposer, Who, deploy, project_areas};

const HOME: u32 = 1;

#[test]
fn a_proposal_of_project_areas_waits_in_that_projects_needs_until_an_owner_accepts() {
    let mut d = deploy();
    let owner = d.owner();
    let chat = d.asking_chat("Name an area for tests");
    let before = d.settings_revision();
    d.next(
        Who::Task(chat),
        Act::Call(vec![D::propose_settings(before, vec![project_areas(HOME)], "Give the project a tests area")]),
    );
    d.tell(chat, "Go");
    d.run_until_quiet();
    let [proposal] = d.proposals()[..] else { panic!("one proposal: {:?}", d.proposals()) };
    assert_eq!(d.waiting_proposals(None), [(proposal, vec![HOME])], "the deployment's Needs you names the project");
    assert_eq!(d.waiting_proposals(Some(HOME)), [(proposal, vec![HOME])]);
    d.decide_settings(owner, Proposer::Task(chat), proposal, Decision::Accept { moves: false })
        .expect("the owner decides");
    assert_eq!(d.settings_revision(), before + 1);
    assert_eq!(d.waiting_proposals(Some(HOME)), [] as [(u64, Vec<u32>); 0]);
}
