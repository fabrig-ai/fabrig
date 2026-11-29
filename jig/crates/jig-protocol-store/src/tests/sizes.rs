//! Restart request bytes follow the store writer bounds (protocol/store/loads.md, 2).
use super::fixtures;
use crate::tasks_v13::Record as _;

#[test]
fn settings_value_includes_the_generated_model_names_and_replaced_values() {
    let domain = fixtures::CORE_LIMITS;
    let codec = crate::codec::settings::limits(&domain).unwrap();
    let names = crate::settings_v3::ModelName::encoded_bound(&codec).unwrap() * u64::from(jig_domain_tasks::MODELS) + 4;
    assert_eq!(
        u64::from(crate::sizes::settings_value(&domain).unwrap()),
        jig_domain_core_vocabulary::settings::revision_bound(&domain).unwrap() + 16 + names
    );
}

#[test]
fn fill_sizes_the_commit_edges_without_changing_the_snapshot_ceiling() {
    use crate::sizes::{Sizes, fill};

    const CEILING: u64 = 256; // A profile may snapshot before even one largest commit fits.
    let sizes = Sizes { key: 24, value: 1_000, ops: 5, commit: 2_048 };
    let mut kv = skein_kv::Limits { snapshot_after: CEILING, queued: 3, ..fixtures::store_limits().store };
    let expected = skein_kv::Limits {
        key: sizes.key,
        value: sizes.value,
        ops: sizes.ops,
        commit: sizes.commit,
        queued_bytes: 6_144, // Three queued 2,048-byte commits.
        segment: 4_096,      // Two such commits.
        chunk: 1_044,        // Key plus value and 20 bytes of framing (skein's data/kv.md, 5).
        ..kv
    };
    fill(&mut kv, &sizes).expect("small sizes fit");
    assert_eq!(kv, expected);
}

#[test]
fn restore_bytes_prices_two_rows_without_u32_truncation() {
    let mut limits = fixtures::store_limits();
    assert_eq!(
        crate::sizes::restore_bytes(&limits),
        Some(2 * (u64::from(limits.store.key) + u64::from(limits.store.value)))
    );
    limits.store.key = u32::MAX;
    limits.store.value = u32::MAX;
    assert_eq!(crate::sizes::restore_bytes(&limits), Some(17_179_869_180));
}

#[test]
fn the_task_row_grows_with_the_batch_count_only_by_its_numbers() {
    let mut domain = fixtures::TASKS_LIMITS;
    domain.batch = 4;
    let small = crate::codec::tasks::limits(&domain).expect("small count");
    domain.batch = 160;
    let large = crate::codec::tasks::limits(&domain).expect("large count");
    let small = crate::tasks_v13::TaskRecord::encoded_bound(&small).expect("small row");
    let large = crate::tasks_v13::TaskRecord::encoded_bound(&large).expect("large row");
    // Last batch and result followups each retain 156 additional u64 numbers.
    assert_eq!(large - small, 2 * 156 * 8);
}
