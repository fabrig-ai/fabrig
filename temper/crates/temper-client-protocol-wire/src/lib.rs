//! The forge family's client records (client/forge/records.md and client/engine.md).
//! Forge creation and playground reads: temper/docs/design/client/forge/records.md.
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
extern crate alloc;

/// The printed link's page (temper/docs/design/client/sign-in.md, section 1).
pub const LINK_PAGE: &[u8] = b"/sign-in";

/// First segments reserved for temper's own addresses (temper/docs/design/client/web/addresses.md, 1).
pub const RESERVED_NAMES: &[&str] = &[
    "needs",
    "home",
    "chats",
    "tasks",
    "work",
    "accounts",
    "forges",
    "deployment",
    "welcome",
    "terminal",
    "told",
    "remembered",
    "oauth",
    "public",
    "jig",
    "bundle",
    "robots.txt",
    "sw.js",
    "manifest.webmanifest",
    "sign-in",
];

/// The current family schema text (skein/docs/design/data/codec/golden.md, section 1).
#[expect(clippy::disallowed_macros, reason = "the owner embeds its current schema text once")]
pub const CLIENT_SCHEMA: &str = include_str!("../schema/client-wire-v1.schema");

/// The current family schema text (skein/docs/design/data/codec/golden.md, section 1).
#[expect(clippy::disallowed_macros, reason = "the owner embeds its current schema text once")]
pub const PUBLIC_SCHEMA: &str = include_str!("../schema/public-v1.schema");


#[rustfmt::skip]
#[path = "generated/client_wire.rs"]
pub mod v1;

/// Kinds with typed settings values at temper's entrances
/// (temper/docs/design/protocol/configuration/settings-kinds.md, 1).
#[must_use]
pub const fn settings_kind(kind: u32) -> bool {
    kind == 1
        || kind == 2
        || kind == 4
        || kind == 5
        || kind == 3
        || kind == 6
        || kind == 7
        || kind == 8
        || kind == 9
        || kind == 10
        || kind == 11
        || kind == 12
        || kind == 13
        || kind == 14
        || kind == 15
        || kind == 20
        || kind == 21
        || kind == 22
        || kind == 23
        || kind == 24
}

/// The forge's visitor records (temper/docs/design/client/forge/README.md, 9.4).
#[rustfmt::skip]
pub mod public_v1 {
    pub use crate::{PUBLIC_CHANGE, PUBLIC_LANDING, PUBLIC_LANDINGS, PUBLIC_VERSION};
    include!("generated/public.rs");
}

pub mod goals;
pub mod handed_preview;
pub mod source;
pub mod waits;

mod escalation;
mod public;
pub use escalation::check_escalation;
pub use public::{public_bounds, public_limits};

/// The visitor records' version (temper/docs/design/client/forge/README.md, 9.4).
pub const PUBLIC_VERSION: u16 = public_v1::VERSION;
/// The public wire's family fingerprint.
pub use public_v1::LAYOUT as PUBLIC_LAYOUT;
/// A public change (temper/docs/design/client/forge/README.md, 9.1).
pub const PUBLIC_CHANGE: u16 = 1;
/// A project's public landings (temper/docs/design/client/forge/README.md, 9.1).
pub const PUBLIC_LANDINGS: u16 = 2;
/// A public landing through a member (temper/docs/design/client/forge/README.md, 9.1).
pub const PUBLIC_LANDING: u16 = 3;

use alloc::boxed::Box;
use skein_lib::Reader;
use v1::Record;

/// The forge connector's number on jig's client wire (client/forge/records.md).
pub const FORGE: u16 = 1;
/// A goal's report and milestone (temper/docs/design/client/forge/parts.md, 2).
pub const GOAL_PART: u32 = 1;
/// A chat's document description (temper/docs/design/client/forge/parts.md, 2).
pub const CHAT_PART: u32 = 2;
/// A milestone's totals and goals (temper/docs/design/client/forge/parts.md, 2).
pub const MILESTONE_PART: u32 = 3;
/// A change's attention (temper/docs/design/client/forge/parts.md, 2).
pub const CHANGE_PART: u32 = 4;
/// An inbox need's task provenance (temper/docs/design/client/forge/parts.md, 2).
pub const NEED_PART: u32 = 5;
/// Live way root row part (temper/docs/design/client/forge/parts.md, 2).
pub const WORK_PART: u32 = 6;
/// A goal part's byte limit (temper/docs/design/client/forge/parts.md, 2).
pub const GOAL_PART_BYTES: u32 = 1024;
/// A chat part's byte limit (temper/docs/design/client/forge/parts.md, 2).
pub const CHAT_PART_BYTES: u32 = 1024;
/// A milestone part's byte limit (temper/docs/design/client/forge/parts.md, 2).
pub const MILESTONE_PART_BYTES: u32 = 32768;
/// A change part's byte limit (temper/docs/design/client/forge/parts.md, 2).
pub const CHANGE_PART_BYTES: u32 = 1024;
/// A need part's byte limit (temper/docs/design/client/forge/parts.md, 2).
pub const NEED_PART_BYTES: u32 = 2048;
/// Maximum bytes in a live way root row part.
pub const WORK_PART_BYTES: u32 = 2048;
/// The application's stable owners on jig's client wire (client/forge/records.md).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Owner {
    /// The forge's requests and records.
    Forge,
    /// The application's pages, using jig's operations and subjects.
    Pages,
    /// Calls made by the tools runner.
    Runner,
}
/// The owner's number, never assigned to another owner.
#[must_use]
pub const fn number(owner: Owner) -> u16 {
    match owner {
        Owner::Forge => FORGE,
        Owner::Pages => 2,
        Owner::Runner => 3,
    }
}
/// The owner a number names, if this build knows it.
#[must_use]
pub const fn owner(number: u16) -> Option<Owner> {
    match number {
        FORGE => Some(Owner::Forge),
        2 => Some(Owner::Pages),
        3 => Some(Owner::Runner),
        _ => None,
    }
}
/// Every record's version, served by both ends (client/forge/records.md).
pub const CLIENT_VERSION: u32 = {
    let [high, low] = v1::VERSION.to_be_bytes();
    u32::from_be_bytes([0, 0, high, low])
};
/// The client wire's family fingerprint.
pub use v1::LAYOUT as CLIENT_LAYOUT;

