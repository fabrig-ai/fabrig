//! The repository step's hearth checks (tools/repository-step/design.md, 3).

use fabrig_boundary::decoders::{self, DOMAIN_REFERENCES, ROWS};

use super::support::snapshot;

#[test]
fn every_decoder_has_a_seeded_sweep_that_exists() {
    decoders::every_decoder_has_a_seeded_sweep_that_exists(snapshot(), ROWS).expect("each decoder has a sweep");
}

#[test]
fn every_fuzzy_file_is_a_row_or_a_domain_reference() {
    decoders::every_fuzzy_file_is_a_row_or_a_domain_reference(snapshot(), ROWS, DOMAIN_REFERENCES)
        .expect("each fuzzy file is accounted for");
}

#[test]
fn every_machine_crate_has_a_world_with_a_sweep() {
    decoders::every_machine_crate_has_a_world_with_a_sweep(snapshot(), ROWS).expect("each machine has a world");
}

#[test]
fn every_sweep_names_the_corpus_its_row_says() {
    decoders::every_sweep_names_the_corpus_its_row_says(snapshot(), ROWS).expect("each corpus is named");
}
