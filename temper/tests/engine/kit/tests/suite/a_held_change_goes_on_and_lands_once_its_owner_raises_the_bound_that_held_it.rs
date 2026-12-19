//! A change a forge bound holds names the bound and what it needs; a release that leaves the bound as it is
//! holds it again in the same words; once the owner raises the bound the change goes on by itself and lands,
//! with no restart and no release. One variant per bound a held change can wait on: `forge.holds` (the branches
//! the forge holds for its changes) and `forge.tasks` (the tasks the forge keeps watches for).
//! A port of `resource_admission/raises.rs`'s `a_holds_raise_resumes_held_work_without_restart` and
//! `a_tasks_raise_resumes_held_work_without_restart`, and of `resource_admission.rs`'s
//! `releasing_an_initial_admission_hold_rechecks_the_same_bound`. `an_entries_raise_resumes_held_work_without_restart`
//! stays in the world: a full outbox holds nothing a page shows.
//!
//! The port drops the hold's configured and needed figures as rows and the scripted chat's own watches: the
//! bound is cut to one, so the change asked second is held; it reads the hold's words, the page's phase, the
//! forge's pulls and the files in main.
use jig_domain_core::documents::PhaseLine;
use temper_engine_kit::{Act, Ask, CHANGE, D, Who, deploy_with};

/// The hold's words up to where they say how long it has lasted, and its revision.
#[track_caller]
fn held(d: &mut D, change: u64) -> (String, u64) {
    let view = d.task(change);
    let PhaseLine::Held { revision, .. } = view.phase else { panic!("the change is held: {view:?}") };
    let words = String::from_utf8_lossy(&view.hold.expect("the held change's words")).into_owned();
    (words.split(" Held since").next().unwrap_or_default().to_owned(), revision)
}

/// A bound cut to one holds the change asked second; the owner raises it and the change goes on and lands.
/// `first` is what the first change does by then: `Some` where it lands too, `None` where it still waits.
fn story(member: &str, lands_first: bool) {
    let mut d = deploy_with(|limits| match member {
        "forge.holds" => limits.forge_holds = Some(1),
        _ => limits.forge_tasks = Some(1),
    });
    if !lands_first {
        // The first change waits on its review, keeping the bound's only place.
        d.next(Who::Charter("reviewer"), Act::Wait);
    }
    let first = d.work(&CHANGE, Ask::words("First fix").file("first.md", "first"));
    d.run_until_quiet();
    let second = d.work(&CHANGE, Ask::words("Second fix").file("second.md", "second"));
    d.run_until_quiet();
    let (words, revision) = held(&mut d, second);
    assert!(words.contains(&format!("{member} is 1, and this needs 2")), "the hold names the bound: {words}");
    assert!(
        words.ends_with("This goes on by itself once room frees or the limit rises."),
        "the hold says how it goes on: {words}"
    );
    assert_eq!(d.file(b"main", b"second.md"), None, "nothing landed");
    // A release leaves the bound where it was: the change meets it again, in the same words.
    d.release(second);
    d.run_until_quiet();
    let (again, later) = held(&mut d, second);
    assert_eq!(again, words, "the same bound, the same account");
    assert!(later > revision, "the release was heard: revision {revision} then {later}");
    d.raise_limit(member, 4);
    d.run_until_quiet();
    let view = d.task(second);
    assert!(view.hold.is_none() && view.done, "the raise let the change go on and land: {view:?}");
    assert_eq!(d.file(b"main", b"second.md").as_deref(), Some(b"second".as_slice()));
    let kept = d.task(first);
    if lands_first {
        assert!(kept.done, "the raise let the change that waited on the bound land too: {kept:?}");
        assert_eq!(d.file(b"main", b"first.md").as_deref(), Some(b"first".as_slice()));
    } else {
        assert!(!kept.done, "no room freed; the first change still waits on its review: {kept:?}");
        assert_eq!(d.file(b"main", b"first.md"), None);
    }
    d.close();
}

#[test]
fn a_holds_raise_lets_the_held_change_go_on_and_land() {
    story("forge.holds", false);
}

#[test]
fn a_tasks_raise_lets_the_held_change_go_on_and_land() {
    story("forge.tasks", true);
}
