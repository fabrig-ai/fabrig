use temper_worker_checkout_world::merges;

#[test]
fn a_change_deletes_and_moves_files_from_a_pushed_merge() {
    merges::deletes_and_moves_from_a_pushed_merge();
}

#[test]
fn a_saved_merge_still_guards_what_its_second_parent_added() {
    merges::deleting_a_saved_merges_addition_refuses_delivery();
}
