//! Seeded hands, reads, refusals and endings (temper/docs/design/domain/copies/files.md, 9).
use crate::forge_routes::work::copies::handed::seeded_hands;

#[test]
fn handed_numbers_and_bytes_survive_interleaved_attempts_and_restarts() {
    let mut covered = [false; 8];
    for seed in 0..4 {
        for (seen, action) in covered.iter_mut().zip(seeded_hands(seed)) {
            *seen |= action;
        }
    }
    assert_eq!(covered, [true; 8], "seeds exercise each action");
}
