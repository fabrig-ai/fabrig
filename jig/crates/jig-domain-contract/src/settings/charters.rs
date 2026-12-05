//! Settings values shared with application judgements (domain/engine/settings-application.md, 1).
use super::Model;
use crate::ops::{HostKind, Reasons, Tools, WakePolicy};
use crate::parts::Document;
use alloc::boxed::Box;

/// The kinds a run's charter permits.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum HostKinds {
    /// Only workers may host the run.
    Workers,
    /// Only the engine may host the run.
    Engine,
    /// Either kind may host the run.
    Both,
}

impl HostKinds {
    /// Whether a host kind is allowed by the charter.
    #[must_use]
    pub const fn allows(self, kind: HostKind) -> bool {
        match self {
            HostKinds::Workers => match kind {
                HostKind::Worker => true,
                HostKind::Engine => false,
            },
            HostKinds::Engine => match kind {
                HostKind::Worker => false,
                HostKind::Engine => true,
            },
            HostKinds::Both => true,
        }
    }
}

/// A charter's part: instructions for runs whose reasons meet `on`
/// (jig/docs/design/domain/tasks/messages.md, 6).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct CharterPart {
    /// Nonempty, known bits (`Reasons::is_known`).
    pub on: Reasons,
    pub instructions: Box<[u8]>,
}
/// One numbered charter offered by the deployment, with its documents
/// (protocol/configuration-engine.md, 1; domain/engine/settings.md, 9).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Charter {
    pub name: Option<Box<[u8]>>,
    pub rest: bool,
    pub number: u32,
    pub policy: RunPolicy,
    pub hosts: HostKinds,
    pub spend: u64,
    /// Its default wake policy, which a task made under it takes when its batch entry names none (domain/tasks/messages.md, 3).
    pub wake: WakePolicy,
    pub documents: Box<[Document]>,
    pub parts: Box<[CharterPart]>,
}

/// Root-owned charter policy, independent of Smith's run vocabulary.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
#[expect(clippy::struct_excessive_bools, reason = "independent charter grants and run behavior")]
pub struct RunPolicy {
    pub instructions: Box<[u8]>,
    pub waiting: skein_lib::Duration,
    pub resume: bool,
    /// Zero leaves the bound to the agent.
    pub turns: u32,
    /// Zero leaves the bound to the agent.
    pub time: skein_lib::Duration,
    /// The turns and time of each run kept for finishing once the rest of
    /// its budget is spent.
    pub reserve_turns: u32,
    pub reserve_time: skein_lib::Duration,
    pub model: Model,
    pub alternatives: Box<[Model]>,
    pub inspect: bool,
    pub modify: bool,
    pub shell: bool,
    pub agents: bool,
    pub call_timeout: skein_lib::Duration,
    /// The host families its runs are offered, a mask of the configured `ToolFamilies` as a
    /// task's authority's tools are; a family it or the task's authority leaves out is not
    /// offered (domain/engine/executors.md, 1).
    pub tools: Tools,
}

impl RunPolicy {
    /// Every family: the identity under a task's authority, and what a decoder whose
    /// record carries no mask fills in.
    pub const EVERY_FAMILY: Tools = Tools(u64::MAX);

    /// Each bound set by the charter must leave room above its finishing reserve.
    #[must_use]
    pub fn bounds_hold_reserve(&self) -> bool {
        (self.turns == 0 || self.turns > self.reserve_turns)
            && (self.time == skein_lib::Duration::ZERO || self.time > self.reserve_time)
    }
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Overlay {
    pub rest: Option<bool>,
    pub model: Option<Model>,
    pub alternatives: Option<Box<[Model]>>,
    pub inspect: Option<bool>,
    pub modify: Option<bool>,
    pub shell: Option<bool>,
    pub agents: Option<bool>,
    pub tools: Option<Tools>,
    pub hosts: Option<HostKinds>,
    pub waiting: Option<skein_lib::Duration>,
    pub resume: Option<bool>,
    /// `None` follows the default; `Some(0)` leaves the bound to the agent.
    pub turns: Option<u32>,
    /// `None` follows the default; an explicit zero leaves the bound to the agent.
    pub time: Option<skein_lib::Duration>,
    pub reserve_turns: Option<u32>,
    pub reserve_time: Option<skein_lib::Duration>,
    pub call_timeout: Option<skein_lib::Duration>,
    pub spend: Option<u64>,
    pub documents: Option<Box<[Document]>>,
    pub instructions: Box<[u8]>,
    pub parts: Box<[CharterPart]>,
}
impl Overlay {
    #[must_use]
    pub fn empty() -> Self {
        Self {
            rest: None,
            model: None,
            alternatives: None,
            inspect: None,
            modify: None,
            shell: None,
            agents: None,
            tools: None,
            hosts: None,
            waiting: None,
            resume: None,
            turns: None,
            time: None,
            reserve_turns: None,
            reserve_time: None,
            call_timeout: None,
            spend: None,
            documents: None,
            instructions: Box::new([]),
            parts: Box::new([]),
        }
    }
}

/// The bytes a charter's parts add to its stored policy: each part's own size, its
/// instructions and the two bytes of the blank line that joins them
/// (jig/docs/design/protocol/limits.md).
#[must_use]
pub fn parts_owned_bytes(parts: &[CharterPart]) -> Option<u64> {
    let mut bytes = u64::try_from(parts.len()).ok()?.checked_mul(u64::try_from(size_of::<CharterPart>()).ok()?)?;
    for part in parts {
        bytes = bytes.checked_add(u64::try_from(part.instructions.len()).ok()?)?.checked_add(2)?;
    }
    Some(bytes)
}