/// One page of limit rows (configuration/limit-settings.md, 7).
#[must_use]
pub fn limits_answer(record: &v1::LimitsAnswer) -> Box<[u8]> {
    record.encode(&v1::CEILINGS).expect("application value within ceilings")
}
#[must_use]
pub fn decode_limits_answer(bytes: &[u8], limits: &v1::Limits) -> Option<v1::LimitsAnswer> {
    let mut reader = Reader::new(bytes);
    let record = v1::LimitsAnswer::decode(limits, &mut reader).ok()?;
    if reader.is_empty() { Some(record) } else { None }
}
/// One page of kept limit holds (configuration/limit-settings.md, 7).
#[must_use]
pub fn limit_holds_answer(record: &v1::LimitHoldsAnswer) -> Box<[u8]> {
    record.encode(&v1::CEILINGS).expect("application value within ceilings")
}
#[must_use]
pub fn decode_limit_holds_answer(bytes: &[u8], limits: &v1::Limits) -> Option<v1::LimitHoldsAnswer> {
    let mut reader = Reader::new(bytes);
    let record = v1::LimitHoldsAnswer::decode(limits, &mut reader).ok()?;
    if reader.is_empty() { Some(record) } else { None }
}

/// The deployment's maximum number of forges (client/forge/records.md).
pub const FORGES: u32 = 16;
/// A party's dismissals on the wire (client/forge/records.md).
pub const DISMISSED: u32 = 8192;
/// The maximum installations per GitHub forge (client/forge/records.md).
pub const INSTALLATIONS: u32 = 64;
/// The maximum repository makings per forge (temper/docs/design/client/forge/records.md).
pub const MAKINGS: u32 = 64;
/// The set up's maximum number of deferred copies (protocol/setup/owned-repositories.md, 1).
pub const FIRST_COPIES: u32 = 16;
/// The last connect's maximum stop reason length (client/forge/records.md).
pub const CONNECT_WHY_BYTES: u32 = 256;
/// The box's maximum setup failure line length (client/forge/records.md).
pub const SET_UP_WHY_BYTES: u32 = 256;

/// The playground's maximum number of suggested requests (client/forge/records.md).
pub const CUES: u32 = 8;
/// Each suggested request's maximum UTF-8 byte length (client/forge/records.md).
pub const CUE_BYTES: u32 = 256;

/// The pull request address's maximum byte length (client/forge/records.md).
pub const ADDRESS_BYTES: u32 = 2048;
/// The change panel's maximum number of gates (client/forge/records.md).
pub const GATES: u32 = 64;
/// The queued change's maximum number of tasks ahead (client/forge/records.md).
pub const TASKS_AHEAD: u32 = 64;

/// A side's bounds on the forge family's fields (client/forge/family.md, 4 and client/forge/records.md).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Bounds {
    pub segments: u32,
    pub segment_bytes: u32,
    pub gates: u32,
    pub approvals: u32,
    pub field_bytes: u32,
    pub checks: u32,
    pub refusal_bytes: u32,
}

/// Set the schema limits from their source fields, refusing past a ceiling.
/// Adopted protection, made branches, first repository names and installation
/// logins keep the wire's ceilings (temper/docs/design/client/README.md, 2).
#[must_use]
pub fn limits(bounds: &Bounds) -> Option<v1::Limits> {
    let limits = v1::Limits {
        landing_exact_value: bounds.segment_bytes,
        landing_open_value: bounds.segment_bytes,
        landing_pattern_segments: bounds.segments,
        landing_pattern_segments_item: bounds.segment_bytes,
        landing_rule_gates: bounds.gates,
        landing_rule_approvals: bounds.approvals,
        landing_rule_sets: 6,
        adoption_owner: bounds.field_bytes,
        adoption_name: bounds.field_bytes,
        forge_row_host: ADDRESS_BYTES,
        forge_row_web_some: ADDRESS_BYTES,
        forge_row_repositories: 16,
        forge_row_makings: MAKINGS,
        make_copy_address: 512,
        dismiss_making_org: bounds.field_bytes,
        dismiss_making_name: bounds.field_bytes,
        make_repository_org: bounds.field_bytes,
        make_repository_name: bounds.field_bytes,
        making_failed_words: 256,
        repository_making_org: bounds.field_bytes,
        repository_making_name: bounds.field_bytes,
        reached_name: bounds.field_bytes,
        link_address: ADDRESS_BYTES,
        forges_forges: FORGES,
        dismissals_dismissed: DISMISSED,
        set_up_failed_why: SET_UP_WHY_BYTES,
        group_failed_why: SET_UP_WHY_BYTES,
        connected_login: bounds.field_bytes,
        forge_row_installations: INSTALLATIONS,
        connect_stopped_why: CONNECT_WHY_BYTES,
        stopped_reason: bounds.field_bytes,
        pull_address: ADDRESS_BYTES,
        queued_ahead: TASKS_AHEAD,
        change_panel_owner: bounds.field_bytes,
        change_panel_name: bounds.field_bytes,
        change_panel_branch: bounds.field_bytes,
        change_panel_landing: bounds.field_bytes,
        change_panel_gates: GATES,
        managed_forge_git: ADDRESS_BYTES,
        managed_forge_web_some: ADDRESS_BYTES,
        playground_answer_owner: bounds.field_bytes,
        playground_answer_name: bounds.field_bytes,
        playground_answer_cues: CUES,
        playground_answer_cues_item: CUE_BYTES,
        first_ask_org: bounds.field_bytes,
        first_ask_repository: bounds.field_bytes,
        first_empty_org: bounds.field_bytes,
        first_empty_repository: bounds.field_bytes,
        adopt_owner: bounds.field_bytes,
        adopt_name: bounds.field_bytes,
        adopt_first_owner: bounds.field_bytes,
        adopt_first_name: bounds.field_bytes,
        adopt_prefix: bounds.field_bytes,
        adopt_landing: bounds.field_bytes,
        adopted_owner: bounds.field_bytes,
        adopted_name: bounds.field_bytes,
        adopted_landing: bounds.field_bytes,
        adopt_checks: bounds.checks,
        core_refused_refusal: bounds.refusal_bytes,
        ..v1::CEILINGS
    };
    match v1::check_limits(&limits) {
        Ok(()) => Some(limits),
        Err(_) => None,
    }
}

