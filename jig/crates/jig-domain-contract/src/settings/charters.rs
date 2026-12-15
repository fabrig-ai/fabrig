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

/// Root-owned charter policy, independent of smith's run vocabulary (domain/tasks/models.md, 6).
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
    /// If absent, the first phase's sub-agents take its order's other models.
    pub subagents: Option<Box<[Model]>>,
    /// If absent, every run takes the first phase.
    pub later: Option<Box<CharterLater>>,
}

/// The later phase's order and optional sub-agents (domain/tasks/models.md, 6).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct CharterLater {
    pub model: Model,
    pub alternatives: Box<[Model]>,
    /// If absent, follows the charter's `subagents`.
    pub subagents: Option<Box<[Model]>>,
}

impl RunPolicy {
    /// Every family: the identity under a task's authority, and what a decoder whose
    /// record carries no mask fills in.
    pub const EVERY_FAMILY: Tools = Tools(u64::MAX);

    /// Whether a run takes the later phase.
    #[must_use]
    pub fn takes_later(&self, first: bool) -> bool {
        !first && !self.resume && self.later.is_some()
    }

    /// The main and alternatives of the phase, falling back to the first order.
    #[must_use]
    pub fn order(&self, later: bool) -> (&Model, &[Model]) {
        if later && let Some(later) = &self.later {
            return (&later.model, &later.alternatives);
        }
        (&self.model, &self.alternatives)
    }

    /// The phase's explicit list, if it does not take its order's other models.
    #[must_use]
    pub fn phase_subagents(&self, later: bool) -> Option<&[Model]> {
        if later
            && let Some(later) = &self.later
            && later.subagents.is_some()
        {
            return later.subagents.as_deref();
        }
        self.subagents.as_deref()
    }

    /// Records in all the charter's lists, without phase fallback or deduplication.
    #[must_use]
    pub fn model_lists(&self) -> [&[Model]; 6] {
        let (later, alternatives, subagents) = match &self.later {
            Some(phase) => (
                core::slice::from_ref(&phase.model),
                phase.alternatives.as_ref(),
                phase.subagents.as_deref().unwrap_or(&[]),
            ),
            None => (&[][..], &[][..], &[][..]),
        };
        [
            core::slice::from_ref(&self.model),
            &self.alternatives,
            self.subagents.as_deref().unwrap_or(&[]),
            later,
            alternatives,
            subagents,
        ]
    }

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
    /// Absent follows the default; present none clears it; a list replaces it.
    pub subagents: Option<Option<Box<[Model]>>>,
    /// Absent follows the default; present none clears it; a phase replaces it.
    pub later: Option<Option<Box<CharterLater>>>,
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
            subagents: None,
            later: None,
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
