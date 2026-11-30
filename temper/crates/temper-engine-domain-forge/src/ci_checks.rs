//! Turn `.temper/ci.toml` into kinds 5 and 4, and back (temper/docs/design/protocol/ci-file.md, 5–6).
use crate::settings::{ProjectLanding, Refusal, RepositoryGateBounds, judge_gate_timeout};
use crate::{Follows, GateTries, Limits, RepositoryGates, Tier, Tries};
use alloc::boxed::Box;
use skein_forge::api::Repository;
use skein_lib::{List, bytes, usize_of};
use temper_engine_domain_forge_landing::{Gate, GateReport};
use temper_engine_domain_forge_tiers::Format;
use temper_protocol_temper_dir::{CI_TOML, CiBranch, CiFile, CiFormat, CiGate, CiReport, CiTier, Fault};

pub(crate) fn ci_checks(
    file: &CiFile,
    repository: Repository,
    limits: &Limits,
) -> Result<(RepositoryGates, Tries), Box<[Fault]>> {
    let gates = u32::try_from(file.gates.len()).expect("the file bounds its gates");
    let tiers = u32::try_from(file.tiers.len()).expect("the file bounds its tiers");
    let mut checking = Checking {
        bounds: RepositoryGateBounds {
            gates: limits.gates,
            tiers: limits.tiers.tiers,
            ignored_paths: limits.ignored_paths,
            name_bytes: limits.name_bytes,
        },
        gates: List::with_capacity(gates),
        tiers: List::with_capacity(tiers),
        gate_tries: List::with_capacity(gates),
        tier_tries: List::with_capacity(tiers),
        // At most one kind 5 refusal and one timeout per row, plus both count faults.
        faults: List::with_capacity(gates.saturating_mul(2).saturating_add(tiers).saturating_add(2)),
    };
    // Each array is in order; merge them by source line for the judgement.
    for _ in 0..gates.saturating_add(tiers) {
        let gate = file.gates.get(usize_of(checking.gates.len()));
        let tier = file.tiers.get(usize_of(checking.tiers.len()));
        if let Some(gate) = gate
            && precedes(gate, tier)
        {
            checking.gate(gate);
        } else if let Some(tier) = tier {
            checking.tier(tier);
        }
    }
    if !checking.faults.is_empty() {
        return Err(checking.faults.into_boxed());
    }
    Ok((
        RepositoryGates { repository, gates: checking.gates.into_boxed(), tiers: checking.tiers.into_boxed() },
        Tries { gates: checking.gate_tries.into_boxed(), tiers: checking.tier_tries.into_boxed() },
    ))
}

pub(crate) fn settings_ci(checks: &RepositoryGates, settings: Option<&ProjectLanding>) -> CiFile {
    let stock = ProjectLanding::default();
    let settings = settings.unwrap_or(&stock);
    let gate_retries = (settings.gate_retries != stock.gate_retries).then_some(settings.gate_retries);
    let gate_timeout_ms = (settings.gate_timeout_ms != stock.gate_timeout_ms).then_some(settings.gate_timeout_ms);
    let tier_retries = (settings.tier_retries != stock.tier_retries).then_some(settings.tier_retries);
    let mut gates = List::with_capacity(u32::try_from(checks.gates.len()).expect("admitted gates"));
    for gate in &checks.gates {
        let report = match &gate.report {
            Some(report) => Some(CiReport {
                artifact: report.artifact.clone(),
                format: ci_format(report.format),
                fuzzy: report.fuzzy.clone(),
                matched: report.matched.clone(),
                rest: report.rest.clone(),
            }),
            None => None,
        };
        gates
            .push(CiGate {
                line: 0,
                name: gate.name.clone(),
                workflow: gate.workflow.clone(),
                ignored: gate.ignored.clone(),
                blocking: gate.blocking,
                base: gate.base,
                report,
                gate_retries,
                gate_timeout_ms,
            })
            .expect("one table per gate");
    }
    let mut tiers = List::with_capacity(u32::try_from(checks.tiers.len()).expect("admitted tiers"));
    for tier in &checks.tiers {
        let branch = match &tier.follows {
            Follows::Landing => CiBranch::Landing,
            Follows::Goals => CiBranch::Goals,
            Follows::Branch(name) => CiBranch::Named(name.clone()),
        };
        let span_ms = match tier.span {
            Some(span) => span.as_millis(),
            None => 0,
        };
        let description = if tier.description.is_empty() { None } else { Some(tier.description.clone()) };
        tiers
            .push(CiTier {
                line: 0,
                name: tier.name.clone(),
                workflow: tier.workflow.clone(),
                ignored: tier.ignored.clone(),
                artifact: tier.artifact.clone(),
                format: ci_format(tier.format),
                branch,
                span_ms,
                description,
                tier_retries,
            })
            .expect("one table per tier");
    }
    CiFile { gates: gates.into_boxed(), tiers: tiers.into_boxed() }
}