/// Encode the request for jig's keyed record and the client's small store.
#[must_use]
pub fn requesting(record: &v1::Requesting) -> Box<[u8]> {
    record.encode(&v1::CEILINGS).expect("application value within ceilings")
}

/// Encode the outcome for jig's owned record.
#[must_use]
pub fn answer(record: &v1::Answer) -> Box<[u8]> {
    record.encode(&v1::CEILINGS).expect("application value within ceilings")
}

#[cfg(test)]
mod fuzzy;
#[cfg(test)]
mod tests;

/// Encode a project's follows (temper/docs/design/domain/forge/follows.md, 7).
#[must_use]
pub fn follows_panel(record: &v1::FollowsPanel) -> Box<[u8]> {
    record.encode(&v1::CEILINGS).expect("application value within ceilings")
}
/// Decode one complete follows document.
#[must_use]
pub fn decode_follows_panel(bytes: &[u8], limits: &v1::Limits) -> Option<v1::FollowsPanel> {
    let mut reader = Reader::new(bytes);
    let record = v1::FollowsPanel::decode(limits, &mut reader).ok()?;
    if reader.is_empty() { Some(record) } else { None }
}

/// A documents version selector, a full hash or at least 12 of its hex digits.
#[must_use]
pub fn documents_selector(at: &[u8]) -> bool {
    if !(12..=64).contains(&at.len()) {
        return false;
    }
    for byte in at {
        if !byte.is_ascii_hexdigit() {
            return false;
        }
    }
    true
}

/// Encode which of the family's reads is requested.
#[must_use]
pub fn reading(record: &v1::Reading) -> Box<[u8]> {
    record.encode(&v1::CEILINGS).expect("application value within ceilings")
}
/// Decode one complete family reading.
#[must_use]
pub fn decode_reading(bytes: &[u8], limits: &v1::Limits) -> Option<v1::Reading> {
    let mut reader = Reader::new(bytes);
    let record = v1::Reading::decode(limits, &mut reader).ok()?;
    if reader.is_empty() { Some(record) } else { None }
}
/// Decode one complete chats document (temper/docs/design/client/forge/records.md, 6).
#[must_use]
pub fn decode_chats(bytes: &[u8], limits: &v1::Limits) -> Option<v1::Chats> {
    let mut reader = Reader::new(bytes);
    let document = v1::Chats::decode(limits, &mut reader).ok()?;
    if reader.is_empty() { Some(document) } else { None }
}
/// Decode one complete copy record (temper/docs/design/domain/copies/README.md, 6).
#[must_use]
pub fn decode_copy_answer(bytes: &[u8], limits: &v1::Limits) -> Option<v1::CopyAnswer> {
    let mut reader = Reader::new(bytes);
    let record = v1::CopyAnswer::decode(limits, &mut reader).ok()?;
    if reader.is_empty() { Some(record) } else { None }
}
/// Encode the playground's answer; no playground is represented by no record.
#[must_use]
pub fn playground_answer(record: &v1::PlaygroundAnswer) -> Box<[u8]> {
    record.encode(&v1::CEILINGS).expect("application value within ceilings")
}
/// Decode a complete playground answer, refusing empty cues (temper/docs/design/client/forge/records.md).
#[must_use]
pub fn decode_playground_answer(bytes: &[u8], limits: &v1::Limits) -> Option<v1::PlaygroundAnswer> {
    let mut reader = Reader::new(bytes);
    let record = v1::PlaygroundAnswer::decode(limits, &mut reader).ok()?;
    if !reader.is_empty() {
        return None;
    }
    for cue in &record.cues {
        if cue.is_empty() {
            return None;
        }
    }
    Some(record)
}

/// Encode the deployment's answer (temper/docs/design/client/forge/records.md).
#[must_use]
pub fn deployment_answer(record: &v1::DeploymentAnswer) -> Box<[u8]> {
    record.encode(&v1::CEILINGS).expect("application value within ceilings")
}
/// Decode one complete deployment answer (temper/docs/design/client/forge/records.md).
#[must_use]
pub fn decode_deployment_answer(bytes: &[u8], limits: &v1::Limits) -> Option<v1::DeploymentAnswer> {
    let mut reader = Reader::new(bytes);
    let record = v1::DeploymentAnswer::decode(limits, &mut reader).ok()?;
    if reader.is_empty() { Some(record) } else { None }
}

