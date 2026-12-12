//! The configuration of `.temper/landing.toml` and `.temper/ci.toml` (temper/docs/design/protocol/landing-file.md, 6; temper/docs/design/protocol/ci-file.md, 5).
use super::Refusal;
use crate::{Follows, Tier};
use alloc::boxed::Box;
use temper_engine_domain_forge_landing::Gate;

pub const SIGN_OFF_DEFAULT: bool = true;
pub const COPY_IDLE_ASK_SECONDS_DEFAULT: u32 = 259_200;
pub const LIVE_COPIES_PER_PERSON_DEFAULT: u16 = 16;
pub const COPY_IDLE_SECONDS: core::ops::RangeInclusive<u32> = 3_600..=31_536_000;
pub const GATE_TIMEOUT_MS: core::ops::RangeInclusive<u64> = 60_000..=86_400_000;

pub use temper_engine_domain_forge_change::{Wait as LandingWait, Way as LandingWay};

pub const CARRIER: u32 = jig_client_protocol_wire::CEILINGS.application_value_bytes;

/// Whether a project's checks can flake (temper/docs/design/domain/forge/judgement.md, 4).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Flakes {
    /// `"none"`.
    Never,
    /// `{"rerun": N}`, N at most the deployment's `checkout.rerun_processes`.
    Rerun(u32),
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ProjectLanding {
    pub by: temper_engine_domain_forge_change::Way,
    pub batch: u16,
    pub landing_attempts: u8,
    pub temper_dir_sign_off: bool,
    /// Unset is `rerun` at the deployment's figure.
    pub flakes: Option<Flakes>,
    pub gate_retries: u8,
    pub gate_timeout_ms: u64,
    pub tier_retries: u8,
    pub verification_bound_ms: u64,
    pub wait: temper_engine_domain_forge_change::Wait,
    pub repairs: Option<super::RepairSettings>,
    pub copy_idle_ask_seconds: u32,
}
impl ProjectLanding {
    pub const STOCK: Self = Self {
        by: temper_engine_domain_forge_change::Way::Queue,
        batch: 1,
        landing_attempts: 3,
        temper_dir_sign_off: SIGN_OFF_DEFAULT,
        flakes: None,
        gate_retries: 2,
        gate_timeout_ms: 3_600_000,
        tier_retries: 2,
        verification_bound_ms: 7_200_000,
        wait: temper_engine_domain_forge_change::Wait::Cleared,
        repairs: None,
        copy_idle_ask_seconds: COPY_IDLE_ASK_SECONDS_DEFAULT,
    };
}
impl Default for ProjectLanding {
    fn default() -> Self {
        Self::STOCK
    }
}
fn refuse(field: &'static [u8], rule: &'static [u8]) -> Refusal {
    Refusal::Landing { field, rule }
}
pub fn judge_batch(batch: u16, landing_members: u32) -> Result<(), Refusal> {
    if batch == 0 {
        return Err(refuse(b"batch", b"must be at least 1"));
    }
    if u32::from(batch) > landing_members {
        return Err(refuse(b"batch", b"passes forge.landing_members"));
    }
    Ok(())
}

/// # Errors
/// The requested reruns pass the deployment's checkout figure.
pub fn judge_reruns(processes: u32, rerun_processes: u32) -> Result<(), Refusal> {
    if processes > rerun_processes {
        return Err(refuse(b"flakes", b"rerun passes checkout.rerun_processes"));
    }
    Ok(())
}

/// The refusal rule when the project's landing wait does not allow repairs.
#[must_use]
pub const fn repair_wait_fault(wait: LandingWait) -> Option<&'static [u8]> {
    match wait {
        LandingWait::Cleared => Some(b"needs wait landed"),
        LandingWait::Landed => None,
    }
}

/// Check kind 4's gate timeout, whether set by the project or its repository.
/// # Errors
/// The timeout is outside the permitted range.
pub fn judge_gate_timeout(ms: u64) -> Result<(), Refusal> {
    if !GATE_TIMEOUT_MS.contains(&ms) {
        return Err(refuse(b"gate_timeout_ms", b"must be 60000 to 86400000"));
    }
    Ok(())
}

/// Kind 5's bounds on the gates and tiers of one repository, without the
/// settings carrier's bounds (temper/docs/design/protocol/ci-file.md, 5).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct RepositoryGateBounds {
    pub gates: u32,
    pub tiers: u32,
    pub ignored_paths: u32,
    pub name_bytes: u32,
}

