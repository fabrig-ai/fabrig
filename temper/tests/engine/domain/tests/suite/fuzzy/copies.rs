//! Accept races against deliveries, project revisions and closes (temper/docs/design/domain/copies/offers.md, 9).
use crate::forge_routes::seeded_copy_accepts;

#[test]
fn seeded_copy_accepts_only_open_the_kept_recipe_and_one_live_change() {
    let mut opened = false;
    let mut refused_stale = false;
    let mut refused_busy = false;
    for seed in 0..8 {
        let (open, stale, busy) = seeded_copy_accepts(seed);
        opened |= open;
        refused_stale |= stale;
        refused_busy |= busy;
    }
    assert!(opened && refused_stale && refused_busy, "the seeds exercised both freshness and one-in-flight");
}
