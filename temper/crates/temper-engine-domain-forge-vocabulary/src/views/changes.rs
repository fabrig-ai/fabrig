//! A project's whole queues and retained titles (temper/docs/design/domain/forge/queues.md;
//! temper/docs/design/client/forge/records.md; temper/docs/design/client/forge/README.md, 3).
use alloc::boxed::Box;
use skein_lib::Wall;

/// Bounded task names on changes rows (client/forge/records.md, Where each row came from).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ChangeFrom {
    pub task: u64,
    pub title: Box<[u8]>,
}

/// The piece a landed change belongs to, and its nearest enclosing piece.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct WorkLanding {
    pub piece: ChangeFrom,
    pub inside: Option<ChangeFrom>,
}

impl WorkLanding {
    /// Names supplied at registration by Jig, not by a later task read.
    #[expect(clippy::manual_map, reason = "the projection spells out optional facts without closures")]
    pub fn from_context(context: &jig_domain_core_vocabulary::tasks::RunContext) -> Option<Self> {
        let (piece, enclosing) = context.work_lineage.split_first()?;
        if context.work_root != Some(piece.task) || piece.flags.conversation {
            return None;
        }
        let inside = match enclosing.first() {
            Some(row) => Some(ChangeFrom { task: row.task, title: row.title.clone() }),
            None => None,
        };
        Some(Self { piece: ChangeFrom { task: piece.task, title: piece.title.clone() }, inside })
    }
}

pub(crate) fn work_title_bytes(work: Option<&WorkLanding>) -> usize {
    let Some(work) = work else { return 0 };
    let inside = match &work.inside {
        Some(row) => row.title.len(),
        None => 0,
    };
    work.piece.title.len().saturating_add(inside)
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ChangesSigned {
    pub person: u64,
    pub head: [u8; 32],
    pub at: Wall,
    pub name: Option<Box<[u8]>>,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ChangesView {
    pub catching_up: Option<crate::CatchingUp>,
    pub project: u32,
    pub landing: Box<[u8]>,
    pub queues: Box<[ChangesQueue]>,
    pub more: u32,
    pub landed: Box<[ChangesLanded]>,
    pub landed_more: u32,
    pub landed_default: Box<[ChangesLanded]>,
    pub landed_default_more: u32,
    pub landed_signoffs: Option<ChangesSignOffHistory>,
    pub attending: Box<[ChangesAttending]>,
    pub attending_more: u32,
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ChangesAttending {
    pub task: u64,
    pub title: Box<[u8]>,
    pub since: Wall,
    pub attention: temper_client_protocol_wire::v1::Attention,
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ChangesQueue {
    pub repository: Box<[u8]>,
    pub branch: Box<[u8]>,
    pub red: bool,
    pub changes: Box<[ChangesQueued]>,
    pub way: temper_engine_domain_forge_change::Way,
    pub in_flight: Option<TrainLanding>,
    pub waiting: u32,
    pub home: bool,
    pub batch: Box<[ChangesQueued]>,
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct TrainLanding {
    pub goal: Option<ChangeFrom>,
    pub chat: Option<ChangeFrom>,
    pub milestone: Option<ChangeFrom>,
    pub task: u64,
    pub member: u64,
    pub round: u16,
    pub step: super::LandingStep,
    pub probe: Option<[u8; 32]>,
    pub title: Box<[u8]>,
    pub ready_since: Wall,
    pub members: u16,
    pub since: Wall,
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ChangesQueued {
    pub goal: Option<ChangeFrom>,
    pub chat: Option<ChangeFrom>,
    pub milestone: Option<ChangeFrom>,
    pub task: u64,
    pub title: Box<[u8]>,
    pub ready_since: Wall,
    pub checks_since: Option<Wall>,
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ChangesLanded {
    pub work: Option<WorkLanding>,
    pub goal: Option<ChangeFrom>,
    pub chat: Option<ChangeFrom>,
    pub milestone: Option<ChangeFrom>,
    pub signed: Box<[ChangesSigned]>,
    pub task: u64,
    pub title: Box<[u8]>,
    pub at: Wall,
    pub commit: [u8; 32],
    pub default_branch: bool,
}

/// The verification log's bounded landing-branch history for Team (client/forge/records.md, 9).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ChangesSignOffHistory {
    pub rows: Box<[ChangesSignOff]>,
    pub more: u32,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ChangesSignOff {
    pub task: u64,
    pub at: Wall,
    pub signed: Box<[u64]>,
}

/// The changed rows' owned titles and attention payloads, beside their slice.
pub(super) fn attending_bytes(rows: &[ChangesAttending]) -> usize {
    use temper_client_protocol_wire::v1::{Attention, AttentionForgeHeld, Hold};
    let mut size = size_of_val(rows);
    for row in rows {
        let attention = match &row.attention {
            Attention::ForgeHeld(AttentionForgeHeld { hold: Hold::Authority(authority), .. })
            | Attention::ForgeHeldRepairing(AttentionForgeHeld { hold: Hold::Authority(authority), .. }) => {
                authority.reason.len()
            }
            Attention::Held(held) | Attention::HeldRepairing(held) => held.hold.len(),
            Attention::CloseRepairing(repair) => match &repair.refusal {
                Some(failures) => {
                    let mut size = size_of_val(failures.names.as_slice());
                    for name in &failures.names {
                        size = size.saturating_add(name.len());
                    }
                    size_of_val(repair.as_ref()).saturating_add(size)
                }
                None => size_of_val(repair.as_ref()),
            },
            Attention::ForgeHeld(_)
            | Attention::ForgeHeldRepairing(_)
            | Attention::Repairing(_)
            | Attention::Failed(_)
            | Attention::Reds(_) => 0,
        };
        size = size.saturating_add(row.title.len()).saturating_add(attention);
    }
    size
}
