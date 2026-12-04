use temper_worker_domain_world::whole::write::{self, Delivery};

#[test]
fn write_jobs_overlay_and_deliver_only_as_a_fast_forward() {
    for case in
        [Delivery::Add, Delivery::Replace, Delivery::Identical, Delivery::MovedBeforePush, Delivery::RefusedByForge]
    {
        write::delivery(case).unwrap_or_else(|error| panic!("{case:?}: {error}"));
    }
}

#[test]
fn write_jobs_name_a_file_blocking_a_directory() {
    write::blocked_directory().expect("job failed with the path and did not push");
}

#[test]
fn write_jobs_refuse_malformed_requests_before_checkout() {
    let ways = (b".temper/ways.toml".as_slice(), b"valid path".as_slice());
    for files in [None, Some([].as_slice()), Some([ways, ways].as_slice())] {
        write::invalid_request(files).expect("invalid request");
    }
    for path in [
        b".temper/hooks/deliver".as_slice(),
        b"README.md",
        b".temper/ways/a/b.toml",
        b".temper/charters/x.txt",
        b".temper/ways/nul\0.toml",
    ] {
        write::invalid_request(Some(&[(path, b"out of scope")])).expect("invalid path");
    }
}

#[test]
fn write_jobs_require_one_writable_repository_at_the_expected_tip() {
    write::invalid_items().expect("worker answer and operator evidence name the condition");
}

#[test]
fn publish_ways_overlays_the_pin_and_creates_only_after_admission() {
    use write::Publication::{AdmissionLost, AtProposal, Denied, Fresh, Identical, MovedBase, Refused, WrongAnswer};
    for case in [Fresh, Identical, MovedBase, AtProposal, Denied, WrongAnswer, AdmissionLost, Refused] {
        let _receipt = write::publication(341, case, std::convert::identity, |_, done| done)
            .unwrap_or_else(|error| panic!("{case:?}: {error}"));
    }
}

#[test]
fn publish_ways_rejects_assignments_without_its_exact_authority() {
    write::invalid_publication().expect("publication workspace and paths are checked before checkout");
}