/// Encode the program's environment (temper/docs/design/client/forge/records.md).
#[must_use]
pub fn program_environment_answer(record: &v1::ProgramEnvironmentAnswer) -> Box<[u8]> {
    record.encode(&v1::CEILINGS).expect("application value within ceilings")
}
/// Decode one complete program environment answer (temper/docs/design/client/forge/records.md).
#[must_use]
pub fn decode_program_environment_answer(bytes: &[u8], limits: &v1::Limits) -> Option<v1::ProgramEnvironmentAnswer> {
    let mut reader = Reader::new(bytes);
    let record = v1::ProgramEnvironmentAnswer::decode(limits, &mut reader).ok()?;
    if reader.is_empty() { Some(record) } else { None }
}

/// Encode which of the family's subjects is watched (client/forge/records.md).
#[must_use]
pub fn watching(record: &v1::Watching) -> Box<[u8]> {
    record.encode(&v1::CEILINGS).expect("application value within ceilings")
}
/// Decode one complete family watch (client/forge/records.md).
#[must_use]
pub fn decode_watching(bytes: &[u8], limits: &v1::Limits) -> Option<v1::Watching> {
    let mut reader = Reader::new(bytes);
    let record = v1::Watching::decode(limits, &mut reader).ok()?;
    if reader.is_empty() { Some(record) } else { None }
}
/// Encode the change's whole panel (client/forge/records.md; client/forge/served.md, 2).
#[must_use]
pub fn change_panel(record: &v1::ChangePanel) -> Box<[u8]> {
    record.encode(&v1::CEILINGS).expect("application value within ceilings")
}
/// Decode a complete panel, refusing a queued place before 1 (client/forge/records.md).
#[must_use]
pub fn decode_change_panel(bytes: &[u8], limits: &v1::Limits) -> Option<v1::ChangePanel> {
    let mut reader = Reader::new(bytes);
    let record = v1::ChangePanel::decode(limits, &mut reader).ok()?;
    if !reader.is_empty() {
        return None;
    }
    if let v1::Step::Queued(queued) = &record.step
        && queued.place == 0
    {
        return None;
    }
    Some(record)
}

/// Decode one complete requesting (client/forge/records.md).
#[expect(clippy::too_many_lines, reason = "the request entrance checks each wire variant explicitly")]
#[must_use]
pub fn decode_requesting(bytes: &[u8], limits: &v1::Limits) -> Option<v1::Requesting> {
    let mut reader = Reader::new(bytes);
    let record = v1::Requesting::decode(limits, &mut reader).ok()?;
    if !reader.is_empty() {
        return None;
    }
    match &record.request {
        v1::Request::Reserved24 => return None,
        v1::Request::StartWork(work) => {
            if let Some(from) = &work.from
                && !valid_work_from(from)
            {
                return None;
            }
        }
        v1::Request::Connect(connect) => {
            if !valid_making(&connect.forge) {
                return None;
            }
            match &connect.how {
                v1::How::GithubApp(app) if app.id == 0 => return None,
                v1::How::GithubApp(_) | v1::How::GithubManifest(_) | v1::How::ForgejoTokens(_) => {}
                v1::How::ForgejoAdmin(admin) => {
                    if let Some(first) = &admin.first
                        && !runner_label(&first.label)
                    {
                        return None;
                    }
                }
            }
        }
        v1::Request::SetUp(value) => {
            if !valid_making(&value.forge) {
                return None;
            }
        }
        v1::Request::Accept(value) if value.installation == 0 => return None,
        v1::Request::Reachable(value) if value.page == 0 => return None,
        v1::Request::WelcomeRepository(value) if value.installation == 0 => return None,
        v1::Request::FileFinding(value) if value.title.is_empty() => return None,
        v1::Request::HandFinding(value) if value.why.is_empty() => return None,
        v1::Request::TriageFinding(value) => match &value.act {
            v1::Triage::Drop(reason) if reason.reason.is_empty() => return None,
            v1::Triage::Repair(value) if value.words.is_empty() => return None,
            v1::Triage::Blame(value) => {
                if value.why.is_empty() {
                    return None;
                }
                if let Some(landing) = &value.landing
                    && landing.len() != 20
                    && landing.len() != 32
                {
                    return None;
                }
            }
            v1::Triage::Escalate(act) => {
                if escalation::malformed(value.number, act).is_some() {
                    return None;
                }
            }
            v1::Triage::Proof(act) if act.why.is_empty() => return None,
            v1::Triage::Drop(_)
            | v1::Triage::Route(_)
            | v1::Triage::Backlog
            | v1::Triage::Repair(_)
            | v1::Triage::Proof(_) => {}
        },
        v1::Request::FileFinding(_)
        | v1::Request::HandFinding(_)
        | v1::Request::AnswerFinding(_)
        | v1::Request::WelcomeRepository(_)
        | v1::Request::Reachable(_)
        | v1::Request::Accept(_)
        | v1::Request::Install(_)
        | v1::Request::LinkClient(_)
        | v1::Request::LinkAccount(_)
        | v1::Request::DismissMaking(_)
        | v1::Request::MakeRepository(_)
        | v1::Request::Adopt(_)
        | v1::Request::AdoptFirst(_)
        | v1::Request::AddDevice(_)
        | v1::Request::RemoveDevice(_)
        | v1::Request::FollowAct(_)
        | v1::Request::TierAct(_)
        | v1::Request::TryAccount(_)
        | v1::Request::Dismiss(_)
        | v1::Request::Looked(_)
        | v1::Request::SetDial(_)
        | v1::Request::Overturn(_)
        | v1::Request::Replace(_)
        | v1::Request::RemoveForge(_)
        | v1::Request::StartPlayground
        | v1::Request::Checkpoint
        | v1::Request::StartChat(_)
        | v1::Request::StartTour(_)
        | v1::Request::SendFile(_)
        | v1::Request::FilePiece(_)
        | v1::Request::MoveWork(_)
        | v1::Request::Attend(_)
        | v1::Request::WriteWays(_)
        | v1::Request::AcceptOffer(_)
        | v1::Request::EndPlayground => {}
    }
    Some(record)
}

