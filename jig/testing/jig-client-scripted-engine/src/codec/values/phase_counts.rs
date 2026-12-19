//! Wire projections of owner phase counts facts.
use super::super::{c, w};
pub(in crate::codec) fn wire_phase_counts(value: &c::PhaseCounts) -> w::PhaseCounts {
    w::PhaseCounts {
        waiting: value.waiting,
        idle: value.idle,
        starting: value.starting,
        running: value.running,
        backing_off: value.backing_off,
        closing: value.closing,
        held: value.held,
        done: value.done,
        failed: value.failed,
        cancelled: value.cancelled,
    }
}
