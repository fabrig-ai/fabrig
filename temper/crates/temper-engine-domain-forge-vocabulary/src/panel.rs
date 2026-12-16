//! The connector's whole change document (domain/forge/change/panel.md, 1; client/forge/README.md, 2.1).
use alloc::boxed::Box;
use temper_engine_domain_forge_change as change;

/// Tasks ahead of a queued change (client/forge/records.md).
pub const PANEL_AHEAD: u32 = 64;
/// Gates in a change document (client/forge/records.md).
pub const PANEL_GATES: u32 = 64;
/// Bytes in each repository or branch name (client/forge/records.md).
pub const PANEL_NAME_BYTES: u32 = 1024;
/// Subjects marked together (domain/root.md, section 9).
pub const MARKED: u32 = 32;

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum PanelStep {
    Ended,
    Ready {
        landing: Option<u64>,
    },
    Preparing {
        landing: Option<u64>,
    },
    Taking,
    Producing,
    Opening,
    Recreating,
    Reopening,
    Checking,
    Gating,
    Queued {
        place: u32,
        ahead: Box<[u64]>,
    },
    First,
    Updating,
    Resolving,
    /// The displayed reason, without the repair brief's evidence.
    Repairing(temper_client_protocol_wire::v1::Reason),
    Landing,
    Landed {
        merge: [u8; 32],
    },
    Verifying {
        merge: [u8; 32],
        tiers: Box<[Box<[u8]>]>,
    },
    Red {
        merge: [u8; 32],
        tiers: Box<[Box<[u8]>]>,
    },
    Cleared {
        merge: [u8; 32],
        tiers: Box<[Box<[u8]>]>,
        uncleared: bool,
    },
}
impl PanelStep {
    /// Project the repair reason shared by the change panel and row attention.
    #[must_use]
    pub fn repairing(why: &change::Repair) -> Self {
        Self::Repairing(crate::parts::reason_to_record(why))
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct PanelGate {
    pub number: u64,
    pub kind: change::GateKind,
    pub blocking: bool,
    pub verdict: change::Status,
}
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct PanelUsed {
    pub used: u32,
    pub limit: u32,
}
/// A change's questions (domain/forge/change/questions.md, 1; client/forge/records.md).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct PanelQuestions {
    pub route: change::Route,
    pub taken: PanelUsed,
    pub open: Box<[PanelQuestion]>,
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct PanelQuestion {
    pub asker: u64,
    pub number: u64,
    pub line: Box<[u8]>,
    pub stands: PanelStands,
}
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum PanelStands {
    Taken,
    Asked,
    Held { blocked: Option<change::Blocked> },
}
/// Last judged reviews, unsaved and bound to the merge head (domain/forge/change/gates.md, 2).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ReviewFacts {
    pub size: Option<skein_forge::api::Size>,
    pub head: Option<[u8; 32]>,
    pub reviews_complete: bool,
    pub reviewers: Box<[crate::Reviewer]>,
    pub unmapped: Box<[UnmappedReview]>,
}
/// A forge account without a verified project person; its display name grants nothing.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct UnmappedReview {
    pub account: u64,
    pub head: [u8; 32],
    pub verdict: skein_forge::api::Verdict,
}
/// Whether the current head's reviews have been read whole.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ReviewRead {
    /// No judged reviews at the current head, including after restart.
    Unread,
    /// Reviews were read only in part.
    Incomplete,
    /// The current head's review set was read whole.
    Complete,
}
/// One enforcing landing rule's approval requirement and its counted reviews.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct PanelApproval {
    pub scope: u32,
    pub rule: u32,
    pub role: u32,
    pub freshness: crate::JudgeFreshness,
    pub required: u32,
    pub read: ReviewRead,
    pub counted: Box<[crate::Reviewer]>,
    pub remaining: Option<u32>,
    pub refused: bool,
}
/// Why a change waits (domain/forge/room.md, 7).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum PanelWait {
    OutboxRoom,
}

