//! A milestone's goal lands its changes on its own branch, then the whole branch into main, and the milestone's
//! page names the goal whose whole branch landed last.
//!
//! A port of `milestones.rs`'s `a_milestones_goal_lands_its_changes_on_its_tree_branch_then_lands_it_whole` and of
//! the page half of `only_a_goals_default_branch_landings_replace_its_milestones_landing_across_restart`. The port
//! drops the goal branch's name and tips, the milestone row and the second change of a goal; the choice of which
//! landing counts is a row of `temper-engine-domain-forge`'s landing log tests. It keeps what a person sees: a
//! goal's whole branch lands its file in main, and the page names that goal, then the next one.
use temper_engine_kit::{Ask, D, Way, deploy};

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

fn file(d: &D, path: &str) -> Option<Box<[u8]>> {
    d.file(b"main", path.as_bytes())
}

#[test]
fn a_milestones_page_names_the_goal_whose_whole_branch_landed_last() {
    let mut d = deploy();
    let change = temper_engine_domain_world::starting::words_documents_way(b"change");
    let mut files = FILES.to_vec();
    files.push((b".temper/ways/change.toml", change.as_bytes()));
    d.add_way(&files);
    let milestone = d.work(&Way::project("branch-milestone"), Ask::words("Store shape"));
    assert_eq!(d.milestone_last_landing(milestone), None, "nothing has landed");

    let first =
        d.work(&Way::project("branch-milestone"), Ask::words("First example").file("one.md", "one").into(milestone));
    d.run_until_quiet();
    assert!(d.task(first).done, "the first goal ended: {:?}", d.task(first).result);
    assert_eq!(file(&d, "one.md").as_deref(), Some(b"one".as_slice()), "its whole branch is in main");
    let landed = d.milestone_last_landing(milestone).expect("the page names the first landing");
    assert_eq!(landed.goal, first);

    let second =
        d.work(&Way::project("branch-milestone"), Ask::words("Second example").file("two.md", "two").into(milestone));
    d.run_until_quiet();
    assert!(d.task(second).done, "the second goal ended: {:?}", d.task(second).result);
    assert_eq!(file(&d, "two.md").as_deref(), Some(b"two".as_slice()), "its whole branch is in main");
    let last = d.milestone_last_landing(milestone).expect("the page names the second landing");
    assert_eq!(last.goal, second);
    assert_ne!(last.change, landed.change);
    assert_eq!(file(&d, "one.md").as_deref(), Some(b"one".as_slice()), "the first goal's file stays");
    d.conclude(milestone);
    d.run_until_quiet();
    assert!(d.task(milestone).done, "the milestone ended: {:?}", d.task(milestone).phase);
}
