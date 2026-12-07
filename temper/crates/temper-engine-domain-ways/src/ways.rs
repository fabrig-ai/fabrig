//! Ways documents and settings overlays (temper/docs/design/protocol/configuration/settings.md, 8).
use crate::{Card, Path};
use alloc::boxed::Box;
pub use temper_protocol_ways::GalleryKind;
/// An item of temper's kinds, as jig's `ChangeSettings` carries one.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Item {
    pub kind: u32,
    pub scope: u32,
    pub number: u32,
    pub edit: Edit,
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Edit {
    Set(Value),
    Remove,
}

/// One offered way and its path for the reader (temper/docs/design/client/forge/records.md, 13).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct WayRow {
    pub name: Box<[u8]>,
    pub headline: Box<[u8]>,
    pub line: Option<Box<[u8]>>,
    pub exit: Option<temper_engine_domain_forge_vocabulary::CopyExitKind>,
    pub takes: Box<[temper_engine_domain_forge_vocabulary::CopyExitTake]>,
    pub path: Option<Path>,
    pub faults: Box<[Box<[u8]>]>,
}

/// The judgement and the offered paths at the copy's head
/// (temper/docs/design/domain/copies/ways.md, 3).
#[derive(PartialEq, Eq, Hash, Debug)]
pub struct CopyWays {
    pub commit: skein_forge::api::Commit,
    pub read: bool,
    pub ways: Box<[WayRow]>,
    pub omitted: Box<[Box<[u8]>]>,
    pub faults: Box<[Box<[u8]>]>,
    pub past: u32,
    pub exits: Box<[temper_engine_domain_forge_vocabulary::CopyExitView]>,
    pub composed: Box<[Box<[u8]>]>,
}

/// One gallery entry over this project (temper/docs/design/client/forge/records.md, 13).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct GalleryRow {
    pub name: Box<[u8]>,
    pub kind: GalleryKind,
    pub line: Box<[u8]>,
    pub needs: Option<Box<[u8]>>,
    pub files: Box<[Box<[u8]>]>,
    pub path: Option<Path>,
}

/// The live change written from a batch of ways (temper/docs/design/domain/forge/change/written.md, 7).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct WaysWriting {
    pub task: u64,
    pub title: Box<[u8]>,
}

/// The explicit default of the catalogue that supplied the offer, when known.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct WrittenDefault {
    pub key: Option<Box<[u8]>>,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct WaysDocument {
    pub project: u32,
    pub own: Path,
    pub rules: crate::PathRules,
    pub may_change: bool,
    pub files: Box<[RepositoryFile]>,
    pub offered: Box<[WayRow]>,
    pub gallery: Box<[GalleryRow]>,
    pub writing: Option<WaysWriting>,
    pub own_ways: bool,
    pub written_default: Option<WrittenDefault>,
    pub classes: Option<temper_protocol_reaches::Classes>,
    pub stock: Option<temper_engine_domain_forge_vocabulary::DotTemperRefusal>,
}

/// The project's train methods held by its home's `ways.toml` (temper/docs/design/domain/landing-share.md, 4).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct HeldCombine {
    pub home: Box<[u8]>,
    pub revision: temper_engine_domain_forge_vocabulary::ChecksRevision,
    pub main: temper_engine_domain_forge_vocabulary::LandingCombine,
    pub other: temper_engine_domain_forge_vocabulary::LandingCombine,
}

/// The saved and in-force sources of a repository's gates and tiers
/// (temper/docs/design/client/forge/records.md, A project's ways).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct RepositoryFile {
    pub forge: u16,
    pub repository: u32,
    pub name: Box<[u8]>,
    pub stored: FileState,
    pub taken: Option<temper_engine_domain_forge_vocabulary::ChecksRevision>,
    pub refused: Option<temper_engine_domain_forge_vocabulary::DotTemperRefusal>,
    pub not_taken: Option<temper_engine_domain_forge_vocabulary::DotTemperRefusal>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum FileState {
    Unread,
    Absent(temper_engine_domain_forge_vocabulary::ChecksRevision),
    Held(temper_engine_domain_forge_vocabulary::ChecksRevision),
}

/// A view's answer (client/pages/chat/conversation.md, 3).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum View {
    Way(WayView),
    Path(Path),
    Proposal { before: Path, after: Path },
    Charter { charter: u32, card: Card },
    Rule { kind: u32, number: u32, card: Card },
    Roles(Box<[(u32, Card)]>),
    NotDrawn(Box<[u8]>), // one line, at most 512 bytes
}

/// One way drawn for the reader (temper/docs/design/domain/copies/ways.md, 4).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct WayView {
    pub name: Box<[u8]>,
    pub line: Box<[u8]>,
    pub path: Path,
    pub current: bool,
}

use skein_lib::{List, Map};
use temper_engine_domain_forge_vocabulary::settings::{Held, Value};

/// Held rules after the edits: deployment order, then the project's numbers.
/// Removed project rules fall back to the stock's every-project rule.
#[must_use]
pub fn laid(rules: &[Held], stock: &[Held], project: u32, items: &[Item]) -> Box<[Held]> {
    let mut result = List::uncapped();
    let mut own = Map::uncapped();
    for held in rules {
        if held.scope == 0 {
            result.push(held.clone()).expect("held deployment rules");
        } else if held.scope == project {
            own.insert(held.number, held.rule.clone()).expect("held project rules");
        }
    }
    for item in items {
        if item.kind != 2 || item.scope != project {
            continue;
        }
        match &item.edit {
            Edit::Set(value) => match value {
                Value::Rule(rule) => {
                    own.insert(item.number, rule.clone()).expect("edited project rule");
                }
                Value::Charter(_)
                | Value::Goal(_)
                | Value::Questions(_)
                | Value::CharterWords(_)
                | Value::Classes(_)
                | Value::ProjectAreas(_)
                | Value::AgentFigures(_)
                | Value::Landing(_)
                | Value::Gates(_)
                | Value::Limits(_)
                | Value::StatusAgent(_)
                | Value::Welcome(_)
                | Value::ProjectTriager(_)
                | Value::Dependency(_)
                | Value::Follow(_)
                | Value::ProjectWords
                | Value::Ways => {}
            },
            Edit::Remove => {
                own.remove(&item.number);
                for held in stock {
                    if held.number == item.number {
                        own.insert(item.number, held.rule.clone()).expect("stock project rule");
                        break;
                    }
                }
            }
        }
    }
    for (&number, rule) in &own {
        result.push(Held { scope: project, number, rule: rule.clone() }).expect("project rules by number");
    }
    result.into_boxed()
}

/// The watched subject of a project's ways, outside every other subject's bits.
#[must_use]
pub const fn subject(project: u32) -> u64 {
    let [a, b, c, d] = project.to_le_bytes();
    (1 << 62) | (1 << 38) | u64::from_le_bytes([a, b, c, d, 0, 0, 0, 0])
}
