//! An order-dependent failure.
use std::sync::atomic::{AtomicBool, Ordering};

static SET: AtomicBool = AtomicBool::new(false);

#[test]
fn a_sets() {
    SET.store(true, Ordering::SeqCst);
}

#[test]
fn b_reads() {
    assert!(!SET.load(Ordering::SeqCst), "earlier state");
}
