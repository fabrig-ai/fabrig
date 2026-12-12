//! A way's file, offers, stock and work records (temper/docs/design/protocol/way-file.md).
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
extern crate alloc;

mod fault;
pub mod goals;
mod way_checks;
mod way_copy;
mod way_defaults;
mod way_doing;
mod way_exits;
mod way_gallery;
mod way_grant;
mod way_hears;
mod way_landing;
mod way_llm;
mod way_names;
mod way_reaches;
mod way_recipe;
mod way_record;
mod way_share;
mod way_stock;
mod way_toml;
mod way_types;
mod ways;

pub use fault::Fault;
pub use jig_domain_contract::ops::text::{CadenceFault, read_amount, read_cadence, read_deadline};
pub use way_copy::{NoWayCopy, WayCopy, way_copy};
pub use way_doing::{DOING_BYTES, read_doing, write_doing};
pub use way_exits::{exit_kind, exits, lands_first};
pub use way_gallery::{GalleryEntry, GalleryFile, GalleryKind, gallery, gallery_reference};
pub use way_grant::{Grant, GrantValue, GrantedValue, ReadGrant, read_grant, read_grant_with_warnings, write_grant};
pub use way_hears::{HEARS_LIMIT, HeardKind, HeardTopic, Hears, HearsFault, read_heard_topic, read_hears, write_hears};
pub use way_llm::{read_llm, write_llm};
pub use way_names::way_file_reference;
pub use way_reaches::{read_classes, write_classes};
pub use way_record::{read_change, read_landing, write_change, write_landing};
pub use way_stock::{STOCK_LAND, stock_chat, stock_defaults, stock_ways, stock_ways_toml};
pub use way_types::{
    AgentCharter, Approval, CatchUp, CharterScope, Combine, ComposedPart, ContractKind, DefaultRule, DefaultSet,
    Defaults, Edge, Executor, Exit, ExitKind, Freshness, GateCharter, GateFrom, Holding, Into, Landing, Name, Producer,
    ProjectCombine, Questions, Recipe, ResolvedLanding, Share, StockWay, Take, Wake, Way, WayChange, WayGate, WayLlm,
    WayModel, WayRule, WaysToml,
};
pub use ways::{batch_ways_toml, charter_names, read_way, read_ways_toml};

const FAULTS: u32 = 16;

pub mod judgement {
    //! The repository judgement uses these stages of the same reader to check links
    //! in the tree between parse phases, before the faults are reported.
    pub use crate::fault::{Report, grouped};
    pub use crate::way_checks::find;
    pub use crate::way_grant::{GRANT_VALUES_LIMIT, GRANT_WAYS_LIMIT, read_role_grant};
    pub use crate::way_toml::{File, as_table, line, name_words, open_toml};
    pub use crate::ways::{offer_names, offers, way, way_path};

    /// The path of the repository's offers and defaults.
    pub const WAYS_TOML: &[u8] = b".temper/ways.toml";
    /// The directory of the repository's way files.
    pub const WAYS: &[u8] = b".temper/ways";
    /// One file's read bound, also held by the repository reading.
    pub const FILE_BYTES: u32 = 65_536;
}

use judgement::{FILE_BYTES, WAYS, WAYS_TOML};
