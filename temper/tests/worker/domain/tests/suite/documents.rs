use temper_worker_domain_world::whole::documents;

#[test]
fn documents_only_delivery_names_its_commit_and_unchanged_is_nothing() {
    documents::delivered_without_repository_changes_and_then_nothing();
}

#[test]
fn invalid_documents_are_refused_in_delivery_and_explained_at_park() {
    documents::refuses_bounds_and_reports_the_end_outcome();
}

#[test]
fn writable_documents_are_saved_at_park_without_repository_resume() {
    documents::end_saves_even_without_repository_resume();
}

#[test]
fn smith_refuses_a_read_only_documents_write_and_never_saves_it() {
    documents::read_only_mount_refuses_writes_in_smith_and_is_not_saved();
}

#[test]
fn a_documents_ref_moved_by_another_writer_makes_delivery_stale() {
    documents::an_outside_ref_move_ends_a_delivery_stale();
}

#[test]
fn a_lost_documents_settlement_answer_is_retried_before_push_or_reply() {
    documents::a_lost_settlement_reply_retries_before_repositories_or_smith();
}

#[test]
fn an_unadmitted_documents_settlement_fails_delivery_and_saved() {
    documents::an_unadmitted_settlement_cannot_report_a_delivery_or_an_end_save();
}

#[test]
fn an_expired_save_settles_an_admitted_documents_write_before_refusing_the_next_repository() {
    documents::save_settles_documents_before_refusing_the_expired_repository();
}

#[test]
fn a_documents_push_failure_is_told_and_saved_with_its_reason() {
    documents::a_failed_push_is_told_and_saved_with_its_reason();
}
