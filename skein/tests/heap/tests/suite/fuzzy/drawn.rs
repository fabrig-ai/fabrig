//! The heap meter against an exact account (testing/service-tiers.md, 1).

use core::hint::black_box;
use skein_heap::Meter;
use skein_lib::Rng;
use skein_world::{sweep::cases, this_test};

// Sixteen high tables' worth of allocations, before allowing for frees.
const ALLOCATIONS: usize = 4096;
// A small pool lets transient allocations overlap, then fall out of the heap.
const RELEASABLE: usize = 16;
const SMALL_BYTES: u64 = 16;
const LARGE_BYTES: u64 = 128 * SMALL_BYTES;
const LARGE_PER_MILLE: u32 = 25;
// Most allocations are handed out; some of the rest stay live without a handoff.
const HANDED_PER_MILLE: u32 = 800;
const KEPT_OF_REST_PER_MILLE: u32 = 200;
// The overcount allowed by the meter: at most one 64th of the rise.
const RISE_DIVISOR: u64 = 64;

#[test]
fn drawn_steps_keep_exact_peaks_and_bound_their_own() {
    let test = this_test!("drawn_steps_keep_exact_peaks_and_bound_their_own");
    cases(test, [0, 1, 0x5EED, 0x000A_110C], check).unwrap_or_else(|case| panic!("{case}"));
}

fn check(seed: u64) -> Result<(), String> {
    let mut rng = Rng::new(seed);
    let mut handed = Vec::with_capacity(ALLOCATIONS);
    let mut kept = Vec::with_capacity(ALLOCATIONS);
    let mut transient = [const { None }; RELEASABLE];
    let (mut live, mut peak, mut own, mut handed_bytes) = (0, 0, 0, 0);
    let meter = Meter::new();
    meter.start();
    for _ in 0..ALLOCATIONS {
        let max = if rng.chance(LARGE_PER_MILLE) { LARGE_BYTES } else { SMALL_BYTES };
        let bytes = rng.between(1, max);
        let block = black_box(vec![0_u8; usize::try_from(bytes).expect("drawn size fits")].into_boxed_slice());
        live += bytes;
        peak = peak.max(live);
        let to_hand = rng.chance(HANDED_PER_MILLE);
        if to_hand {
            handed_bytes += bytes;
        }
        // If a transient block displaces another, both are live at this moment.
        own = own.max(live - handed_bytes);
        if to_hand {
            handed.push(block);
        } else if rng.chance(KEPT_OF_REST_PER_MILLE) {
            kept.push(block);
        } else {
            let slot = usize::try_from(rng.below(u64::try_from(RELEASABLE).expect("pool size fits")))
                .expect("a drawn slot fits");
            if let Some(old) = transient[slot].replace(block) {
                live -= u64::try_from(old.len()).expect("drawn size fits");
            }
        }
    }
    let measured = meter.end();
    if (measured.peak(), measured.held()) != (peak, live) {
        return Err(format!("expected peak and held ({peak}, {live}), got ({}, {})", measured.peak(), measured.held()));
    }
    handed.clear();
    // The meter's base is the step's start, so the oracle's peak is its rise.
    let ceiling = own + peak / RISE_DIVISOR;
    let checked = meter.check(measured, ceiling, &("drawn step", seed, own));
    if checked < own {
        return Err(format!("reported own {checked} is below exact own {own}"));
    }
    Ok(())
}