const fn ci_format(format: Format) -> CiFormat {
    match format {
        Format::Junit => CiFormat::Junit,
        Format::Lines => CiFormat::Lines,
    }
}

fn precedes(gate: &CiGate, tier: Option<&CiTier>) -> bool {
    match tier {
        Some(tier) => gate.line <= tier.line,
        None => true,
    }
}

struct Checking {
    bounds: RepositoryGateBounds,
    gates: List<Gate>,
    tiers: List<Tier>,
    gate_tries: List<GateTries>,
    tier_tries: List<Option<u8>>,
    faults: List<Fault>,
}

impl Checking {
    fn gate(&mut self, read: &CiGate) {
        if self.gates.len() == self.bounds.gates {
            self.fault(read.line, self.bounds.gate_count(usize_of(self.gates.capacity())));
        }
        let report = match &read.report {
            Some(report) => Some(gate_report(report)),
            None => None,
        };
        let gate = Gate {
            name: read.name.clone(),
            workflow: read.workflow.clone(),
            ignored: read.ignored.clone(),
            blocking: read.blocking,
            base: read.base,
            report,
        };
        self.fault(read.line, self.bounds.gate(&gate, self.gates.as_slice(), self.tiers.as_slice()));
        if let Some(timeout) = read.gate_timeout_ms {
            self.fault(read.line, judge_gate_timeout(timeout));
        }
        self.gates.push(gate).expect("one slot per gate");
        self.gate_tries
            .push(GateTries { retries: read.gate_retries, timeout_ms: read.gate_timeout_ms })
            .expect("one try per gate");
    }

    fn tier(&mut self, read: &CiTier) {
        if self.tiers.len() == self.bounds.tiers {
            self.fault(read.line, self.bounds.tier_count(usize_of(self.tiers.capacity())));
        }
        let follows = match &read.branch {
            CiBranch::Landing => Follows::Landing,
            CiBranch::Goals => Follows::Goals,
            CiBranch::Named(name) => Follows::Branch(name.clone()),
        };
        let span = if read.span_ms == 0 { None } else { Some(skein_lib::Duration::from_millis(read.span_ms)) };
        let tier = Tier {
            name: read.name.clone(),
            workflow: read.workflow.clone(),
            ignored: read.ignored.clone(),
            artifact: read.artifact.clone(),
            format: format(&read.format),
            follows,
            span,
            description: read.description.clone().unwrap_or_default(),
        };
        self.fault(
            read.line,
            self.bounds.tier(&tier, self.gates.as_slice(), self.tiers.as_slice(), read.description.is_some()),
        );
        self.tiers.push(tier).expect("one slot per tier");
        self.tier_tries.push(read.tier_retries).expect("one try per tier");
    }

    fn fault(&mut self, line: u32, result: Result<(), Refusal>) {
        if let Err(refusal) = result {
            self.faults
                .push(Fault { path: bytes::copy_of(CI_TOML), line, why: refusal.words() })
                .expect("faults bounded by the rows");
        }
    }
}

fn gate_report(report: &CiReport) -> GateReport {
    GateReport {
        artifact: report.artifact.clone(),
        format: format(&report.format),
        fuzzy: report.fuzzy.clone(),
        matched: report.matched.clone(),
        rest: report.rest.clone(),
    }
}

const fn format(format: &CiFormat) -> Format {
    match format {
        CiFormat::Junit => Format::Junit,
        CiFormat::Lines => Format::Lines,
    }
}
