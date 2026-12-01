use temper_worker_checkout_world::merges::documents;

#[test]
fn documents_prepare_resets_a_warm_copy_and_checks_reachability() {
    documents::prepares_a_plain_directory_and_resets_the_warm_copy();
}

#[test]
fn documents_settle_first_and_admit_ordered_edits_under_the_last_lease() {
    documents::waits_for_documents_and_admits_ordered_edits_under_the_last_lease();
}

#[test]
fn documents_bounds_refuse_the_entire_delivery() {
    documents::refuses_every_bound_before_even_a_repository_push();
}

#[test]
fn offered_documents_start_at_the_pin_and_save_under_an_absent_lease() {
    documents::offered_documents_fetch_at_the_pin_and_save_under_an_absent_lease();
}