fn check(name: &[u8], workflow: &[u8], ignored: &[Box<[u8]>], b: &RepositoryGateBounds) -> Result<(), Refusal> {
    if name.is_empty() || name.len() > 32 {
        return Err(refuse(b"name", b"must be 1 to 32 bytes"));
    }
    for byte in name {
        if !byte.is_ascii_alphanumeric() && *byte != b'-' && *byte != b'_' {
            return Err(refuse(b"name", b"must be letters, digits, - or _"));
        }
    }
    if workflow.is_empty() || workflow.len() > 255 || workflow.contains(&b'/') {
        return Err(refuse(b"workflow", b"must be a filename of 1 to 255 bytes"));
    }
    if !super::within(ignored.len(), b.ignored_paths) {
        return Err(refuse(b"ignored", b"passes forge.ignored_paths"));
    }
    for path in ignored {
        if !super::within(path.len(), b.name_bytes) {
            return Err(refuse(b"ignored", b"passes forge.name_bytes"));
        }
        if path.is_empty() {
            return Err(refuse(b"ignored", b"must be whole path segments"));
        }
        if !segments(path) {
            return Err(refuse(b"ignored", b"must be whole path segments"));
        }
    }
    Ok(())
}
fn artifact(field: &'static [u8], value: &[u8]) -> Result<(), Refusal> {
    if value.is_empty() || value.len() > 32 || value.contains(&b'/') {
        Err(refuse(field, b"must be 1 to 32 bytes without /"))
    } else {
        Ok(())
    }
}

fn report_text(field: &'static [u8], value: Option<&[u8]>) -> Result<(), Refusal> {
    let Some(value) = value else { return Ok(()) };
    let rule = b"must be 1 to 64 bytes of text with no control character";
    if value.is_empty() || value.len() > 64 || !skein_lib::bytes::is_utf8(value) {
        return Err(refuse(field, rule));
    }
    for byte in value {
        if *byte < 32 || *byte == 127 {
            return Err(refuse(field, rule));
        }
    }
    Ok(())
}
impl RepositoryGateBounds {
    /// # Errors
    /// The count exceeds the gate limit.
    pub fn gate_count(&self, count: usize) -> Result<(), Refusal> {
        if !super::within(count, self.gates) {
            return Err(refuse(b"gates", b"passes forge.gates"));
        }
        Ok(())
    }

    /// # Errors
    /// The count exceeds the tier limit.
    pub fn tier_count(&self, count: usize) -> Result<(), Refusal> {
        if !super::within(count, self.tiers) {
            return Err(refuse(b"tiers", b"passes forge.tiers.tiers"));
        }
        Ok(())
    }

    /// # Errors
    /// The gate is invalid or repeats an earlier gate or tier's name.
    pub fn gate(&self, gate: &Gate, gates: &[Gate], tiers: &[Tier]) -> Result<(), Refusal> {
        check(&gate.name, &gate.workflow, &gate.ignored, self)?;
        for previous in gates {
            if previous.name == gate.name {
                return Err(refuse(b"gates.name", b"given twice"));
            }
        }
        // A CI file can put a tier before a gate; a settings value cannot.
        for previous in tiers {
            if previous.name == gate.name {
                return Err(refuse(b"gates.name", b"given twice"));
            }
        }
        if let Some(r) = &gate.report {
            artifact(b"artifact", &r.artifact)?;
            report_text(b"report.fuzzy", r.fuzzy.as_deref())?;
            report_text(b"report.matched", r.matched.as_deref())?;
            report_text(b"report.rest", r.rest.as_deref())?;
        }
        Ok(())
    }

    /// # Errors
    /// The tier is invalid or repeats an earlier gate or tier's name.
    pub fn tier(&self, tier: &Tier, gates: &[Gate], tiers: &[Tier], description_present: bool) -> Result<(), Refusal> {
        check(&tier.name, &tier.workflow, &tier.ignored, self)?;
        artifact(b"artifact", &tier.artifact)?;
        if let Some(results) = &tier.results {
            artifact(b"results", results)?;
        }
        for previous in tiers {
            if previous.name == tier.name {
                return Err(refuse(b"tiers.name", b"given twice"));
            }
        }
        for gate in gates {
            if gate.name == tier.name {
                return Err(refuse(b"tiers.name", b"also names a gate"));
            }
        }
        if description_present && (tier.description.is_empty() || !super::words_fit(&tier.description, 120)) {
            return Err(refuse(b"description", b"must be 1 to 120 bytes of UTF-8 without controls"));
        }
        if let Follows::Branch(branch) = &tier.follows
            && (branch.is_empty() || branch.len() > 1_048_576)
        {
            return Err(refuse(b"branch", b"must be 1 to 1048576 bytes"));
        }
        Ok(())
    }
}

fn segments(value: &[u8]) -> bool {
    let mut length = 0_usize;
    let mut dots = true;
    for byte in value {
        if *byte == b'/' {
            if length == 0 || (dots && length <= 2) {
                return false;
            }
            length = 0;
            dots = true;
        } else {
            length = length.saturating_add(1);
            dots &= *byte == b'.';
        }
    }
    length != 0 && !(dots && length <= 2)
}
