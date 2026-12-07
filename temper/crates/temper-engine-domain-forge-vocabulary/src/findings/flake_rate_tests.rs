use super::flake_trials;

#[test]
fn wilson_counts_match_the_clean_trials_cutoff() {
    // The design's examples, plus 5/50 and 20/200 at the same rate but
    // different history lengths, and 5/100 at a lower rate.
    for (failed, opportunities, count) in [
        (1, 2, 31),
        (10, 100, 53),
        (33, 100, 11),
        (1, 1, 13),
        (5, 50, 68),
        (20, 200, 45),
        (5, 100, 138),
        (u32::MAX / 2 + 1, u32::MAX, 5),
    ] {
        assert_eq!(flake_trials(failed, opportunities), Some(count), "{failed} of {opportunities}");
    }
}

#[test]
fn without_opportunities_the_trial_count_is_unknown() {
    assert_eq!(flake_trials(0, 0), None);
}

#[test]
fn a_trial_count_beyond_u32_saturates() {
    assert_eq!(flake_trials(1, u32::MAX), Some(u32::MAX));
}
