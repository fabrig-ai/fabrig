use temper_worker_domain_world::whole::chat;

#[test]
fn smith_waits_for_the_tell_and_hands_after_both_saves() {
    chat::starts_after_the_tell_and_hands_after_both_saves();
}

#[test]
fn a_landed_delivery_still_hands_files_but_does_not_save_again() {
    chat::a_landed_delivery_still_hands_files_but_does_not_save_again();
}

#[test]
fn invalid_file_directory_names_are_refused_and_absence_is_unchanged() {
    chat::invalid_file_directory_names_are_refused_and_absence_is_unchanged();
}
