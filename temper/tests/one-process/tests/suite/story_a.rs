//! Story A's landed change read across a crash in the composed world. The welcome-to-CSV walk is the
//! playground world's `walk::story_a_walks_from_the_welcome_to_the_csv_change_landed`.
use skein_world::domain::Verdict;
use temper_one_process_world::{fixtures, world};

#[test]
fn a_landed_change_is_found_after_a_crash_of_every_process() {
    let outcome = world::restart_landed_change(fixtures::calm(fixtures::SEED));
    assert_eq!(outcome.verdict, Verdict::Passed);
    assert_eq!(outcome.restarts, 1, "the landed task was read after one crash");
    assert!(outcome.drained);
}