// temper/docs/design/client/ctl/ways.md, 1 and 4: a wire source uses lowercase hex.
fn valid_work_from(from: &v1::WorkFrom) -> bool {
    if from.branch.is_empty() {
        return false;
    }
    if let Some(at) = &from.at {
        if at.len() != 40 && at.len() != 64 {
            return false;
        }
        for byte in at {
            if !byte.is_ascii_digit() && !(b'a'..=b'f').contains(byte) {
                return false;
            }
        }
    }
    true
}

// temper/docs/design/client/forge/records.md: managed addresses enter whole.
fn valid_making(making: &v1::Making) -> bool {
    match making {
        v1::Making::Kept(_) => true,
        v1::Making::New(value) => match &value.forge {
            v1::ForgeAsk::Github | v1::ForgeAsk::Owned => true,
            v1::ForgeAsk::Managed(value) | v1::ForgeAsk::Connected(value) => {
                !value.host.is_empty()
                    && !value.host.contains(&0)
                    && !value.host.contains(&b'/')
                    && value.port != 0
                    && match &value.git_program {
                        Some(program) => !program.is_empty() && !program.contains(&0),
                        None => true,
                    }
            }
        },
    }
}

/// Encode the family's forges (client/forge/records.md).
#[must_use]
pub fn forges(record: &v1::Forges) -> Box<[u8]> {
    record.encode(&v1::CEILINGS).expect("application value within ceilings")
}

/// Decode one complete forges (client/forge/records.md).
#[must_use]
pub fn decode_forges(bytes: &[u8], limits: &v1::Limits) -> Option<v1::Forges> {
    let mut reader = Reader::new(bytes);
    let record = v1::Forges::decode(limits, &mut reader).ok()?;
    if !reader.is_empty() {
        return None;
    }
    let mut previous = None;
    for row in &record.forges {
        if let Some(number) = previous
            && number >= row.number
        {
            return None;
        }
        previous = Some(row.number);
    }
    Some(record)
}

/// Encode the deployment's worker bases (temper/docs/design/domain/forge/warm-jobs.md, 7).
#[must_use]
pub fn bases(record: &v1::Bases) -> Box<[u8]> {
    record.encode(&v1::CEILINGS).expect("application value within ceilings")
}

/// Decode one complete worker bases document (temper/docs/design/domain/forge/warm-jobs.md, 7).
#[must_use]
pub fn decode_bases(bytes: &[u8], limits: &v1::Limits) -> Option<v1::Bases> {
    let mut reader = Reader::new(bytes);
    let record = v1::Bases::decode(limits, &mut reader).ok()?;
    if reader.is_empty() { Some(record) } else { None }
}

/// Encode a party's dismissals (client/forge/records.md).
#[must_use]
pub fn dismissals(record: &v1::Dismissals) -> Box<[u8]> {
    record.encode(&v1::CEILINGS).expect("application value within ceilings")
}

/// Decode one complete dismissals document (client/forge/records.md).
#[must_use]
pub fn decode_dismissals(bytes: &[u8], limits: &v1::Limits) -> Option<v1::Dismissals> {
    let mut reader = Reader::new(bytes);
    let record = v1::Dismissals::decode(limits, &mut reader).ok()?;
    if reader.is_empty() { Some(record) } else { None }
}

/// Whether a runner label can be used as one workflow scalar (client/engine.md).
#[must_use]
pub fn runner_label(label: &[u8]) -> bool {
    if label.is_empty() || label.len() > 64 {
        return false;
    }
    for byte in label {
        if !byte.is_ascii_alphanumeric() && !b"._-".contains(byte) {
            return false;
        }
    }
    true
}

/// Encode the watched landing view (domain/landing.md, 14).
#[must_use]
pub fn landing_panel(record: &v1::LandingPanel) -> Box<[u8]> {
    record.encode(&v1::CEILINGS).expect("application value within ceilings")
}
/// Decode one complete landing view (domain/landing.md, 14).
#[must_use]
pub fn decode_landing_panel(bytes: &[u8], limits: &v1::Limits) -> Option<v1::LandingPanel> {
    let mut reader = Reader::new(bytes);
    let record = v1::LandingPanel::decode(limits, &mut reader).ok()?;
    if reader.is_empty() { Some(record) } else { None }
}

/// Encode the watched landing view (domain/landing.md, 14).
#[must_use]
pub fn landings_panel(record: &v1::LandingsPanel) -> Box<[u8]> {
    record.encode(&v1::CEILINGS).expect("application value within ceilings")
}
/// Decode one complete landing view (domain/landing.md, 14).
#[must_use]
pub fn decode_landings_panel(bytes: &[u8], limits: &v1::Limits) -> Option<v1::LandingsPanel> {
    let mut reader = Reader::new(bytes);
    let record = v1::LandingsPanel::decode(limits, &mut reader).ok()?;
    if reader.is_empty() { Some(record) } else { None }
}

/// Encode a project's watched changes (temper/docs/design/client/forge/records.md).
#[must_use]
pub fn changes_panel(record: &v1::ChangesPanel) -> Box<[u8]> {
    record.encode(&v1::CEILINGS).expect("application value within ceilings")
}
/// Decode one complete changes view (temper/docs/design/client/forge/records.md).
#[must_use]
pub fn decode_changes_panel(bytes: &[u8], limits: &v1::Limits) -> Option<v1::ChangesPanel> {
    let mut reader = Reader::new(bytes);
    let record = v1::ChangesPanel::decode(limits, &mut reader).ok()?;
    if reader.is_empty() { Some(record) } else { None }
}

