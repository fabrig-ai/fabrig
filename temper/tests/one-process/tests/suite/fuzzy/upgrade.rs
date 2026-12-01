//! Upgrade power losses across drawn moments.

#[test]
fn drawn_power_losses_during_an_upgrade_keep_the_history_and_continue_the_story() {
    let calibration = temper_one_process_world::upgrade::story::calibrate_power_loss();
    for seed in 1..=4 {
        calibration.drawn_power_loss(seed);
    }
}
