//! A home that lands its ways offers them, and work started in one runs by it: the project's way and charters.
//! A port of `ways.rs`'s `a_home_lands_its_ways_and_runs_work_by_them`.
//!
//! The port drops the landing of the files through a home editor's chat (the kit commits them to main), the
//! milestone way with its sharing and approvals (`a_goal_in_a_way_milestone_waits_for_both_siblings` tells a
//! project milestone), the recorded revision of each work's way, and the later edit of the way that new work
//! follows and the work before it does not. It keeps what a person sees: before the files the home offers
//! only the stock ways, after them its own, and a change started in the project's way is reviewed and lands.
use temper_engine_kit::{Ask, D, Way, deploy};

const OFFER: &[u8] = b"offer = ['change']\ndefault = 'change'\n";
const BUILD: &[u8] = b"+++\nsettings = 'implementer'\n+++\nBuild the examples as described in this project.\n";
const REVIEW: &[u8] = b"+++\nsettings = 'reviewer'\n+++\nReview the examples against this project's requirements.\n";

fn names(d: &mut D) -> Vec<Box<[u8]>> {
    d.ways().offered.into_iter().map(|way| way.name).collect()
}

#[test]
fn a_home_lands_its_ways_and_work_runs_by_them() {
    let mut d = deploy();
    let stock = names(&mut d);
    assert!(!stock.is_empty() && !stock.contains(&Box::from(b"gather".as_slice())), "{stock:?}");
    let change = temper_engine_domain_world::starting::words_documents_way(b"change");
    d.add_way(&[
        (b".temper/ways.toml", OFFER),
        (b".temper/ways/change.toml", change.as_bytes()),
        (b".temper/charters/implementer.md", BUILD),
        (b".temper/charters/reviewer.md", REVIEW),
    ]);
    assert_eq!(names(&mut d), [Box::from(b"change".as_slice())]);
    let task = d.work(
        &Way::project("change"),
        Ask::words("Improve the first example").file("examples/first.md", "A clear example.\n"),
    );
    d.run_until_quiet();
    let view = d.task(task);
    assert!(view.done, "the change ended done: {:?}", view.result);
    assert_eq!(d.file(b"main", b"examples/first.md").as_deref(), Some(b"A clear example.\n".as_slice()));
    let reviews =
        d.children(task).into_iter().filter(|child| d.task(*child).agent.as_deref() == Some(b"reviewer".as_slice()));
    assert_eq!(reviews.count(), 1, "the way's one review was asked");
}