/// Encode a project's watched ways (temper/docs/design/client/forge/records.md).
#[must_use]
pub fn ways_panel(record: &v1::WaysPanel) -> Box<[u8]> {
    record.encode(&v1::CEILINGS).expect("application value within ceilings")
}
/// Decode a project's watched ways, whole (temper/docs/design/client/forge/records.md).
#[must_use]
pub fn decode_ways_panel(bytes: &[u8], limits: &v1::Limits) -> Option<v1::WaysPanel> {
    let mut reader = Reader::new(bytes);
    let record = v1::WaysPanel::decode(limits, &mut reader).ok()?;
    if reader.is_empty() { Some(record) } else { None }
}

/// Encode a requested view (temper/docs/design/client/forge/records.md).
#[must_use]
pub fn view_answer(record: &v1::ViewAnswer) -> Box<[u8]> {
    record.encode(&v1::CEILINGS).expect("application value within ceilings")
}
/// Decode a requested view, whole (temper/docs/design/client/forge/records.md).
#[must_use]
pub fn decode_view_answer(bytes: &[u8], limits: &v1::Limits) -> Option<v1::ViewAnswer> {
    let mut reader = Reader::new(bytes);
    let record = v1::ViewAnswer::decode(limits, &mut reader).ok()?;
    if reader.is_empty() { Some(record) } else { None }
}

/// Decode the preview of a pending ways batch, with no trailing byte.
#[must_use]
pub fn decode_ways_batch_answer(bytes: &[u8], limits: &v1::Limits) -> Option<v1::WaysBatchAnswer> {
    let mut reader = Reader::new(bytes);
    let record = v1::WaysBatchAnswer::decode(limits, &mut reader).ok()?;
    if reader.is_empty() { Some(record) } else { None }
}

/// The approvals document's bytes (temper/docs/design/client/forge/records.md).
#[must_use]
pub fn approvals(record: &v1::Approvals) -> Box<[u8]> {
    record.encode(&v1::CEILINGS).expect("application value within ceilings")
}
/// The approvals document, whole, with no trailing byte (temper/docs/design/client/forge/records.md).
#[must_use]
pub fn decode_approvals(bytes: &[u8], limits: &v1::Limits) -> Option<v1::Approvals> {
    let mut reader = Reader::new(bytes);
    let record = v1::Approvals::decode(limits, &mut reader).ok()?;
    if reader.is_empty() { Some(record) } else { None }
}

/// Encode a party's project status (temper/docs/design/client/forge/records.md).
#[must_use]
pub fn project_status(record: &v1::ProjectStatus) -> Box<[u8]> {
    record.encode(&v1::CEILINGS).expect("application value within ceilings")
}
/// Decode one complete project status (temper/docs/design/client/forge/records.md).
#[must_use]
pub fn decode_project_status(bytes: &[u8], limits: &v1::Limits) -> Option<v1::ProjectStatus> {
    let mut reader = Reader::new(bytes);
    let record = v1::ProjectStatus::decode(limits, &mut reader).ok()?;
    if reader.is_empty() { Some(record) } else { None }
}

/// Encode a party's dial rows (temper/docs/design/client/forge/records.md).
#[must_use]
pub fn dials(record: &v1::Dials) -> Box<[u8]> {
    record.encode(&v1::CEILINGS).expect("application value within ceilings")
}
/// Decode one complete dials document (temper/docs/design/client/forge/records.md).
#[must_use]
pub fn decode_dials(bytes: &[u8], limits: &v1::Limits) -> Option<v1::Dials> {
    v1::Dials::decode(limits, &mut Reader::new(bytes)).ok()
}

/// Encode a project's decisions (temper/docs/design/client/forge/records.md).
#[must_use]
pub fn decisions(record: &v1::Decisions) -> Box<[u8]> {
    record.encode(&v1::CEILINGS).expect("application value within ceilings")
}
/// Decode one complete decisions document (temper/docs/design/client/forge/records.md).
#[must_use]
pub fn decode_decisions(bytes: &[u8], limits: &v1::Limits) -> Option<v1::Decisions> {
    let mut reader = Reader::new(bytes);
    let record = v1::Decisions::decode(limits, &mut reader).ok()?;
    if reader.is_empty() { Some(record) } else { None }
}

/// Encode the current value of a forge setting (client/forge/served.md).
#[must_use]
pub fn setting_answer(record: &v1::SettingAnswer) -> Box<[u8]> {
    record.encode(&v1::CEILINGS).expect("application value within ceilings")
}
/// Decode one complete forge setting answer.
#[must_use]
pub fn decode_setting_answer(bytes: &[u8], limits: &v1::Limits) -> Option<v1::SettingAnswer> {
    let mut reader = Reader::new(bytes);
    let record = v1::SettingAnswer::decode(limits, &mut reader).ok()?;
    if reader.is_empty() { Some(record) } else { None }
}
/// Encode the items of one pending proposal (client/forge/served.md).
#[must_use]
pub fn proposal_items_answer(record: &v1::ProposalItemsAnswer) -> Box<[u8]> {
    record.encode(&v1::CEILINGS).expect("application value within ceilings")
}
/// Decode one complete proposal items answer.
#[must_use]
pub fn decode_proposal_items_answer(bytes: &[u8], limits: &v1::Limits) -> Option<v1::ProposalItemsAnswer> {
    let mut reader = Reader::new(bytes);
    let record = v1::ProposalItemsAnswer::decode(limits, &mut reader).ok()?;
    if reader.is_empty() { Some(record) } else { None }
}

