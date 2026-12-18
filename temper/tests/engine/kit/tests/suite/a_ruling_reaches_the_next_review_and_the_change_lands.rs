//! A repair's question reaches the person; their answer is a ruling that the next review reads, and the change
//! lands. A port of `rulings.rs`'s `a_repair_answer_reaches_the_next_review_and_approval_merges`.
//!
//! The project way reviews every head by its own safety gate (the stock change way reviews once and lands after
//! its repair). The port has the person answer in place of the original's requester, and drops the ruling's
//! exact assembled spec, the second repair's copy of it, the restart variant and the merge count.
use jig_domain_core::documents::PhaseLine;
use temper_engine_kit::{Act, Ask, Way, Who, deploy};

const WAYS: &[u8] = br#"offer = ["ruled"]
default = "ruled"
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
const RULED: &[u8] = br#"headline = "Ruled"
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

#[test]
fn a_ruling_reaches_the_next_review_and_the_change_lands() {
    let mut d = deploy();
    d.add_way(&[
        (b".temper/ways.toml", WAYS),
        (b".temper/ways/ruled.toml", RULED),
        (b".temper/charters/implementer.md", BUILD),
        (b".temper/charters/safety.md", SAFETY),
    ]);
    d.script_as("safety", "reviewer");
    d.next(Who::Charter("safety"), Act::Verdict { pass: false, words: "Restore the other line" });
    d.next(Who::Charter("implementer"), Act::Deliver(vec![("added.md", "one")]));
    d.next(Who::Charter("implementer"), Act::Ask("Keep both lines?"));
    let change = d.work(&Way::project("ruled"), Ask::words("Add a file").file("added.md", "one"));
    d.run_until_quiet();
    let needs = d.needs();
    let [need] = needs.as_slice() else { panic!("the repair's question waits for the person: {needs:?}") };
    assert!(need.words.ends_with(b"Keep both lines?"), "{:?}", String::from_utf8_lossy(&need.words));
    d.answer(need, "Keep both lines");
    d.run_until_quiet();
    let ruling = b"Answer: Keep both lines";
    let reviews = d.told(Who::Charter("safety"));
    assert!(
        reviews.iter().any(|words| words.windows(ruling.len()).any(|part| part == ruling)),
        "the next review reads the ruling: {:?}",
        reviews.iter().map(|words| String::from_utf8_lossy(words).into_owned()).collect::<Vec<_>>()
    );
    let view = d.task(change);
    assert!(matches!(view.phase, PhaseLine::Ended) && view.done, "the change ended done: {:?}", view.phase);
    assert_eq!(d.file(b"main", b"added.md").as_deref(), Some(b"one".as_slice()));
}
