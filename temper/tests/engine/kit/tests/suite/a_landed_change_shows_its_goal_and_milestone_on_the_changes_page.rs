//! The Changes page lists a milestone goal's change beside its goal and its milestone, and the goal's whole
//! branch landing in main under the same piece of work.
//!
//! A port of `milestones.rs`'s `the_changes_subject_enriches_landed_rows_after_the_forge_makes_them` and of the
//! Changes page half of `only_a_goals_default_branch_landings_replace_its_milestones_landing_across_restart`. The
//! port drops the row's chat and sign-offs and the restart between the landings (the restart oracle stays on).
use temper_engine_kit::{Ask, Way, deploy};

const FILES: &[(&[u8], &[u8])] = &[
    (b".temper/ways.toml", b"offer = ['branch-milestone', 'change']\n"),
    (b".temper/charters/goal.md", b"+++\nsettings = 'goal'\n+++\nPolish the examples.\n"),
    (b".temper/charters/implementer.md", b"+++\nsettings = 'implementer'\n+++\nBuild what is asked.\n"),
    (b".temper/charters/reviewer.md", b"+++\nsettings = 'reviewer'\n+++\nReview what is built.\n"),
    (
        b".temper/ways/branch-milestone.toml",
        br"
format = 1
headline = 'Land each goal whole'
start = 'milestone'
[tasks.milestone]
executor = 'gathering'
gathers = 'goal'
[tasks.goal]
executor = { agent = 'goal' }
contract = 'report'
holds = ['branch']
lands = 'whole'
into = 'base'
gates = []
landing = { ci = true, up_to_date = true }
delegates = { change = {} }
[tasks.change]
executor = 'change'
into = 'parent'
producer = 'build'
gates = []
landing = { ci = false, up_to_date = false }
[tasks.build]
executor = { agent = 'implementer' }
contract = 'change'
",
    ),
];

#[test]
fn a_landed_change_shows_its_goal_and_milestone_on_the_changes_page() {
    let mut d = deploy();
    let change = temper_engine_domain_world::starting::words_documents_way(b"change");
    let mut files = FILES.to_vec();
    files.push((b".temper/ways/change.toml", change.as_bytes()));
    d.add_way(&files);
    let milestone = d.work(&Way::project("branch-milestone"), Ask::words("Store shape\nThe way root names the work"));
    let goal = d.work(
        &Way::project("branch-milestone"),
        Ask::words("Polish the example\n\nAll of it").file("one.md", "one").into(milestone),
    );
    d.run_until_quiet();
    assert!(d.task(goal).done, "the goal ended: {:?}", d.task(goal).result);
    let page = d.changes_page();
    let [landing] = page.main.as_slice() else { panic!("one landing in main: {:?}", page.main) };
    let [_, on_branch] = page.landed.as_slice() else { panic!("two landed changes: {:?}", page.landed) };
    assert_ne!(on_branch.task, landing.task);
    assert!(page.landed.contains(landing), "what landed in main is among what landed");
    // The change on the goal's branch and the whole branch's landing each name the goal, its milestone and the piece.
    for row in [landing, on_branch] {
        assert_eq!(row.goal, Some((goal, "Polish the example".into())), "{row:?}");
        assert_eq!(row.milestone, Some((milestone, "Store shape".into())), "{row:?}");
        assert_eq!(row.piece, Some((milestone, "Store shape".into())), "{row:?}");
        assert!(!row.by_chat, "{row:?}");
    }
    assert_eq!(landing.title, "Polish the example", "the landing is titled by its goal");
    assert_eq!(on_branch.title, "Add files");
}
