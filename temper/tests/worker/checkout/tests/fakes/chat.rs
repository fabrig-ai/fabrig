use temper_worker_checkout_world::merges::chat;

#[test]
fn a_warm_checkout_installs_waiting_files_and_waits_for_the_tell() {
    chat::prepares_waiting_files_in_a_warm_checkout_and_waits_for_the_tell();
}

#[test]
fn a_missing_file_skips_but_a_failed_piece_fails_prepare() {
    chat::a_missing_file_skips_but_a_failed_piece_fails_prepare();
}

#[test]
fn step_seven_hands_in_byte_order_and_reports_what_stays() {
    chat::hands_in_byte_order_and_reports_only_the_first_sixteen_left();
}

#[test]
fn a_refusal_leaves_the_file_and_no_answer_stops_entirely() {
    chat::a_refusal_leaves_the_file_and_no_answer_stops_entirely();
}
