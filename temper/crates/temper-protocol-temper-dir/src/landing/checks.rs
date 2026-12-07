//! Deployment checks after the file reads (temper/docs/design/protocol/landing-file.md, 5).
use super::{Faults, FileRule, LandingFile};
use crate::Fault;
use alloc::boxed::Box;
use skein_lib::{Decimal, bytes, len_u64, usize_of};
use temper_engine_domain_forge_vocabulary::settings::{
    Bounds, Flakes, judge_batch, judge_reruns, repair_wait_fault,
    rule_checks::{self, ApprovalFault, GateFault, PatternFault},
};

/// Check a well-formed file in source order against the deployment's figures.
#[must_use]
pub fn landing_file_checks(file: &LandingFile, bounds: &Bounds) -> Box<[Fault]> {
    let mut faults = Faults::new();
    if let Some(first_excess) = file.rules.get(usize_of(bounds.landing_rules)) {
        faults.past(
            first_excess.line,
            b"rules",
            len_u64(file.rules.len()),
            b"forge.landing_rules",
            bounds.landing_rules,
        );
    }
    for rule in &file.rules {
        rule_checks(rule, bounds, &mut faults);
    }
    let landing = &file.landing;
    if judge_batch(landing.batch, bounds.landing_members).is_err() {
        faults.past(
            file.lines.batch,
            b"batch",
            u64::from(landing.batch),
            b"forge.landing_members",
            bounds.landing_members,
        );
    }
    if let Some(Flakes::Rerun(n)) = landing.flakes
        && judge_reruns(n, bounds.rerun_processes).is_err()
    {
        faults.past(file.lines.flakes, b"flakes", u64::from(n), b"checkout.rerun_processes", bounds.rerun_processes);
    }
    if landing.repairs.is_some()
        && let Some(why) = repair_wait_fault(landing.wait)
    {
        faults.field(file.lines.repairs, b"repairs", why);
    }
    faults.finish()
}

fn rule_checks(file: &FileRule, bounds: &Bounds, faults: &mut Faults) {
    let at = file.line;
    let rule = &file.rule;
    match rule_checks::pattern(&rule.pattern, bounds, true) {
        Some(PatternFault::Start) => {
            faults.field(at, b"pattern", b"a landing branch pattern starts with \"branch\" or \"forge\"");
        }
        Some(PatternFault::Segments) => {
            faults.past(at, b"pattern", len_u64(rule.pattern.segments.len()), b"authority.segments", bounds.segments);
        }
        Some(PatternFault::SegmentBytes) => faults.field(
            at,
            b"pattern",
            &bytes::concat(&[
                b"a segment or value is past the pattern bound of ",
                Decimal::of(u64::from(bounds.segment_bytes)).as_bytes(),
                b" bytes",
            ]),
        ),
        None => {}
    }
    match rule_checks::gates(&rule.gates, bounds) {
        Some(GateFault::Count) => {
            faults.past(at, b"gates", len_u64(rule.gates.len()), b"forge.change_policy.gates", bounds.gates);
        }
        Some(GateFault::Twice(n)) => faults.numbered(at, b"gates", b"gate ", n, b" is given twice"),
        None => {}
    }
    match rule_checks::approvals(&rule.approvals, bounds) {
        Some(ApprovalFault::Count) => {
            faults.past(at, b"approvals", len_u64(rule.approvals.len()), b"authority.roles", bounds.roles);
        }
        Some(ApprovalFault::Role(n)) => faults.field(
            at,
            b"approvals",
            &bytes::concat(&[
                b"role ",
                Decimal::of(u64::from(n)).as_bytes(),
                b" must be below authority.roles, ",
                Decimal::of(u64::from(bounds.roles)).as_bytes(),
            ]),
        ),
        Some(ApprovalFault::People(n)) => faults.numbered(at, b"approvals", b"role ", n, b" needs at least one person"),
        Some(ApprovalFault::Twice(n)) => faults.numbered(at, b"approvals", b"role ", n, b" is given twice"),
        None => {}
    }
}

impl Faults {
    fn past(&mut self, at: u32, key: &[u8], n: u64, limit: &[u8], bound: u32) {
        self.field(
            at,
            key,
            &bytes::concat(&[
                Decimal::of(n).as_bytes(),
                b" is past this deployment's ",
                limit,
                b", ",
                Decimal::of(u64::from(bound)).as_bytes(),
            ]),
        );
    }

    fn numbered(&mut self, at: u32, key: &[u8], kind: &[u8], n: u32, words: &[u8]) {
        self.field(at, key, &bytes::concat(&[kind, Decimal::of(u64::from(n)).as_bytes(), words]));
    }
}
