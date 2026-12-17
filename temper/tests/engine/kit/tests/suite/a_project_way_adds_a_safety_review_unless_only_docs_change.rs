//! A project's own way adds an advisory safety review to a change, unless only docs change.
//!
//! A port of `ways.rs`'s `a_way_adds_an_advisory_second_opinion_unless_only_docs_change`. The port drops the
//! landing of the way through a home editor's chat (the kit commits the files to main), the way policy's gate
//! numbers and names, the floor review's charter words, the merge and repair counts, and the lens line of the
//! safety run's words. It keeps what a person sees: the safety review is a child of the change for
//! `src/example.rs` and of none for `docs/example.md`, both land, and the safety verdict does not stop them.
use temper_engine_kit::{Act, Ask, D, Way, Who, deploy};

const WAYS: &[u8] = br#"offer = ["second-opinion"]
default = "second-opinion"
[[defaults.sets]]
name = "docs"
patterns = ["docs/**"]
[[defaults.rules]]
sets = ["docs"]
unless_only = true
gates = ["safety"]
[tasks.safety]
executor = { agent = "safety" }
contract = "verdict"
lens = "data safety"
advisory = true
"#;
const SECOND_OPINION: &[u8] = br#"headline = "Second opinion"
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

/// The ways of the change's tree that are reviews by the project's safety charter.
fn safety_reviews(d: &mut D, change: u64) -> usize {
    let children = d.children(change);
    children.into_iter().filter(|child| d.task(*child).agent.as_deref() == Some(b"safety".as_slice())).count()
}

#[test]
fn a_project_way_adds_a_safety_review_unless_only_docs_change() {
    let mut d = deploy();
    d.add_way(&[
        (b".temper/ways.toml", WAYS),
        (b".temper/ways/second-opinion.toml", SECOND_OPINION),
        (b".temper/charters/implementer.md", BUILD),
        (b".temper/charters/safety.md", SAFETY),
    ]);
    d.script_as("safety", "reviewer");
    let way = Way::project("second-opinion");
    for (path, reviewed) in [("src/example.rs", true), ("docs/example.md", false)] {
        if reviewed {
            d.next(Who::Charter("safety"), Act::Verdict { pass: false, words: "Please add a data retention check." });
        }
        let change = d.work(&way, Ask::words("Improve the example").file(path, "An improved example.\n"));
        d.run_until_quiet();
        let view = d.task(change);
        assert!(view.done, "the change for {path} ended done: {:?}", view.result);
        assert_eq!(d.file(b"main", path.as_bytes()).as_deref(), Some(b"An improved example.\n".as_slice()));
        assert_eq!(safety_reviews(&mut d, change), usize::from(reviewed), "the safety reviews of {path}");
    }
}
