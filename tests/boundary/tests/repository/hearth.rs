//! The repository step's hearth checks (tools/repository-step/design.md, 3).

use fabrig_boundary::decoders::{self, DOMAIN_REFERENCES, ROWS};
use skein_scratch::paths;
use std::path::PathBuf;

fn hearth() -> PathBuf {
    paths::workspace().join("hearth")
}

#[test]
fn every_decoder_has_a_seeded_sweep_that_exists() {
    decoders::every_decoder_has_a_seeded_sweep_that_exists(&hearth(), ROWS).expect("each decoder has a sweep");
}

#[test]
fn every_fuzzy_file_is_a_row_or_a_domain_reference() {
    decoders::every_fuzzy_file_is_a_row_or_a_domain_reference(&hearth(), ROWS, DOMAIN_REFERENCES)
        .expect("each fuzzy file is accounted for");
}

#[test]
fn every_machine_crate_has_a_world_with_a_sweep() {
    decoders::every_machine_crate_has_a_world_with_a_sweep(&hearth(), ROWS).expect("each machine has a world");
}

#[test]
fn every_sweep_names_the_corpus_its_row_says() {
    decoders::every_sweep_names_the_corpus_its_row_says(&hearth(), ROWS).expect("each corpus is named");
}
