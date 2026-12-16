//! Checks shared by kinds 1 and 2 and a home's landing file
//! (temper/docs/design/protocol/configuration/settings-kinds.md, 1;
//! temper/docs/design/protocol/landing-file.md, 5).
use super::{Bounds, RuleApproval, RuleGate, within};
use crate::{GateLast, GatePattern};

pub const CI_WITHOUT_PULL_REQUEST: &[u8] = b"a rule with pull_request = false asks no CI; CI runs on pull requests";
pub const UPDATE_WITHOUT_PULL_REQUEST: &[u8] =
    b"a rule with pull_request = false asks no update; an update is a pull request's";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PatternFault {
    Start,
    Segments,
    SegmentBytes,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GateFault {
    Count,
    Twice(u32),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ApprovalFault {
    Count,
    Role(u32),
    People(u32),
    Twice(u32),
}

#[must_use]
pub fn pattern(pattern: &GatePattern, bounds: &Bounds, project: bool) -> Option<PatternFault> {
    let Some(first) = pattern.segments.first() else {
        return Some(PatternFault::Start);
    };
    if !(first.as_ref() == b"forge" || (project && first.as_ref() == b"branch")) {
        return Some(PatternFault::Start);
    }
    if !within(pattern.segments.len(), bounds.segments) {
        return Some(PatternFault::Segments);
    }
    for segment in &pattern.segments {
        if !within(segment.len(), bounds.segment_bytes) {
            return Some(PatternFault::SegmentBytes);
        }
    }
    let last = match &pattern.last {
        GateLast::Exact(last) | GateLast::Open(last) => last,
    };
    if !within(last.len(), bounds.segment_bytes) {
        return Some(PatternFault::SegmentBytes);
    }
    None
}

#[must_use]
pub fn gates(gates: &[RuleGate], bounds: &Bounds) -> Option<GateFault> {
    if !within(gates.len(), bounds.gates) {
        return Some(GateFault::Count);
    }
    for (at, gate) in gates.iter().enumerate() {
        for prior in gates.iter().take(at) {
            if gate.number == prior.number {
                return Some(GateFault::Twice(gate.number));
            }
        }
    }
    None
}

#[must_use]
pub fn approvals(approvals: &[RuleApproval], bounds: &Bounds) -> Option<ApprovalFault> {
    if !within(approvals.len(), bounds.roles) {
        return Some(ApprovalFault::Count);
    }
    for (at, approval) in approvals.iter().enumerate() {
        if approval.people == 0 {
            return Some(ApprovalFault::People(approval.role));
        }
        if approval.role >= bounds.roles {
            return Some(ApprovalFault::Role(approval.role));
        }
        for prior in approvals.iter().take(at) {
            if approval.role == prior.role {
                return Some(ApprovalFault::Twice(approval.role));
            }
        }
    }
    None
}
