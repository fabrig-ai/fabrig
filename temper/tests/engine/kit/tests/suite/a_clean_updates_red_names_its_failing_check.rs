//! A change taken up to a moved main whose CI then fails is repaired, and its repair names the check that failed.
//!
//! A port of `repair_cause.rs`'s `a_clean_updates_red_names_its_check_and_no_conflict`. The port drops the brief's
//! sections and their order, the preserve rule's words and the checks-read that comes back empty
//! (`a_clean_updates_red_with_no_check_read_says_so`) and the conflict's words (`a_resolutions_words_say_conflict`)
//! stay: they read the run's brief, which the kit does not look at. It tells what the person sees: the repair task's
//! words name the failed check and say the red follows a clean update, and the change goes on to land once the
//! repair's head passes.
use temper_engine_kit::{Ask, CHANGE, deploy};

#[test]
fn a_clean_updates_red_names_its_failing_check() {
    let mut d = deploy();
    d.hold_landings(true);
    let change = d.work(&CHANGE, Ask::words("Add a file").file("first.md", "one"));
    d.run_until_quiet();
    {
        let world = d.world();
        skein_fake_forge_domain::advance(
            &mut world.fake,
            &world.fake_env,
            b"org/repo",
            b"main",
            b"other.md",
            b"base",
            1,
        )
        .expect("the owner advances main");
    }
    d.ci_fails(change, 1);
    d.hold_landings(false);
    d.run_until_quiet();
    let words = d.repair_words(change).expect("the update's red was repaired");
    let words = String::from_utf8_lossy(&words);
    assert!(words.starts_with("Repair CI at "), "the repair's words: {words}");
    assert!(
        words.contains(": build\nCI failed after a clean update from the base, and no merge conflict waits."),
        "{words}"
    );
    let view = d.task(change);
    assert!(view.done, "the change landed: {view:?}");
    assert_eq!(d.file(b"main", b"first.md").as_deref(), Some(b"one".as_slice()), "its file is in main");
}
