use temper_one_process_world::fixtures::ctl_chat::history::{self, Case};

#[test]
fn a_cold_ctl_read_keeps_the_reply_and_waiting_across_a_provider_rebind() {
    temper_one_process_world::fixtures::ctl_chat::cold_read();
}

#[test]
fn a_settled_chat_reads_whole_after_restart_without_calling_the_model() {
    history::run(Case::Settled);
}

#[test]
fn a_chat_restarts_its_claimed_third_run_with_the_full_context() {
    history::run(Case::Claimed);
}

#[test]
fn the_box_store_opening_keeps_settled_and_interrupted_chats_whole() {
    history::run(Case::BoxStore);
}

#[test]
fn a_second_termination_signal_aborts_the_chat_and_its_retry_keeps_context() {
    history::run(Case::Aborted);
}

#[test]
fn a_chat_committed_before_power_loss_reopens_without_calling_the_model() {
    history::run(Case::PowerLoss);
}
