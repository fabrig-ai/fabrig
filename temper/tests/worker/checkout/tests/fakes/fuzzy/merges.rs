use temper_worker_checkout_world::merges::{self, Case};

#[test]
fn seeded_merge_worlds_preserve_complete_trees_and_parent_graphs() {
    for seed in 0..128 {
        let cases = [
            Case::Clean,
            Case::Conflict,
            Case::PastTheBound,
            Case::Unchanged,
            Case::Moved,
            Case::Ambiguous,
            Case::Saved,
        ];
        let case = cases[usize::try_from(seed % 7).expect("small case index")];
        let report = merges::run(seed, case, 8);
        assert!(report.dropped.is_empty(), "seed {seed}: a pushed merge left {:?} at the base", report.dropped);
    }
    let report = merges::dropped_base_addition(0, 8);
    assert!(report.dropped.is_empty(), "retry pushed a dropped change: {:?}", report.dropped);
}
