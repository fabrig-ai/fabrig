use temper_worker_checkout_world::merges::chat;

#[test]
fn seeded_hands_keep_piece_order_acknowledgment_and_bounds_across_restarts() {
    for seed in 0xf11e_0000..0xf11e_0040 {
        chat::interleaving(seed);
    }
}
