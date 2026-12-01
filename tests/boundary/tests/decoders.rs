//! Scratch hearth trees checked against small decoder inventories (tools/repository-step/design.md, 3).

use fabrig_boundary::decoders::{
    Row, every_decoder_has_a_seeded_sweep_that_exists, every_fuzzy_file_is_a_row_or_a_domain_reference,
    every_machine_crate_has_a_world_with_a_sweep, every_sweep_names_the_corpus_its_row_says,
};
use fabrig_boundary::snapshot::Snapshot;
use skein_scratch::Scratch;
use std::fs;

const MESSAGES: Row =
    Row { decoder: "messages", world: "wire", file: "messages.rs", corpus: Some("corpus::"), session: "fixture" };
const MESSAGES_FILE: &str = "tests/wire/tests/suite/fuzzy/messages.rs";
const CORPUS_SWEEP: &str = "#[test]\nfn sweep() { corpus::samples(); }\n";
const SWEEP: &str = "#[test]\nfn sweep() {}\n";
const MACHINE_MANIFEST: &str = "crates/hearth-protocol-wire/Cargo.toml";

fn scratch(files: &[(&str, &str)]) -> Scratch {
    let tree = Scratch::new("boundary-decoders");
    for (name, source) in files {
        let path = tree.path().join("hearth").join(name);
        fs::create_dir_all(path.parent().expect("fixture directory")).expect("create fixture directory");
        fs::write(path, source).expect("write fixture file");
    }
    tree
}

#[test]
fn a_complete_inventory_passes_all_four_rules() {
    let tree = scratch(&[
        (MESSAGES_FILE, CORPUS_SWEEP),
        ("tests/builder/tests/simulated/fuzzy/inputs.rs", SWEEP),
        ("tests/builder/tests/simulated/fuzzy/memory.rs", SWEEP),
        (MACHINE_MANIFEST, ""),
    ]);
    let snapshot = Snapshot::walked(tree.path()).expect("list fixture");
    let rows = [
        MESSAGES,
        Row { decoder: "build inputs", world: "builder", file: "inputs.rs", corpus: None, session: "fixture" },
    ];
    let domain_references = [("builder", "memory.rs")];

    every_decoder_has_a_seeded_sweep_that_exists(&snapshot, &rows).expect("each row has a sweep");
    every_fuzzy_file_is_a_row_or_a_domain_reference(&snapshot, &rows, &domain_references)
        .expect("all sweeps are listed");
    every_machine_crate_has_a_world_with_a_sweep(&snapshot, &rows).expect("each machine has a world");
    every_sweep_names_the_corpus_its_row_says(&snapshot, &rows).expect("each corpus is named");
}

#[test]
fn a_sweep_without_a_test_names_its_decoder_and_file() {
    let tree = scratch(&[(MESSAGES_FILE, "fn helper() {}\n")]);
    let error = every_decoder_has_a_seeded_sweep_that_exists(
        &Snapshot::walked(tree.path()).expect("list fixture"),
        &[MESSAGES],
    )
    .expect_err("no test");
    assert_eq!(error, "messages: messages.rs has no seeded sweep");
}

#[test]
fn an_unlisted_fuzzy_file_names_its_world_and_file() {
    let tree = scratch(&[("tests/wire/tests/suite/fuzzy/extra.rs", SWEEP)]);
    let error = every_fuzzy_file_is_a_row_or_a_domain_reference(
        &Snapshot::walked(tree.path()).expect("list fixture"),
        &[MESSAGES],
        &[],
    )
    .expect_err("the extra file is unlisted");
    assert_eq!(error, "wire/extra.rs is absent from the inventory");
}

#[test]
fn a_machine_without_a_world_names_its_crate() {
    let tree = scratch(&[("crates/hearth-protocol-other/Cargo.toml", "")]);
    let error = every_machine_crate_has_a_world_with_a_sweep(
        &Snapshot::walked(tree.path()).expect("list fixture"),
        &[MESSAGES],
    )
    .expect_err("the other machine has no decoder world");
    assert_eq!(error, "hearth-protocol-other has no decoder world");
}

#[test]
fn a_sweep_not_naming_its_corpus_is_refused() {
    let tree = scratch(&[(MESSAGES_FILE, SWEEP)]);
    let error =
        every_sweep_names_the_corpus_its_row_says(&Snapshot::walked(tree.path()).expect("list fixture"), &[MESSAGES])
            .expect_err("no corpus reference");
    assert_eq!(error, "messages: messages.rs does not name corpus::");
}

#[test]
fn render_sweeps_can_stay_out_of_the_inventory() {
    let tree = scratch(&[("tests/render/tests/suite/fuzzy/entries.rs", SWEEP)]);
    every_fuzzy_file_is_a_row_or_a_domain_reference(&Snapshot::walked(tree.path()).expect("list fixture"), &[], &[])
        .expect("render is exempt");
}

#[test]
fn only_direct_entries_in_the_fuzzy_directory_are_sweeps() {
    let tree = scratch(&[
        (MESSAGES_FILE, SWEEP),
        ("tests/wire/tests/suite/fuzzy-extra/sibling.rs", SWEEP),
        ("tests/wire/tests/suite/fuzzy/nested/deeper.rs", SWEEP),
    ]);
    let snapshot = Snapshot::walked(tree.path()).expect("list fixture");
    every_fuzzy_file_is_a_row_or_a_domain_reference(&snapshot, &[MESSAGES], &[])
        .expect("only the listed sweep is a direct entry in fuzzy");
}
