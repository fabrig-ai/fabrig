//! A standing role granted the way `milestone` starts a gathering by its `start` tool: the gathering is proposed to
//! the role's person, listed in their Needs you and made nowhere until they accept; accepted, it is funded from
//! the person's pool, and the goals started under it are its own.
//! A port of `forge_routes/work/use_tools/milestones.rs`'s `a_roles_start_proposes_its_first_granted_gathering_to_its_person`
//! and `accepting_a_roles_milestone_makes_work_from_its_recipes`.
//!
//! The port drops the proposal's reason words, the batch member's recipes and the pool's exact amount: the reason's
//! words are a step test of `temper-engine-domain` (`route::goal`, `a_gatherings_reason_names_its_way_and_funding_and_trims_only_the_title`),
//! and what a gathering funds as allowed is jig's accept.
use temper_engine_kit::{Act, Ask, Decision, GOAL, Granted, Who, deploy};

const HOME: u32 = 1;

#[test]
fn a_standing_roles_gathering_belongs_to_the_person_who_accepts_it() {
    let mut d = deploy();
    let role = d.seat_standing_role(HOME, "Triage the project's findings.\n\nWays: milestone");
    d.next(Who::Task(role), Act::Start { way: Some("milestone"), words: "Ship v2\nDecide which goals to add." });
    d.tell(role, "Propose the release.");
    d.run_until_quiet();
    let [Granted::Proposed { proposal, task, owner }] = d.granted() else { panic!("one proposal: {:?}", d.granted()) };
    let (proposal, milestone) = (*proposal, *task);
    assert!(owner, "the proposal waits for the role's person");
    assert_eq!(d.waiting_proposals(Some(HOME)), [(proposal, Vec::new())], "it is listed in their Needs you");
    assert!(!d.is_made(milestone), "the gathering is only proposed until they accept");

    d.decide_proposal(role, proposal, Decision::Accept { moves: false });
    assert!(d.is_made(milestone));
    let page = d.task(milestone);
    assert_eq!(page.recipe.as_deref(), Some(b"milestone".as_slice()));
    assert!(page.budget > 0, "the gathering has a budget");
    let made = d.made(milestone);
    assert_eq!(made.words.as_ref(), b"Ship v2\nDecide which goals to add.");
    assert!(made.paid_from_pool, "the person's own pool pays for it");
    assert_eq!(d.waiting_proposals(Some(HOME)), [] as [(u64, Vec<u32>); 0], "nothing waits once they accept");

    let goal = d.work(&GOAL, Ask::words("Draft the plan").budget(10).into(milestone));
    assert_eq!(
        d.task(goal).recipe.as_deref(),
        Some(b"goal".as_slice()),
        "the gathering's goals are made by its recipes"
    );
    assert!(d.is_funded_by(goal, milestone));
    d.close();
}