/// A goal reads its work as a goal (temper/docs/design/domain/agent/tools-goal.md, 1).
pub const GOAL_SCOPE: &[u8] =
    b"You are a goal: the work your person asked for, yours to plan and to change; you start no goal but an advisor.";
/// A goal asks for agreement before changes (temper/docs/design/domain/agent/agents.md, 2).
pub const GOAL_AGREED: &[u8] =
    b"The work is to be agreed: before anything is changed, ask your requester your plan with message, as a question, and wait for the answer.";

/// The first draft line's path, if nonempty (temper/docs/design/domain/goal-provenance.md, 2).
#[must_use]
pub fn goal_draft(words: &[u8]) -> Option<&[u8]> {
    let path = goal_line(words, b"Draft: ")?;
    if path.is_empty() { None } else { Some(path) }
}

/// The first chat line's task number, if valid (temper/docs/design/domain/goal-provenance.md, 2).
#[must_use]
pub fn goal_chat(words: &[u8]) -> Option<u64> {
    let number = goal_line(words, b"Chat: T")?;
    if number.is_empty() || (number.len() > 1 && number.first() == Some(&b'0')) {
        return None;
    }
    let mut value = 0_u64;
    for byte in number {
        if !byte.is_ascii_digit() {
            return None;
        }
        value = value.checked_mul(10)?.checked_add(u64::from(byte.checked_sub(b'0')?))?;
    }
    Some(value)
}

fn goal_line<'a>(words: &'a [u8], prefix: &[u8]) -> Option<&'a [u8]> {
    let mut start = 0;
    for end in 0..=words.len() {
        if end != words.len() && words.get(end) != Some(&b'\n') {
            continue;
        }
        let line = words.get(start..end).expect("line boundaries within the words");
        if let Some(rest) = line.strip_prefix(prefix) {
            return Some(rest.trim_ascii_end());
        }
        start = end.saturating_add(1);
    }
    None
}

/// Encode a person's devices (temper/docs/design/client/forge/records.md).
#[must_use]
pub fn devices(record: &v1::Devices) -> Box<[u8]> {
    record.encode(&v1::CEILINGS).expect("application value within ceilings")
}
/// Decode one whole devices document, refusing trailing bytes.
#[must_use]
pub fn decode_devices(bytes: &[u8], limits: &v1::Limits) -> Option<v1::Devices> {
    let mut reader = Reader::new(bytes);
    let record = v1::Devices::decode(limits, &mut reader).ok()?;
    if !reader.is_empty() {
        return None;
    }
    Some(record)
}

/// Encode a findings document (temper/docs/design/client/forge/records.md).
#[must_use]
pub fn findings(record: &v1::Findings) -> Box<[u8]> {
    record.encode(&v1::CEILINGS).expect("application value within ceilings")
}

/// Decode a complete findings document (temper/docs/design/client/forge/records.md).
#[must_use]
pub fn decode_findings(bytes: &[u8], limits: &v1::Limits) -> Option<v1::Findings> {
    let mut reader = Reader::new(bytes);
    let record = v1::Findings::decode(limits, &mut reader).ok()?;
    if reader.is_empty() { Some(record) } else { None }
}

/// Encode a finding read answer (temper/docs/design/client/forge/records.md).
#[must_use]
pub fn finding_answer(record: &v1::FindingAnswer) -> Box<[u8]> {
    record.encode(&v1::CEILINGS).expect("application value within ceilings")
}

/// Decode a complete finding read answer (temper/docs/design/client/forge/records.md).
#[must_use]
pub fn decode_finding_answer(bytes: &[u8], limits: &v1::Limits) -> Option<v1::FindingAnswer> {
    let mut reader = Reader::new(bytes);
    let record = v1::FindingAnswer::decode(limits, &mut reader).ok()?;
    if reader.is_empty() { Some(record) } else { None }
}

/// Decode a complete goal row part (temper/docs/design/client/forge/parts.md, 3).
#[must_use]
pub fn decode_goal_part(bytes: &[u8], limits: &v1::Limits) -> Option<v1::GoalPart> {
    let mut reader = Reader::new(bytes);
    let defaults: &[u8] = match v1::GoalPart::decode(limits, &mut reader) {
        Ok(part) if reader.is_empty() => return Some(part),
        Err(problem) if problem == v1::paths::GOAL_PART_OWN_BRANCH.problem(skein_codec::Reason::Short) => &[0; 8],
        Err(problem) if problem == v1::paths::GOAL_PART_ATTENTION.problem(skein_codec::Reason::Short) => &[0; 7],
        Err(problem) if problem == v1::paths::GOAL_CLOSING_TAG.problem(skein_codec::Reason::Short) => &[0; 6],
        Err(problem)
            if reader.is_empty() && problem == v1::paths::GOAL_PART_REDS_OWED.problem(skein_codec::Reason::Short) =>
        {
            &[0; 5]
        }
        Err(problem)
            if reader.is_empty() && problem == v1::paths::GOAL_PART_LIVE_TASKS.problem(skein_codec::Reason::Short) =>
        {
            &[0]
        }
        Ok(_) | Err(_) => return None,
    };
    let bytes = with_part_defaults(bytes, defaults)?;
    v1::GoalPart::decode(limits, &mut Reader::new(&bytes)).ok()
}

impl v1::GoalPart {
    /// A part without an independent count can still report reds as its attention.
    #[must_use]
    pub const fn reds_owed(&self) -> u32 {
        if self.reds_owed == 0
            && let Some(v1::Attention::Reds(reds)) = &self.attention
        {
            return reds.owed;
        }
        self.reds_owed
    }
}

