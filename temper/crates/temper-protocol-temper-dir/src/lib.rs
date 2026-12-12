//! A repository's `.temper/` at one commit (temper/docs/design/protocol/temper-dir.md, 2–8).
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
extern crate alloc;

use alloc::boxed::Box;
use temper_protocol_ways::judgement::{FILE_BYTES, WAYS, WAYS_TOML};

mod areas;
mod charter;
mod ci;
mod judge;
mod landing;
mod reading;
mod role;
mod toml_write;
mod way_judgement;

pub use areas::{AREAS_TOML, AreasFile, FileArea, read_areas, write_areas};
pub use charter::{CharterRoom, DeploymentCharters, FloorReviewer, read_charter_file, read_project_charter};
pub use ci::{CI_TOML, CiBranch, CiFile, CiFormat, CiGate, CiReport, CiTier, Workflows, read_ci};
pub use judge::{judge_files, judge_files_with_omissions};
pub use landing::{FileRule, LANDING_TOML, LandingFile, landing_file_checks, read_landing_file};
pub use reading::{MethodFile, Reading, Unread};
pub use role::{RoleFile, RoleLines, read_role_file};
pub use temper_engine_domain_room::WakeRoom;
pub use temper_protocol_ways::{
    AgentCharter, Approval, CatchUp, CharterScope, ComposedPart, ContractKind, DOING_BYTES, DefaultRule, DefaultSet,
    Defaults, Edge, Executor, Exit, ExitKind, Fault, Freshness, GateCharter, GateFrom, Holding, Into, Landing, Name,
    Producer, Questions, Recipe, ResolvedLanding, STOCK_LAND, StockWay, Take, Wake, Way, WayChange, WayGate, WayLlm,
    WayModel, WayRule, WaysToml, exit_kind, exits, lands_first, read_change, read_classes, read_doing, read_landing,
    read_llm, read_way, read_ways_toml, stock_chat, stock_defaults, stock_ways, write_change, write_classes,
    write_doing, write_landing, write_llm,
};

const ROOT: &[u8] = b".temper";
const CHARTERS: &[u8] = b".temper/charters";
const HOOKS: &[u8] = b".temper/hooks";
pub const ROLES: &[u8] = b".temper/roles";
const DIRECTORIES: [&[u8]; 4] = [CHARTERS, HOOKS, ROLES, WAYS];
const METHOD: [&[u8]; 6] = [AREAS_TOML, CHARTERS, LANDING_TOML, ROLES, WAYS, WAYS_TOML];
const FILES: u32 = 64;
const TOTAL_BYTES: u32 = 524_288;
const READER: &[u8] = b"temper-engine";

/// The repository's place in the project's method.
#[derive(Debug, PartialEq, Eq)]
pub enum Home {
    Here,
    Elsewhere { name: Box<[u8]> },
    None,
}

/// A tree's method and CI presence, and its first sixteen warnings and faults, with the fault count past them.
#[derive(Debug, PartialEq, Eq, Hash)]
pub struct Verdict {
    pub method: bool,
    pub ci: bool,
    pub faults: Box<[Fault]>,
    pub more: u32,
    pub warnings: Box<[Fault]>,
}

/// What the comparison shows of `.temper/`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Touch {
    Ci,
    Method,
    Temper,
    None,
    Unknown,
}

/// Classify the paths a comparison names; `whole` means none were omitted.
#[must_use]
pub fn touched(paths: &[Box<[u8]>], whole: bool) -> Touch {
    let mut method = false;
    let mut temper = false;
    for path in paths {
        if path.as_ref() == CI_TOML {
            return Touch::Ci;
        }
        method |= path.as_ref() == AREAS_TOML
            || path.as_ref() == LANDING_TOML
            || path.starts_with(b".temper/landing.toml/")
            || path.as_ref() == WAYS_TOML
            || path.starts_with(b".temper/ways/")
            || path.starts_with(b".temper/charters/")
            || path.as_ref() == ROLES
            || path.starts_with(b".temper/roles/");
        temper |= path.starts_with(b".temper/");
    }
    if method {
        Touch::Method
    } else if temper {
        Touch::Temper
    } else if whole {
        Touch::None
    } else {
        Touch::Unknown
    }
}
