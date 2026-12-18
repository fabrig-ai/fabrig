//! The gallery's second-opinion way keeps the usual review and adds one by its own data-safety charter: a change
//! started in it has both reviews, and lands once both approve.
//!
//! A port of `gallery/reviews.rs`'s `second_opinion_runs_safety_by_its_own_charter_and_lens`. The port drops the
//! drawn-path comparison, the floor's and the lens's words in the reviews' briefs, and the verdict rows: it keeps
//! what a person sees, the two reviews under the change, the usual one and one by the safety charter, and the change in main.
use temper_engine_kit::{Ask, Way, deploy};

#[test]
fn a_second_opinion_way_has_its_data_safety_charter_review_the_change_before_it_lands() {
    let mut d = deploy();
    d.add_gallery(&["second-opinion"]);
    d.script_as("data-safety-reviewer", "reviewer");
    let change = d.work(
        &Way::project("second-opinion"),
        Ask::words("Improve the first example").file("src/example.rs", "An improved example.\n"),
    );
    d.run_until_quiet();
    let view = d.task(change);
    assert!(view.done, "the change landed: {:?}", view.result);
    assert_eq!(d.file(b"main", b"src/example.rs").as_deref(), Some(b"An improved example.\n".as_slice()));
    let children = d.children(change);
    let mut agents: Vec<_> = children
        .iter()
        .filter_map(|child| d.task(*child).agent)
        .map(|agent| String::from_utf8_lossy(&agent).into_owned())
        .collect();
    agents.sort();
    assert_eq!(children.len(), 3, "the producer, the usual review and the safety review: {children:?}");
    assert_eq!(agents, ["data-safety-reviewer", "implementer"], "the safety review has a charter of its own");
    d.close();
}
