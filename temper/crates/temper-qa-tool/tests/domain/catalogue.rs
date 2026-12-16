//! Setup directories under the caller's repository root (temper/docs/design/testing/qa/kinds.md, 7).
use skein_scratch::{Scratch, paths};
use temper_qa_tool::{SETUPS, setup};

#[test]
fn finds_turn_landing_under_the_workspace() {
    let root = paths::workspace();
    let directory = setup(&root, "turn-landing").expect("turn-landing setup");
    assert_eq!(directory, root.join("temper/crates/temper-qa-tool/setups/turn-landing"));
    assert!(directory.is_dir());
}

#[test]
fn names_the_missing_setup_and_its_directory() {
    let scratch = Scratch::new("qa-catalogue");
    let name = "turn-landing";
    let directory = scratch.path().join(SETUPS).join(name);
    let refusal = setup(scratch.path(), name).expect_err("setup missing under the scratch root");
    assert!(refusal.0.contains(name), "{refusal}");
    assert!(refusal.0.contains(&directory.display().to_string()), "{refusal}");
}
