//! Upgrade power losses across drawn moments.

#[test]
#[ignore = "some draws see the stock policy's warm executors as an unnamed release edit to Policy(1); repair after goal 41435 lands"]
fn drawn_power_losses_during_an_upgrade_keep_the_history_and_continue_the_story() {
    let calibration = temper_one_process_world::upgrade::story::calibrate_power_loss();
    for seed in 1..=4 {
        calibration.drawn_power_loss(seed);
    }
}
