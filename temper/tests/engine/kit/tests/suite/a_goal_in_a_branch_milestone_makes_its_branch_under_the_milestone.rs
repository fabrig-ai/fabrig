//! A goal below a milestone whose way holds a branch makes its own branch under the milestone's number, at the
//! tip main has.
//!
//! The port of `parts.rs`'s `a_goal_part_names_its_branch_under_a_milestone` reads the branch from the forge as a
//! person sees it; the part's own-branch flag is a row of the views' parts tests.
use temper_engine_kit::{Ask, GOAL, Way, deploy};

const WAY: &[u8] = include_bytes!("fixtures/one-landing-milestone.toml");
const OFFER: &[u8] = b"offer = [\"one-landing-milestone\"]\ndefault = \"one-landing-milestone\"\n";
const BUILD: &[u8] = b"+++\nsettings = 'implementer'\n+++\nBuild what is asked.\n";
const REVIEW: &[u8] = b"+++\nsettings = 'reviewer'\n+++\nReview what is built.\n";
const GOAL_CHARTER: &[u8] = b"+++\nsettings = 'goal'\n+++\nCoordinate the goal.\n";

#[test]
fn a_goal_in_a_branch_milestone_makes_its_branch_under_the_milestone() {
    let mut d = deploy();
    d.add_way(&[
        (b".temper/ways.toml", OFFER),
        (b".temper/ways/one-landing-milestone.toml", WAY),
        (b".temper/charters/implementer.md", BUILD),
        (b".temper/charters/reviewer.md", REVIEW),
        (b".temper/charters/goal.md", GOAL_CHARTER),
    ]);
    let main = d.tip(b"main").expect("main's tip");
    let milestone = d.work(&Way::project("one-landing-milestone"), Ask::words("Gather the work"));
    let goal = d.work(&GOAL, Ask::words("Land the work whole").file("work.md", "one").into(milestone));
    d.hold_landings(true);
    d.run_until_quiet();
    let branch = format!("temper/{milestone}/g{goal}");
    assert_eq!(d.tip(branch.as_bytes()), Some(main), "the goal's branch is under its milestone, at main's tip");
}
