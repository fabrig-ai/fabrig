use temper_worker_checkout_world::merges::documents;

#[test]
fn seeded_documents_interleavings_keep_bounds_and_own_leases() {
    for seed in 0xd0c5_0000..0xd0c5_0040 {
        documents::interleaving(seed);
    }
}
