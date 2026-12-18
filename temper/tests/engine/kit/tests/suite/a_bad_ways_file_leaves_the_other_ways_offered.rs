//! A way file with a fault is named with its fault and drawn no path, and the other ways are still drawn.
//! A port of `ways.rs`'s `a_bad_ways_file_does_not_hide_the_other_paths`.
//!
//! The port drops the home's landing of the stock files through a chat and the hotfix of the gallery: the home
//! offers two ways it holds and a third in the batch, which has an unknown key. It keeps what a person
//! sees of the preview: the two good ways are drawn, the bad one is named with its fault, the batch has no fault
//! of its own, and nothing is saved.
use temper_engine_kit::{D, deploy};

const OFFER: &[u8] = b"offer = ['change', 'milestone']\ndefault = 'change'\n";
const HOTFIX: &[u8] = b"extra = true\nheadline = 'Hotfix'\nstart = 'change'\n[tasks.change]\nexecutor = 'change'\nproducer = 'build'\n[tasks.build]\nexecutor = { agent = 'implementer' }\ncontract = 'change'\n";
const BUILD: &[u8] = b"+++\nsettings = 'implementer'\n+++\nBuild the examples as described in this project.\n";
const REVIEW: &[u8] = b"+++\nsettings = 'reviewer'\n+++\nReview the examples against this project's requirements.\n";
const GOAL: &[u8] = b"+++\nsettings = 'goal'\n+++\nPlan the examples and delegate the updates.\n";

fn home() -> D {
    let mut d = deploy();
    let change = temper_engine_domain_world::starting::words_documents_way(b"change");
    let milestone = temper_engine_domain_world::starting::words_documents_way(b"milestone");
    d.add_way(&[
        (b".temper/ways.toml", OFFER),
        (b".temper/ways/change.toml", change.as_bytes()),
        (b".temper/ways/milestone.toml", milestone.as_bytes()),
        (b".temper/charters/implementer.md", BUILD),
        (b".temper/charters/reviewer.md", REVIEW),
        (b".temper/charters/goal.md", GOAL),
    ]);
    d
}

#[test]
fn a_bad_ways_file_leaves_the_other_ways_offered() {
    let mut d = home();
    let preview = d.preview_ways(&["change", "milestone", "hotfix"], None, &[(".temper/ways/hotfix.toml", HOTFIX)]);
    let [change, milestone, hotfix] = preview.ways.as_slice() else { panic!("three offered rows: {preview:?}") };
    assert!(change.drawn && milestone.drawn, "the good ways are drawn");
    assert!(!hotfix.drawn, "the bad way is not");
    assert_eq!(hotfix.faults, [".temper/ways/hotfix.toml:1: unknown key `extra`"]);
    assert!(preview.faults.is_empty(), "the batch has no fault of its own: {:?}", preview.faults);
    assert_eq!(d.ways().offered.len(), 2, "the preview saved nothing");
}
