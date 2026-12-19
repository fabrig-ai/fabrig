//! A goal or a milestone whose way takes a diff starts as one task when a person names it and hands in no code: no
//! landing is made before it, and the words alone are its default when the project offers it first.
//! A port of `forge_routes/work.rs`'s `named_delegate_exits_taking_diff_start_without_code`.
//!
//! The port drops the count of tasks the deployment holds and the absence of a change row: it reads the two
//! tasks' numbers, which a landing before either would have skipped, and their pages.
use jig_domain_core::documents::PhaseLine;
use temper_engine_kit::{Ask, Way, deploy};

const CHARTER: &[u8] = b"+++\nsettings = 'implementer'\n+++\nRead the brief, then name the risk.\n";
const LAND: &[u8] = b"headline = 'Land'\nstart = 'land'\ntakes = ['diff']\n[tasks.land]\nexecutor = 'change'\ninto = 'base'\nproducer = 'handed'\ngates = []\n";
const GOAL: &[u8] = b"headline = 'Build on the change'\nstart = 'goal'\ntakes = ['diff', 'words', 'documents']\n[tasks.goal]\nexecutor = { agent = 'careful' }\ntracked = true\n";
const MILESTONE: &[u8] = b"headline = 'Bring the pieces together'\nstart = 'milestone'\ntakes = ['diff', 'words', 'documents']\n[tasks.milestone]\nexecutor = 'gathering'\ngathers = 'goal'\n[tasks.goal]\nexecutor = { agent = 'careful' }\ntracked = true\n";

#[test]
fn a_way_that_takes_a_diff_starts_with_no_code_when_it_is_named() {
    let mut d = deploy();
    d.add_way(&[
        (b".temper/ways.toml", b"offer = ['land', 'goal', 'milestone']\n"),
        (b".temper/charters/careful.md", CHARTER),
        (b".temper/ways/land.toml", LAND),
        (b".temper/ways/goal.toml", GOAL),
        (b".temper/ways/milestone.toml", MILESTONE),
    ]);
    let goal = d.work(&Way::project("goal"), Ask::words("Fix the example"));
    let milestone = d.work(&Way::project("milestone"), Ask::words("Fix the examples"));
    assert_eq!(milestone, goal + 1, "no landing task was made beside either start");
    for (task, recipe) in [(goal, "goal"), (milestone, "milestone")] {
        let view = d.task(task);
        assert_eq!(view.recipe.as_deref(), Some(recipe.as_bytes()));
        assert!(!matches!(view.phase, PhaseLine::Waiting { .. }), "{recipe} waits for no landing: {:?}", view.phase);
    }
    assert!(d.pulls().is_empty(), "no pull was opened for code nobody handed in");
}
