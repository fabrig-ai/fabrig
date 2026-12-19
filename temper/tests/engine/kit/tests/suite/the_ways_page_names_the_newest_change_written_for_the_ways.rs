//! The ways page marks the change written for the ways while it lives, in the page already open: it is named when
//! opened and unmarked when cancelled, an ordinary change is not marked, and of two written changes the newest is
//! the one named.
//! A port of `written.rs`'s `a_written_change_marks_ways_on_admission_and_cancellation` and
//! `own_ways_name_only_the_newest_written_change`.
//!
//! The port starts the second part from the ways a first write landed, where the world installs them whole.
use temper_engine_kit::{Ask, LAND, NeedKind, Writing, deploy_writing};

const OFFER: &[&str] = &["land", "change"];
const CHANGE_PATH: &str = ".temper/ways/change.toml";

#[test]
fn the_ways_page_names_the_newest_change_written_for_the_ways() {
    let mut d = deploy_writing();
    let owner = d.owner();
    let (mut watch, page) = d.watch_ways();
    assert!(!page.own_ways, "the home keeps no ways of its own");
    assert_eq!(page.writing, None);

    // A change written for the first ways is named when it opens, and not once it is cancelled.
    let cancelled = d.write_ways(OFFER, Some("change"), &[]);
    let page = d.ways_redrawn(&mut watch);
    assert_eq!(page.writing, Some(Writing { task: cancelled, title: "Add .temper/ with your ways".into() }));
    assert!(!page.own_ways, "opening a change does not install its files");
    d.cancel(cancelled);
    let page = d.ways_redrawn(&mut watch);
    assert_eq!(page.writing, None);
    assert!(!page.own_ways);

    // Written again, and landed with the owner's sign-off, the ways are the home's own.
    let first = d.write_ways(OFFER, Some("change"), &[]);
    d.run_until_quiet();
    let needs = d.needs();
    let need = needs.iter().find(|need| need.task != first && need.kind == NeedKind::Card).expect("the sign-off");
    d.sign_off(owner, need).expect("the owner signs off");
    d.run_until_quiet();
    assert!(d.task(first).done, "the first write landed");

    // An ordinary change that lives is not a written one.
    d.hand_in(b"docs/pushed", "docs/example.md", "Corrected");
    let ordinary = d.work(&LAND, Ask::words("Ordinary change").from("docs/pushed", None));
    let page = d.ways();
    assert!(page.own_ways);
    assert_eq!(page.writing, None, "task {ordinary} lives but is no written change");

    // Two written changes live: the page names the newer.
    let stock = d.file(b"main", CHANGE_PATH.as_bytes()).expect("the ways the first write landed");
    let note = [String::from_utf8_lossy(&stock).into_owned(), "\n# Project note\n".to_string()].concat();
    let edit = [(CHANGE_PATH, note.as_str())];
    let (mut watch, _) = d.watch_ways();
    let older = d.write_ways(OFFER, Some("change"), &edit);
    let page = d.ways_redrawn(&mut watch);
    assert_eq!(page.writing, Some(Writing { task: older, title: "Change how work runs".into() }));
    let newer = d.write_ways(OFFER, Some("change"), &edit);
    assert!(newer > older);
    let page = d.ways_redrawn(&mut watch);
    assert!(page.own_ways);
    assert_eq!(page.writing, Some(Writing { task: newer, title: "Change how work runs".into() }));
    assert!(!d.task(older).done && !d.task(newer).done, "both written changes live");
}
