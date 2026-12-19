//! A person hands a pushed branch to a goal: the diff lands first, as a task of its own, and the goal waits for it,
//! runs once it has landed, and stays held if the landing fails.
//! A port of `forge_routes/work.rs`'s `a_pushed_diff_lands_before_the_stock_goal_runs`, `a_failed_pushed_diff_holds_the_goal_on_its_dependency`
//! and the dependencies of `landing_and_goal_keep_their_own_budgets_and_dependencies`.
//!
//! The port drops the rows those tests read (the tasks' requesters, parameters and spec words, the landing's
//! recorded change): it reads the two tasks' pages, the pull and main.
use jig_domain_core::documents::PhaseLine;
use temper_engine_kit::{Ask, GOAL, Way, deploy};

const BRIEF: &str = "Fix the example\n\nCorrect the command in the example.";

#[test]
fn pushed_work_lands_its_diff_before_the_goal_runs() {
    let mut d = deploy();
    d.hold_landings(true);
    let ask = Ask::words(BRIEF).branch("docs/pushed").file("docs/example.md", "Corrected").budget(GOAL_BUDGET);
    let goal = d.work(&GOAL, ask);
    d.run_until_quiet();
    let landing = goal - 1;
    assert_eq!(d.task(landing).budget, 0, "the landing takes only its recipe's budget, which stock land leaves out");
    assert_eq!(d.task(goal).budget, GOAL_BUDGET, "the goal keeps the budget asked for it");
    let pushed = d.tip(b"docs/pushed").expect("the person's branch");
    assert_eq!(d.task(landing).recipe.as_deref(), Some(b"land".as_slice()));
    assert_eq!(d.task(goal).recipe.as_deref(), Some(b"goal".as_slice()));
    let PhaseLine::Waiting { dependencies, .. } = d.task(goal).phase else { panic!("{:?}", d.task(goal).phase) };
    assert_eq!(dependencies.as_slice(), [landing], "the goal waits for the landing alone");
    assert_eq!(d.runs(goal), 0, "the goal has not run while the diff waits to land");
    assert_eq!(d.file(b"main", b"docs/example.md"), None);
    let pulls = d.pulls();
    let [pull] = pulls.as_slice() else { panic!("one pull for the landing: {pulls:?}") };
    assert_eq!(pull.commit, pushed, "the landing's pull holds the person's commit");
    assert_eq!(d.pull_title(pull.number).as_ref(), b"Fix the example");

    d.hold_landings(false);
    d.run_until_quiet();
    assert!(d.task(landing).done, "the landing ended done: {:?}", d.task(landing).result);
    assert_eq!(d.file(b"main", b"docs/example.md").as_deref(), Some(b"Corrected".as_slice()));
    assert_eq!(d.tip(b"docs/pushed"), Some(pushed), "the person's branch is left as it was");
    assert!(d.runs(goal) > 0, "the goal ran once the diff had landed");
    let branch = format!("temper/{goal}/g{goal}");
    assert_eq!(d.tip(branch.as_bytes()), d.tip(b"main"), "the goal worked from main with the diff landed");
}

const CHARTER: &[u8] = b"+++\nsettings = 'implementer'\n+++\nRead the brief, then name the risk.\n";
const LAND_WAY: &str = "headline = 'Land'\nstart = 'land'\ntakes = ['diff']\n[tasks.land]\nexecutor = 'change'\ninto = 'base'\nproducer = 'handed'\ngates = []\n";
const GOAL_WAY: &[u8] = b"headline = 'Build on the change'\nstart = 'goal'\ntakes = ['diff', 'words', 'documents']\n[tasks.goal]\nexecutor = { agent = 'careful' }\ntracked = true\n";
const GOAL_BUDGET: u64 = 700; // --budget 7, in hundredths.
const LANDING_BUDGET: u64 = 125; // land.toml's 1.25.

#[test]
fn a_landing_and_its_goal_keep_their_own_budgets_and_dependencies() {
    let mut d = deploy();
    let funded = LAND_WAY.replace("[tasks.land]\n", "[tasks.land]\nbudget = 1.25\n");
    d.add_way(&[
        (b".temper/ways.toml", b"offer = ['land', 'goal']\n"),
        (b".temper/charters/careful.md", CHARTER),
        (b".temper/ways/land.toml", funded.as_bytes()),
        (b".temper/ways/goal.toml", GOAL_WAY),
    ]);
    let prior = d.work(&Way::project("goal"), Ask::words("Earlier work"));
    d.hand_in(b"docs/pushed", "docs/example.md", "Corrected");
    let ask = Ask::words(BRIEF).from("docs/pushed", None).repository("org", "repo").budget(GOAL_BUDGET).after(&[prior]);
    let goal = d.work(&Way::project("goal"), ask);
    let landing = goal - 1;
    assert_eq!(d.task(landing).budget, LANDING_BUDGET, "the landing takes only its recipe's budget");
    assert_eq!(d.task(goal).budget, GOAL_BUDGET);
    let PhaseLine::Waiting { dependencies, .. } = d.task(goal).phase else { panic!("{:?}", d.task(goal).phase) };
    assert_eq!(dependencies.as_slice(), [landing, prior], "the goal waits for its landing and its own dependency");
    assert!(
        !matches!(d.task(landing).phase, PhaseLine::Waiting { ref dependencies, .. } if dependencies.iter().any(|task| *task == prior)),
        "the landing does not wait for the goal's dependency"
    );
}

#[test]
fn a_goal_is_held_on_its_landing_when_the_pushed_branch_is_not_there() {
    let mut d = deploy();
    let goal = d.work(&GOAL, Ask::words(BRIEF).from("not-pushed", None));
    let landing = goal - 1;
    d.run_until_quiet();
    let ended = d.task(landing);
    assert!(matches!(ended.phase, PhaseLine::Ended) && !ended.done, "the landing failed: {ended:?}");
    let hold = d.task(goal).hold.expect("the goal is held");
    assert!(String::from_utf8_lossy(&hold).contains(&landing.to_string()), "the hold names the landing");
    assert_eq!(d.runs(goal), 0, "the goal never ran");
    assert_eq!(d.file(b"main", b"docs/example.md"), None);
}