/// The pushed source and selected head (domain/forge/change/opened.md, 6).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct PanelSource {
    pub branch: Box<[u8]>,
    pub at: Option<[u8; 32]>,
    pub kept: Option<[u8; 32]>,
}
/// A direct change's comparison at the displayed head (domain/forge/change/direct.md, 7).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct PanelCompare {
    pub base: [u8; 32],
    pub files: Box<[Box<[u8]>]>,
    pub changed: u32,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Panel {
    pub landing_held: bool,
    pub way: change::Way,
    pub in_landing: Option<u64>,
    pub task: u64,
    pub forge: u16,
    pub owner: Box<[u8]>,
    pub name: Box<[u8]>,
    pub branch: Box<[u8]>,
    pub landing: Box<[u8]>,
    pub head: Option<[u8; 32]>,
    pub source: Option<PanelSource>,
    pub pull: Option<u64>,
    pub direct: bool,
    pub checks: Option<crate::HeadChecks>,
    pub compare: Option<PanelCompare>,
    pub step: PanelStep,
    pub hold: Option<change::Cause>,
    pub wait: Option<PanelWait>,
    pub runs: Option<u64>,
    pub ci: change::Status,
    /// Whether this repository and its effective landing rules ask for CI.
    pub ci_required: bool,
    pub gates: Box<[PanelGate]>,
    pub approvals: Box<[PanelApproval]>,
    pub signed: Box<[crate::ChangesSigned]>,
    pub unmapped_reviews: Box<[UnmappedReview]>,
    pub repairs: PanelUsed,
    pub resolutions: PanelUsed,
    pub updates: PanelUsed,
    pub questions: PanelQuestions,
}
impl Panel {
    /// The operator's run-wide waiting reason (domain/landing-settings.md, 1.3).
    #[must_use]
    pub fn landing_hold(&self) -> Option<&'static [u8]> {
        if self.landing_held { Some(b"landing held until the engine starts without landing-held") } else { None }
    }

    /// Heap bytes owned by the approval explanation, charged at document admission.
    #[must_use]
    pub fn approval_bytes(&self) -> usize {
        let mut bytes =
            size_of_val(self.approvals.as_ref()).saturating_add(size_of_val(self.unmapped_reviews.as_ref()));
        for approval in &self.approvals {
            bytes = bytes.saturating_add(size_of_val(approval.counted.as_ref()));
        }
        bytes
    }
    /// Heap bytes owned by the comparison paths, charged at document admission.
    #[must_use]
    pub fn compare_bytes(&self) -> usize {
        let Some(compare) = &self.compare else { return 0 };
        let mut bytes = size_of_val(compare.files.as_ref());
        for path in &compare.files {
            bytes = bytes.saturating_add(path.len());
        }
        bytes
    }

    #[must_use]
    pub fn within(&self) -> bool {
        let names = skein_lib::usize_of(PANEL_NAME_BYTES);
        self.owner.len() <= names
            && self.name.len() <= names
            && self.branch.len() <= names
            && self.landing.len() <= names
            && match &self.source {
                Some(source) => source.branch.len() <= names,
                None => true,
            }
            && self.gates.len() <= skein_lib::usize_of(PANEL_GATES)
            && approvals_within(&self.approvals)
            && self.signed.len() <= crate::SIGN_OFFS
            && self.unmapped_reviews.len() <= 256
            && self.questions.open.len() <= 8
            && question_lines_within(&self.questions.open)
            && match &self.step {
                PanelStep::Queued { place, ahead } => *place > 0 && ahead.len() <= skein_lib::usize_of(PANEL_AHEAD),
                PanelStep::Verifying { tiers, .. }
                | PanelStep::Red { tiers, .. }
                | PanelStep::Cleared { tiers, .. } => tiers.len() <= 32 && tier_lines_within(tiers),
                PanelStep::Ready { .. }
                | PanelStep::Preparing { .. }
                | PanelStep::Taking
                | PanelStep::Producing
                | PanelStep::Opening
                | PanelStep::Recreating
                | PanelStep::Reopening
                | PanelStep::Checking
                | PanelStep::Gating
                | PanelStep::First
                | PanelStep::Updating
                | PanelStep::Resolving
                | PanelStep::Repairing(_)
                | PanelStep::Landing
                | PanelStep::Landed { .. }
                | PanelStep::Ended => true,
            }
    }
}
fn tier_lines_within(lines: &[Box<[u8]>]) -> bool {
    for line in lines {
        if line.len() > 8192 {
            return false;
        }
    }
    true
}

fn question_lines_within(questions: &[PanelQuestion]) -> bool {
    for question in questions {
        if question.line.len() > change::QUESTION_LINE {
            return false;
        }
    }
    true
}
fn approvals_within(approvals: &[PanelApproval]) -> bool {
    if approvals.len() > 8192 {
        return false;
    }
    for approval in approvals {
        if approval.counted.len() > 256 {
            return false;
        }
    }
    true
}
