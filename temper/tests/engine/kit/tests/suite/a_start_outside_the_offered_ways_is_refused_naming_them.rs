//! A start in a way the project does not offer, or in a way that takes code with none handed in, is refused in
//! words that name the offers or the missing branch; no work is made.
//! A port of `roots.rs`'s `a_project_without_a_startable_way_names_its_own_offers`.
//!
//! The port drops the start with no way named in a project with no default (`a_start_refusal_names_the_project_and_its_offers`
//! of the ways crate tells it) and the raw creation of an agent task, which the party-batch tests keep.
use temper_engine_kit::{Ask, LAND, Way, deploy};

const BUILD: &[u8] = b"+++\nsettings = 'implementer'\n+++\nBuild the examples.\n";
const REVIEW: &[u8] = b"+++\nsettings = 'reviewer'\n+++\nReview the examples.\n";

#[test]
fn a_start_outside_the_offered_ways_is_refused_naming_them() {
    let mut d = deploy();
    let why = d.try_work(&LAND, Ask::words("Hand it in")).expect_err("land takes a branch");
    assert_eq!(why, "way `land` lands code you hand in: give --from BRANCH");
    let change = temper_engine_domain_world::starting::words_documents_way(b"change");
    d.add_way(&[
        (b".temper/ways.toml", b"offer = ['change']\n"),
        (b".temper/ways/change.toml", change.as_bytes()),
        (b".temper/charters/implementer.md", BUILD),
        (b".temper/charters/reviewer.md", REVIEW),
    ]);
    for way in [Way::project("fast"), LAND] {
        let why = d.try_work(&way, Ask::words("Read the examples")).expect_err("the way is not offered");
        assert!(why.contains(&format!("way `{}` isn't offered in", way.name)), "{why}");
        assert!(why.ends_with("; it offers change"), "{why}");
    }
    let task = d.try_work(&Way::project("change"), Ask::words("Read the examples")).expect("change is offered");
    assert_eq!(d.task(task).recipe.as_deref(), Some(b"change".as_slice()));
}
