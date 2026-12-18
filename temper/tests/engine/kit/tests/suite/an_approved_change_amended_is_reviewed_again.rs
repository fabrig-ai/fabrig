//! A change whose review approved it, and which waits to land, is amended: its review is asked again at the
//! same head, reading the amended words, and the change lands once that review approves.
//! A port of `amended_review.rs`'s `an_approved_review_is_asked_again_after_the_change_is_amended`.
//!
//! The port holds the landings (the operator's setting) where the original waits on a person's approval, and
//! reviews by a project way's own gate: the stock way's named review spends its allowance on an amendment and
//! holds, which is another story. It drops the review's pinned head, its spec revision and gate number, and the
//! verdict rows: it reads the reviews the change asks, the words the second one was told, and the file in main.
//! `a_review_running_during_amendment_finishes_at_its_old_revision` stays, as it races the amendment against a
//! running review.
use temper_engine_kit::{Ask, D, Way, Who, deploy};

const WAYS: &[u8] = br#"offer = ["reviewed"]
default = "reviewed"
[[defaults.sets]]
name = "everything"
patterns = ["**"]
[[defaults.rules]]
sets = ["everything"]
gates = ["safety"]
[tasks.safety]
executor = { agent = "safety" }
contract = "verdict"
lens = "data safety"
"#;
const REVIEWED: &[u8] = br#"headline = "Reviewed"
start = "change"
[tasks.change]
executor = "change"
producer = "build"
[tasks.build]
executor = { agent = "implementer" }
contract = "change"
"#;
const BUILD: &[u8] = b"+++\nsettings = 'implementer'\n+++\nBuild the examples as described in this project.\n";
const SAFETY: &[u8] = b"+++\nsettings = 'reviewer'\n+++\nReview changes to how this project handles data.\n";

fn reviews(d: &mut D, change: u64) -> usize {
    let children = d.children(change);
    children.into_iter().filter(|child| d.task(*child).agent.as_deref() == Some(b"safety".as_slice())).count()
}

#[test]
fn an_approved_change_amended_is_reviewed_again() {
    let mut d = deploy();
    d.add_way(&[
        (b".temper/ways.toml", WAYS),
        (b".temper/ways/reviewed.toml", REVIEWED),
        (b".temper/charters/implementer.md", BUILD),
        (b".temper/charters/safety.md", SAFETY),
    ]);
    d.script_as("safety", "reviewer");
    d.hold_landings(true);
    let change = d.work(&Way::project("reviewed"), Ask::words("Review the API").file("api.md", "words"));
    d.run_until_quiet();
    assert_eq!(reviews(&mut d, change), 1, "the change was reviewed once");
    assert_eq!(d.file(b"main", b"api.md"), None, "the held landing waits");
    d.amend(change, "Review the CLI too");
    d.run_until_quiet();
    assert_eq!(reviews(&mut d, change), 2, "the amendment asked the review again");
    let words = b"Review the CLI too";
    let told = d.told(Who::Charter("safety"));
    assert!(told.iter().any(|one| one.windows(words.len()).any(|part| part == words)), "the new review reads it");
    assert_eq!(d.file(b"main", b"api.md"), None, "the landing still waits");
    d.hold_landings(false);
    d.run_until_quiet();
    assert!(d.task(change).done, "the change ended done");
    assert_eq!(d.file(b"main", b"api.md").as_deref(), Some(b"words".as_slice()));
}