/// Decode a complete milestone row part (temper/docs/design/client/forge/parts.md, 3).
#[must_use]
pub fn decode_milestone_part(bytes: &[u8], limits: &v1::Limits) -> Option<v1::MilestonePart> {
    let mut reader = Reader::new(bytes);
    let defaults: &[u8] = match v1::MilestonePart::decode(limits, &mut reader) {
        Ok(part) if reader.is_empty() => return Some(part),
        Err(problem) if problem == v1::paths::MILESTONE_PART_ATTENTION.problem(skein_codec::Reason::Short) => &[0; 3],
        Err(problem) if problem == v1::paths::MILESTONE_PART_LIVE_GOALS.problem(skein_codec::Reason::Short) => &[0; 2],
        Err(problem)
            if reader.is_empty()
                && problem == v1::paths::MILESTONE_PART_WAITING_GOALS.problem(skein_codec::Reason::Short) =>
        {
            &[0]
        }
        Ok(_) | Err(_) => return None,
    };
    let bytes = with_part_defaults(bytes, defaults)?;
    v1::MilestonePart::decode(limits, &mut Reader::new(&bytes)).ok()
}

/// Decode a complete change row part (temper/docs/design/client/forge/parts.md, 3).
#[must_use]
pub fn decode_change_part(bytes: &[u8], limits: &v1::Limits) -> Option<v1::ChangePart> {
    let mut reader = Reader::new(bytes);
    let defaults: &[u8] = match v1::ChangePart::decode(limits, &mut reader) {
        Ok(part) if reader.is_empty() => return Some(part),
        Err(problem)
            if reader.is_empty()
                && problem == v1::paths::CHANGE_PART_GOAL_BRANCH_LANDING.problem(skein_codec::Reason::Short) =>
        {
            &[0; 4]
        }
        Err(problem)
            if reader.is_empty() && problem == v1::paths::CHANGE_PART_RECIPE.problem(skein_codec::Reason::Short) =>
        {
            &[0; 3]
        }
        Err(problem)
            if reader.is_empty() && problem == v1::paths::CHANGE_PART_STEP.problem(skein_codec::Reason::Short) =>
        {
            &[0; 2]
        }
        Err(problem)
            if reader.is_empty() && problem == v1::paths::CHANGE_PART_DOING.problem(skein_codec::Reason::Short) =>
        {
            &[0]
        }
        Ok(_) | Err(_) => return None,
    };
    let bytes = with_part_defaults(bytes, defaults)?;
    let mut reader = Reader::new(&bytes);
    let part = v1::ChangePart::decode(limits, &mut reader).ok()?;
    // A text field shares its option tag's path. Padding must not complete
    // a truncated payload at either field being defaulted.
    if reader.is_empty() && part.doing.is_none() && (defaults.len() <= 2 || part.recipe.is_none()) {
        Some(part)
    } else {
        None
    }
}

/// Decode a complete need row part (temper/docs/design/client/forge/parts.md, 3).
#[must_use]
pub fn decode_need_part(bytes: &[u8], limits: &v1::Limits) -> Option<v1::NeedPart> {
    let mut reader = Reader::new(bytes);
    let defaults: &[u8] = match v1::NeedPart::decode(limits, &mut reader) {
        Ok(part) if reader.is_empty() => return Some(part),
        Err(problem)
            if reader.is_empty() && problem == v1::paths::NEED_PART_PATH.problem(skein_codec::Reason::Short) =>
        {
            &[0; 5]
        }
        Err(problem)
            if reader.is_empty() && problem == v1::paths::NEED_PART_CARD.problem(skein_codec::Reason::Short) =>
        {
            &[0]
        }
        Ok(_) | Err(_) => return None,
    };
    let bytes = with_part_defaults(bytes, defaults)?;
    v1::NeedPart::decode(limits, &mut Reader::new(&bytes)).ok()
}

// Opaque parts carry the owner's version only. Default only a tail ending
// exactly at the start of a defaulted field, not a truncated value in it.
fn with_part_defaults(bytes: &[u8], tail: &[u8]) -> Option<Box<[u8]>> {
    let mut out = skein_lib::Writer::new(bytes.len().checked_add(tail.len())?);
    out.put(bytes).ok()?;
    out.put(tail).ok()?;
    Some(out.finish())
}

/// Encode a milestone's totals (temper/docs/design/domain/milestones.md, 7).
#[must_use]
pub fn milestone_answer(record: &v1::MilestoneAnswer) -> Box<[u8]> {
    record.encode(&v1::CEILINGS).expect("application value within ceilings")
}
/// Decode one complete milestone answer.
#[must_use]
pub fn decode_milestone_answer(bytes: &[u8], limits: &v1::Limits) -> Option<v1::MilestoneAnswer> {
    let mut reader = Reader::new(bytes);
    let record = v1::MilestoneAnswer::decode(limits, &mut reader).ok()?;
    if reader.is_empty() { Some(record) } else { None }
}

/// Encode a history page or refusal (temper/docs/design/domain/landing-history.md, 5.1).
#[must_use]
pub fn history_answer(record: &v1::HistoryAnswer) -> Box<[u8]> {
    record.encode(&v1::CEILINGS).expect("application value within ceilings")
}
/// Decode one complete history answer.
#[must_use]
pub fn decode_history_answer(bytes: &[u8], limits: &v1::Limits) -> Option<v1::HistoryAnswer> {
    let mut reader = Reader::new(bytes);
    let record = v1::HistoryAnswer::decode(limits, &mut reader).ok()?;
    if reader.is_empty() { Some(record) } else { None }
}
