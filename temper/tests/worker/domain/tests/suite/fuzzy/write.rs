use temper_worker_domain_world::whole::write::{self, Publication};

#[test]
fn seeded_publications_keep_the_ref_through_collisions_and_lost_replies() {
    for seed in 0..8 {
        for case in [Publication::Collision, Publication::LostAfterCollision, Publication::LostAfterCreate] {
            let run = || write::publication(seed, case, std::convert::identity, |_, done| done).expect("world checks");
            assert_eq!(run(), run(), "seed {seed}, case {case:?}");
        }
    }
}
