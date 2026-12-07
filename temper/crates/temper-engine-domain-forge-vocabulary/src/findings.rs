//! Findings (temper/docs/design/domain/findings.md, 2, 6, 9; domain/areas.md, 3 to 7;
//! domain/red-findings.md, 3, 6, 7, 9; domain/red-repairs.md, 3, 8;
//! domain/finding-proofs.md, 7, 14).
use crate::{Request, settings::AreaOwner};
use alloc::boxed::Box;
use skein_lib::{List, Queue, Wall};

mod escalation;
pub use escalation::valid_escalation;
mod flake_rate;
pub use flake_rate::flake_trials;
mod proof;
pub use proof::{
    ClaimIntegration, ClaimTest, FindingAsk, FindingClaim, FindingProof, FindingProved, FlakeRate, FlakeTrials,
    MissedSource, ProofChoice, ProofEvidence, ProvedPerson, ProvedRun, ProvedTrials,
};
mod repair_words;
mod words;
pub use jig_domain_contract::ops::DeferUntil;
pub use repair_words::{repair_title, repair_words};
pub use temper_client_protocol_wire::goals::id as goal_id;
pub use words::{cut_words, holding_line, holding_subject, news_words, ownership_words, routed_brief_line};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Holder {
    Task(u64),
    Party(u64),
    Role(u32),
}
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Filer {
    Task(u64),
    Party(u64),
}
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum FindingKind {
    Qa,
    Flake,
    Red,
    Review,
    Feedback,
}
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Severity {
    Low,
    Medium,
    High,
}
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum FindingState {
    New,
    Routed,
    Backlog,
    Dropped,
    Claimed,
}
impl FindingState {
    #[must_use]
    pub const fn word(self) -> &'static [u8] {
        match self {
            Self::New => b"new",
            Self::Routed => b"routed",
            Self::Backlog => b"backlog",
            Self::Dropped => b"dropped",
            Self::Claimed => b"claimed",
        }
    }

    #[must_use]
    pub const fn ended(self) -> bool {
        match self {
            Self::Routed | Self::Dropped | Self::Claimed => true,
            Self::New | Self::Backlog => false,
        }
    }
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Finding {
    pub project: u32,
    pub number: u32,
    pub kind: FindingKind,
    pub severity: Severity,
    pub area: Option<Box<[u8]>>,
    pub state: FindingState,
    pub title: Box<[u8]>,
    pub body: Box<[u8]>,
    pub filer: Filer,
    pub at: Wall,
    pub why: Option<Box<[u8]>>,
    pub hander: Option<Filer>,
    pub goal: Option<u64>,
    pub reason: Option<Box<[u8]>>,
    pub signature: Option<FindingSignature>,
    /// Number of enumerated tests at filing, before any subsequent verdict.
    pub filed_tests: Option<u32>,
    pub proof: Option<ProofChoice>,
    pub claims: u32,
    pub claim: Option<FindingClaim>,
    pub rate: Option<FlakeRate>,
    pub trials: Option<FlakeTrials>,
    pub ask: Option<FindingAsk>,
    pub proved: Option<FindingProved>,
    pub seen: Option<u32>,
    pub blame: Option<FindingBlame>,
    pub cleared: Option<FindingCleared>,
    pub repair: Option<FindingRepair>,
    pub escalation: Option<u64>,
    /// Absent on findings filed by an earlier build.
    pub holding: Option<FindingHolding>,
}

/// A finding's holding (temper/docs/design/domain/finding-holdings.md, 2 to 4 and 10).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct FindingHolding {
    /// From 1, one more at each start; 0 only with `holder: None`.
    pub generation: u64,
    pub holder: Option<u64>,
    pub since: Wall,
    pub state: HoldingState,
    /// The backstop's next signal.
    pub due: Option<Wall>,
    /// Raised to the project's owners after six hours unheard.
    pub raised: bool,
    /// The generation's one receipt, while the holding is deferred.
    pub heard: Option<FindingHeard>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct FindingHeard {
    pub attempt: u32,
    pub at: Wall,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum HoldingState {
    Delivered,
    Blocked,
    Heard { attempt: u32, at: Wall },
    Deferred { until: DeferUntil, words: Box<[u8]> },
    Settled,
}

impl FindingHolding {
    #[must_use]
    pub const fn unassigned(since: Wall) -> Self {
        Self { generation: 0, holder: None, since, state: HoldingState::Settled, due: None, raised: false, heard: None }
    }

    #[must_use]
    pub fn started(generation: u64, task: u64, since: Wall) -> Self {
        Self {
            generation,
            holder: Some(task),
            since,
            state: HoldingState::Delivered,
            due: Some(holding_next_due(since)),
            raised: false,
            heard: None,
        }
    }

    #[must_use]
    pub fn was_heard(&self) -> bool {
        match &self.state {
            HoldingState::Heard { .. } => true,
            HoldingState::Deferred { .. } => self.heard.is_some(),
            HoldingState::Blocked | HoldingState::Delivered | HoldingState::Settled => false,
        }
    }

    #[must_use]
    pub fn view(&self) -> Option<HoldingView> {
        Some(HoldingView {
            task: self.holder?,
            generation: self.generation,
            since: self.since,
            state: self.state.clone(),
            raised: self.raised,
        })
    }

    /// Update the kept state from jig; the owner handles a holder's end.
    pub fn notice(&mut self, news: jig_domain_contract::topics::HoldingNews) -> bool {
        use jig_domain_contract::topics::HoldingNews;
        match news {
            HoldingNews::Refused if self.state == HoldingState::Delivered => self.state = HoldingState::Blocked,
            HoldingNews::Heard { attempt, at } => match &self.state {
                HoldingState::Delivered | HoldingState::Blocked => {
                    self.state = HoldingState::Heard { attempt, at };
                    self.due = None;
                    self.raised = false;
                }
                HoldingState::Deferred { .. } if self.heard.is_none() => {
                    self.heard = Some(FindingHeard { attempt, at });
                }
                HoldingState::Heard { .. } | HoldingState::Deferred { .. } | HoldingState::Settled => return false,
            },
            HoldingNews::Deferred { until, words, .. } => {
                if let HoldingState::Heard { attempt, at } = self.state {
                    self.heard = Some(FindingHeard { attempt, at });
                }
                self.state = HoldingState::Deferred { until, words };
                self.due = None;
                self.raised = false;
            }
            HoldingNews::DeferralEnded { .. } if let HoldingState::Deferred { .. } = self.state => {
                self.state = match self.heard.take() {
                    Some(receipt) => HoldingState::Heard { attempt: receipt.attempt, at: receipt.at },
                    None => HoldingState::Delivered,
                };
            }
            HoldingNews::Ended
            | HoldingNews::Refused
            | HoldingNews::DeferRefused { .. }
            | HoldingNews::DeferralEnded { .. } => return false,
        }
        true
    }

    /// Retire the holder, retaining the generation and start instant.
    pub fn settle(&mut self) -> Option<(u64, u64)> {
        let task = self.holder.take()?;
        self.state = HoldingState::Settled;
        self.due = None;
        self.raised = false;
        self.heard = None;
        Some((task, self.generation))
    }

    #[must_use]
    pub fn fits(&self) -> bool {
        if self.holder.is_none() {
            return self.state == HoldingState::Settled && self.due.is_none() && !self.raised && self.heard.is_none();
        }
        if self.holder == Some(0) || self.generation == 0 {
            return false;
        }
        match &self.state {
            HoldingState::Delivered | HoldingState::Blocked => {
                self.heard.is_none() && (self.due.is_none() || !self.raised)
            }
            HoldingState::Heard { .. } | HoldingState::Settled => {
                self.due.is_none() && !self.raised && self.heard.is_none()
            }
            HoldingState::Deferred { words, .. } => {
                self.due.is_none() && !self.raised && crate::settings::words_fit(words, 200)
            }
        }
    }
}

impl Finding {
    #[must_use]
    pub fn proof(&self) -> FindingProof {
        match &self.proof {
            Some(choice) => choice.proof,
            None => FindingProof::default_for(self.kind),
        }
    }

    #[must_use]
    pub fn closed(&self) -> bool {
        self.proved.is_some() || self.cleared.is_some()
    }

    #[must_use]
    pub fn pending_ask(&self) -> Option<&FindingAsk> {
        let ask = self.ask.as_ref()?;
        let claim = self.claim.as_ref()?;
        if self.state == FindingState::Claimed && !self.closed() && claim.number == ask.claim {
            Some(ask)
        } else {
            None
        }
    }

    #[must_use]
    pub fn uncleared_red(&self) -> bool {
        self.kind == FindingKind::Red && self.blame.is_some() && self.cleared.is_none()
    }
    #[must_use]
    pub fn erasable(&self) -> bool {
        self.cleared.is_some() || (self.state.ended() && !self.uncleared_red())
    }
    #[must_use]
    pub fn needs_no_triage(&self) -> bool {
        self.closed() || self.state == FindingState::Claimed
    }
}
/// Blame kept by a landing tier's red finding (temper/docs/design/domain/red-findings.md, 2–3).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct FindingBlame {
    pub strength: BlameStrength,
    pub landings: Box<[BlamedLanding]>,
    pub moved: Option<BlameMove>,
}
/// Repair state kept on a finding (domain/red-repairs.md, 8).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct FindingRepair {
    pub goal: u64,
    pub made: bool,
    pub attempts: u8,
    pub cancelled: bool,
    pub failing: Box<[Box<[u8]>]>,
    pub until: Option<Wall>,
    pub judging: Option<RepairJudging>,
    pub answered: bool,
}
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum RepairJudging {
    Landing(skein_forge::api::Commit),
    After(u64),
    Release,
}
/// The author and words of a blame move (domain/red-repairs.md, 3).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct BlameMove {
    pub by: Filer,
    pub why: Box<[u8]>,
}
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum BlameStrength {
    Owned,
    Suspected,
    Unblamed,
    Moved,
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct BlamedLanding {
    pub commit: skein_forge::api::Commit,
    pub goals: Box<[BlamedGoal]>,
    pub members: Box<[BlamedMember]>,
}
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct BlamedMember {
    pub change: u64,
    pub piece: Option<u64>,
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct BlamedGoal {
    pub goal: u64,
    pub milestone: Option<u64>,
    pub person: Option<u64>,
}
/// The run that observed a finding cleared (domain/red-findings.md, 6).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct FindingCleared {
    pub run: u64,
    pub at: Wall,
}
/// Matching identity kept on a finding (domain/findings.md, 4).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct FindingSignature {
    pub repository: skein_forge::api::Repository,
    pub source: Box<[u8]>,
    pub ids: Box<[Box<[u8]>]>,
    pub first: Box<[u8]>,
    pub many: bool,
}
impl FindingSignature {
    /// The most ids kept on a finding (temper/docs/design/domain/findings.md, 4).
    pub const IDS: u32 = 64;
    /// The most bytes of each id kept on a finding (temper/docs/design/domain/findings.md, 4).
    pub const ID_BYTES: u32 = 512;

    #[must_use]
    pub fn fits(&self) -> bool {
        if self.source.is_empty()
            || self.source.len() > 64
            || (self.ids.is_empty() != self.many)
            || self.ids.len() > skein_lib::usize_of(Self::IDS)
            || self.first.len() > 512
        {
            return false;
        }
        let mut previous: Option<&[u8]> = None;
        for id in &self.ids {
            if id.len() > skein_lib::usize_of(Self::ID_BYTES) {
                return false;
            }
            if let Some(previous) = previous
                && previous >= id.as_ref()
            {
                return false;
            }
            previous = Some(id);
        }
        true
    }
}
#[derive(Hash, Debug)]
pub enum CheckFlake {
    Filed(FindingWrite),
    Counted(FindingWrite),
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct FileFinding {
    pub project: u32,
    pub kind: FindingKind,
    pub severity: Severity,
    pub area: Option<Box<[u8]>>,
    pub title: Box<[u8]>,
    pub body: Box<[u8]>,
    pub proof: Option<FindingProof>,
    pub proof_why: Option<Box<[u8]>>,
}
/// A judged landing tier's filing (temper/docs/design/domain/red-findings.md, 2 and 9).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct VerdictFiling {
    pub project: u32,
    pub kind: FindingKind,
    pub severity: Severity,
    pub title: Box<[u8]>,
    pub body: Box<[u8]>,
    pub signature: FindingSignature,
    pub blame: Option<FindingBlame>,
    pub follow: Option<u32>,
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct HandFinding {
    pub project: u32,
    pub number: u32,
    pub area: Box<[u8]>,
    pub why: Box<[u8]>,
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ReturnFinding {
    pub project: u32,
    pub number: u32,
    pub why: Box<[u8]>,
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct AnswerFinding {
    pub project: u32,
    pub number: u32,
    pub claim: Option<u32>,
    pub accept: bool,
    pub why: Option<Box<[u8]>>,
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct TriageFinding {
    pub project: u32,
    pub number: u32,
    pub act: Triage,
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Triage {
    Route(u64),
    Backlog,
    Drop(Box<[u8]>),
    Repair(RepairAct),
    Blame(BlameAct),
    Escalate(EscalateAct),
    Proof(ProofAct),
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ProofAct {
    pub proof: FindingProof,
    pub why: Box<[u8]>,
}
/// Repair's findings past the first, and the triager's words (domain/red-repairs.md, 8).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct RepairAct {
    pub more: Box<[u32]>,
    pub words: Box<[u8]>,
    pub way: Option<Box<[u8]>>,
    pub answered: Option<u64>,
}
/// A finding holder's question to a person (domain/escalations.md, 2).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct EscalateAct {
    pub more: Box<[u32]>,
    pub question: Box<[u8]>,
    pub context: Box<[u8]>,
    pub choices: Box<[Box<[u8]>]>,
    pub noun: Box<[u8]>,
    pub phrase: Box<[u8]>,
    pub repair: Option<u8>,
    pub because: Because,
}
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Because {
    Class,
    Decision,
}
/// The finding links owned by a person task (domain/escalations.md, 6).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Escalation {
    pub task: u64,
    pub project: u32,
    pub by: Filer,
    pub findings: Box<[u32]>,
    pub repair: Option<Box<[u8]>>,
    pub answered: bool,
}
/// The landing and words of a blame move (domain/red-repairs.md, 3, 8).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct BlameAct {
    pub landing: Option<skein_forge::api::Commit>,
    pub why: Box<[u8]>,
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum FindingRefusal {
    NoArea(Box<[Box<[u8]>]>),
    Full(u32),
    NotYours(Holder),
    NoFinding,
    NoGoal,
    Ended,
    Words(Box<[u8]>),
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum FileFindingAnswer {
    Filed { number: u32 },
    Refused(FindingRefusal),
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum HandFindingAnswer {
    Handed,
    Refused(FindingRefusal),
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum AnswerFindingAnswer {
    Answered,
    Refused(FindingRefusal),
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum TriageFindingAnswer {
    Triaged,
    Repaired(u64),
    Refused(FindingRefusal),
    Escalated(u64),
}
/// The deciding snapshot kept for an agent's named finding write (domain/agent/tools.md).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct FindingReply {
    pub project: u32,
    pub number: u32,
    pub area: Option<Box<[u8]>>,
    pub result: Result<FindingDone, FindingRefusal>,
    pub more: Box<[u32]>,
    pub landing: Option<skein_forge::api::Commit>,
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum FindingDone {
    Filed(Holder),
    Handed(Holder),
    Routed(u64),
    Backlog,
    Dropped,
    Repaired(u64),
    Blamed,
    ProofChanged,
    Escalated(u64),
    Deferred { until: DeferUntil, words: Box<[u8]> },
    Returned(Holder),
}
#[must_use]
pub fn reply_bytes(reply: &FindingReply) -> Option<u64> {
    let area = match &reply.area {
        Some(area) => skein_lib::len_u64(area.len()),
        None => 0,
    };
    let mut bytes = 0_u64;
    if let Ok(FindingDone::Deferred { words, .. }) = &reply.result {
        bytes = skein_lib::len_u64(words.len());
    }
    if let Err(why) = &reply.result {
        match why {
            FindingRefusal::NoArea(names) => {
                bytes = skein_lib::len_u64(names.len()).checked_mul(u64::try_from(size_of::<Box<[u8]>>()).ok()?)?;
                for name in names {
                    bytes = bytes.checked_add(skein_lib::len_u64(name.len()))?;
                }
            }
            FindingRefusal::Words(words) => bytes = skein_lib::len_u64(words.len()),
            FindingRefusal::Full(_)
            | FindingRefusal::NotYours(_)
            | FindingRefusal::NoFinding
            | FindingRefusal::NoGoal
            | FindingRefusal::Ended => {}
        }
    }
    let more = skein_lib::len_u64(reply.more.len()).checked_mul(4)?;
    // The inline landing is included by the caller's size_of_val(FindingReply).
    area.checked_add(bytes)?.checked_add(more)
}

/// The three-step rule; standing comes from the root's snapshot of the core.
#[must_use]
pub fn owner(
    area: Option<&[u8]>,
    areas: &[AreaInForce],
    triager: Option<&AreaOwner>,
    stands: &[(&AreaOwner, Holder)],
) -> Holder {
    for row in areas {
        if area == Some(row.name.as_ref())
            && let Some(owner) = &row.owner
            && let Some(holder) = standing(owner, stands)
        {
            return holder;
        }
    }
    if let Some(triager) = triager
        && let Some(holder) = standing(triager, stands)
    {
        return holder;
    }
    Holder::Role(0)
}
#[must_use]
pub fn standing(owner: &AreaOwner, stands: &[(&AreaOwner, Holder)]) -> Option<Holder> {
    if let AreaOwner::Role(role) = owner {
        return Some(Holder::Role(*role));
    }
    for (candidate, holder) in stands {
        if *candidate == owner {
            return Some(*holder);
        }
    }
    None
}
/// Filters of the findings document (domain/red-findings.md, 9 and 10).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum FindingsFilter {
    Triage { state: Option<FindingState>, mine: bool },
    Goal(u64),
    Milestone(u64),
    Piece(u64),
}
const TRIAGE_STATES: [Option<FindingState>; 6] = [
    None,
    Some(FindingState::New),
    Some(FindingState::Routed),
    Some(FindingState::Backlog),
    Some(FindingState::Dropped),
    Some(FindingState::Claimed),
];

/// Filters are part of the subject identity; each write marks all triage keys.
#[must_use]
pub fn findings_subject(project: u32, filter: FindingsFilter) -> Option<u64> {
    let (state, mine) = match filter {
        FindingsFilter::Triage { state, mine } => (state, mine),
        FindingsFilter::Goal(task) => return work_subject(41, task),
        FindingsFilter::Milestone(task) => return work_subject(42, task),
        FindingsFilter::Piece(task) => return work_subject(43, task),
    };
    let state = match state {
        None => 0,
        Some(FindingState::New) => 1,
        Some(FindingState::Routed) => 2,
        Some(FindingState::Backlog) => 3,
        Some(FindingState::Dropped) => 4,
        Some(FindingState::Claimed) => 5,
    };
    Some((1 << 59) | (state << 33) | (u64::from(mine) << 32) | u64::from(project))
}
fn work_subject(bit: u32, task: u64) -> Option<u64> {
    if task < (1 << 41) { Some((1 << 62) | (1 << bit) | task) } else { None }
}
#[must_use]
pub fn findings_filter(subject: u64, project: u32) -> Option<FindingsFilter> {
    let number = subject & ((1_u64 << 41).saturating_sub(1));
    if subject == ((1_u64 << 62_u32) | (1_u64 << 41_u32) | number) {
        return Some(FindingsFilter::Goal(number));
    }
    if subject == ((1_u64 << 62_u32) | (1_u64 << 42_u32) | number) {
        return Some(FindingsFilter::Milestone(number));
    }
    if Some(subject) == work_subject(43, number) {
        return Some(FindingsFilter::Piece(number));
    }
    for state in TRIAGE_STATES {
        for mine in [false, true] {
            let filter = FindingsFilter::Triage { state, mine };
            if Some(subject) == findings_subject(project, filter) {
                return Some(filter);
            }
        }
    }
    None
}
pub fn mark_findings(project: u32, out: &mut Queue<Request>) {
    out.push(Request::Marked { tasks: findings_subjects(project) });
}

/// The project's triage watches, regardless of filter.
#[must_use]
pub fn findings_subjects(project: u32) -> Box<[u64]> {
    // A key per state filter with and without `mine`.
    let mut subjects = List::with_capacity(12);
    for state in TRIAGE_STATES {
        for mine in [false, true] {
            subjects
                .push(findings_subject(project, FindingsFilter::Triage { state, mine }).expect("triage key"))
                .expect("room for all finding subjects");
        }
    }
    subjects.into_boxed()
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct FindingRow {
    pub number: u32,
    pub kind: FindingKind,
    pub severity: Severity,
    pub area: Option<Box<[u8]>>,
    pub state: FindingState,
    pub title: Box<[u8]>,
    pub holder: Holder,
    pub at: Wall,
    pub why: Option<Box<[u8]>>,
    pub hander: Option<Filer>,
    pub goal: Option<u64>,
    pub reason: Option<Box<[u8]>>,
    pub cleared: Option<FindingClearing>,
    pub no_longer_run: Option<Box<[u8]>>,
    pub delivery: Option<Delivery>,
    pub tests: Option<u32>,
    pub proof: FindingProof,
    pub proof_why: Option<Box<[u8]>>,
    pub claim: Option<FindingClaimRow>,
    pub ask: Option<FindingAskRow>,
    pub proved: Option<FindingProved>,
}

/// The claim's public account, without its branch or commit ancestry.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct FindingClaimRow {
    pub number: u32,
    pub change: u64,
    pub pull: Option<u64>,
    pub integrated: Option<Wall>,
    pub test: Option<Box<[u8]>>,
}

/// A person asked for proof, without the engine's next deadline.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct FindingAskRow {
    pub claim: u32,
    pub asked: Option<u64>,
    pub since: Wall,
    pub raised: bool,
    pub why: Option<Box<[u8]>>,
}

/// The receipt and delivery state on a holder's reads.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct HoldingView {
    pub task: u64,
    pub generation: u64,
    pub since: Wall,
    pub state: HoldingState,
    pub raised: bool,
}

/// A finding's delivery (temper/docs/design/domain/finding-holdings.md, 4 and 9).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Delivery {
    /// An earlier build's finding, open and held by a task.
    Unknown,
    Held(HoldingView),
}

const HOLDING_PACE: u64 = 30 * 60 * 1_000_000_000;
pub const HOLDING_RAISE_AFTER: u64 = 6 * 60 * 60 * 1_000_000_000;

#[must_use]
pub const fn holding_next_due(now: Wall) -> Wall {
    Wall::from_nanos(now.as_nanos().saturating_add(HOLDING_PACE))
}

/// Clearing shown beside a finding (domain/red-findings.md, 6 and 10).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct FindingClearing {
    pub tier: Box<[u8]>,
    pub run: u64,
    pub at: Wall,
}
/// Areas read for a decision, with the last good home revision when file-held.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct AreasInForce {
    pub areas: Box<[AreaInForce]>,
    pub source: Option<AreasSource>,
}
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct AreasSource {
    pub home: skein_forge::api::Repository,
    pub revision: AreaRevision,
}
pub use crate::ChecksRevision as AreaRevision;
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct AreaInForce {
    pub name: Box<[u8]>,
    pub words: Box<[u8]>,
    pub owner: Option<AreaOwner>,
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct AreaRow {
    pub name: Box<[u8]>,
    pub words: Box<[u8]>,
    pub owner: Option<AreaOwner>,
    pub holder: Option<Holder>,
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Findings {
    pub project: u32,
    pub rows: Box<[FindingRow]>,
    pub areas: Box<[AreaRow]>,
    pub triager: Option<AreaOwner>,
    pub holder: Holder,
    pub cut: bool,
    pub reds_owed: u32,
    pub areas_from: Option<AreaRevision>,
    pub roles_from: Option<Box<HeldRoles>>,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct HeldRoles {
    pub revision: AreaRevision,
    pub roles: Box<[RoleFrom]>,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct RoleFrom {
    pub name: Box<[u8]>,
    pub task: u64,
    pub charter: Box<[u8]>,
    pub address: Option<Box<[u8]>>,
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct FindingAnswer {
    pub row: FindingRow,
    pub body: Box<[u8]>,
    pub filer: Filer,
    pub blame: Option<FindingBlame>,
    pub outlook: Box<[u8]>,
    pub rate: Option<FlakeRate>,
    pub trials: Option<FlakeTrials>,
}
impl Finding {
    /// Attribution uses retained landing evidence, not a finding's current route.
    #[must_use]
    pub fn blamed_on(&self, filter: FindingsFilter) -> bool {
        let Some(blame) = &self.blame else { return false };
        for landing in &blame.landings {
            match filter {
                FindingsFilter::Goal(task) => {
                    for goal in &landing.goals {
                        if goal.goal == task {
                            return true;
                        }
                    }
                }
                FindingsFilter::Milestone(task) => {
                    for goal in &landing.goals {
                        if goal.milestone == Some(task) {
                            return true;
                        }
                    }
                }
                FindingsFilter::Piece(task) => {
                    for member in &landing.members {
                        if member.change == task || member.piece == Some(task) {
                            return true;
                        }
                    }
                }
                FindingsFilter::Triage { .. } => return false,
            }
        }
        false
    }

    #[must_use]
    #[expect(clippy::manual_map, reason = "step code lists options without closures")]
    pub fn row(&self, holder: Holder) -> FindingRow {
        FindingRow {
            number: self.number,
            kind: self.kind,
            severity: self.severity,
            area: self.area.clone(),
            state: self.state,
            title: self.title.clone(),
            holder,
            at: self.at,
            why: self.why.clone(),
            hander: self.hander,
            goal: self.goal,
            reason: self.reason.clone(),
            cleared: match self.cleared {
                Some(cleared) => Some(FindingClearing {
                    tier: match &self.signature {
                        Some(signature) => signature.source.clone(),
                        None => Box::default(),
                    },
                    run: cleared.run,
                    at: cleared.at,
                }),
                None => None,
            },
            no_longer_run: None,
            delivery: self.delivery(holder),
            tests: self.filed_tests,
            proof: self.proof(),
            proof_why: match &self.proof {
                Some(choice) => choice.why.clone(),
                None => None,
            },
            claim: match &self.claim {
                Some(claim) => Some(FindingClaimRow {
                    number: claim.number,
                    change: claim.change,
                    pull: claim.pull,
                    integrated: match claim.integrated {
                        Some(integrated) => Some(integrated.at),
                        None => None,
                    },
                    test: match &claim.test {
                        Some(test) => Some(test.id.clone()),
                        None => None,
                    },
                }),
                None => None,
            },
            ask: match &self.ask {
                Some(ask) => Some(FindingAskRow {
                    claim: ask.claim,
                    asked: ask.asked,
                    since: ask.since,
                    raised: ask.raised,
                    why: ask.why.clone(),
                }),
                None => None,
            },
            proved: self.proved.clone(),
        }
    }

    fn delivery(&self, holder: Holder) -> Option<Delivery> {
        if let Some(holding) = &self.holding {
            return Some(Delivery::Held(holding.view()?));
        }
        if self.cleared.is_some() {
            return None;
        }
        match self.state {
            FindingState::Routed => Some(Delivery::Unknown),
            FindingState::New => match holder {
                Holder::Task(_) => Some(Delivery::Unknown),
                Holder::Party(_) | Holder::Role(_) => None,
            },
            FindingState::Backlog | FindingState::Dropped | FindingState::Claimed => None,
        }
    }
}
impl FindingRefusal {
    /// Human refusal with the request's address and, for `NoArea`, its asked name.
    #[must_use]
    pub fn words(&self, project: u32, number: u32, area: &[u8]) -> Box<[u8]> {
        use skein_lib::Decimal;
        let mut out = List::uncapped();
        match self {
            Self::NoArea(names) => {
                append(&mut out, b"no area ");
                append(&mut out, area);
                append(&mut out, b" in project ");
                append(&mut out, Decimal::of(u64::from(project)).as_bytes());
                append(&mut out, b"; its areas: ");
                for (at, name) in names.iter().enumerate() {
                    if at != 0 {
                        append(&mut out, b", ");
                    }
                    append(&mut out, name);
                }
            }
            Self::Full(new) => {
                append(&mut out, b"the project's findings are full: ");
                append(&mut out, Decimal::of(u64::from(*new)).as_bytes());
                append(&mut out, b" new");
            }
            Self::NotYours(holder) => {
                append(&mut out, b"finding ");
                append(&mut out, Decimal::of(u64::from(project)).as_bytes());
                append(&mut out, b"/");
                append(&mut out, Decimal::of(u64::from(number)).as_bytes());
                append(&mut out, b" is not yours: its owner is ");
                let (kind, number): (&[u8], u64) = match holder {
                    Holder::Task(n) => (b"task ", *n),
                    Holder::Party(n) => (b"party ", *n),
                    Holder::Role(n) => (b"role ", u64::from(*n)),
                };
                append(&mut out, kind);
                append(&mut out, Decimal::of(number).as_bytes());
            }
            Self::NoFinding => append(&mut out, b"no finding"),
            Self::NoGoal => append(&mut out, b"not a live goal of the project"),
            Self::Ended => append(&mut out, b"finding is already routed or dropped"),
            Self::Words(field) => append(&mut out, field),
        }
        out.into_boxed()
    }
}
fn append(out: &mut List<u8>, words: &[u8]) {
    for &byte in words {
        out.push(byte).expect("bounded finding refusal");
    }
}
/// A judged write is committed after the root admits the receiving subscription.
#[derive(Hash, Debug)]
pub struct FindingWrite {
    pub row: Finding,
    pub erase: Option<u32>,
}
#[must_use]
#[expect(clippy::disallowed_methods, reason = "the forge judges UTF-8 at its finding boundary")]
pub fn body_fits(body: &[u8]) -> bool {
    body.len() <= 4096 && core::str::from_utf8(body).is_ok()
}
#[must_use]
pub fn reason_fits(reason: &[u8]) -> bool {
    !reason.is_empty() && reason.len() <= 400 && body_fits(reason)
}

pub(crate) fn signature_bytes(signature: &FindingSignature) -> Option<u64> {
    skein_lib::len_u64(signature.source.len())
        .checked_add(skein_lib::len_u64(signature.first.len()))?
        .checked_add(crate::tiers::tests_bytes(&signature.ids)?)
}
pub(crate) fn repair_bytes(repair: &FindingRepair) -> Option<u64> {
    crate::tiers::tests_bytes(&repair.failing)
}
pub(crate) fn blame_bytes(blame: &FindingBlame) -> Option<u64> {
    let mut held =
        skein_lib::len_u64(blame.landings.len()).checked_mul(u64::try_from(size_of::<BlamedLanding>()).ok()?)?;
    if let Some(moved) = &blame.moved {
        held = held.checked_add(skein_lib::len_u64(moved.why.len()))?;
    }
    for landing in &blame.landings {
        held = held
            .checked_add(
                skein_lib::len_u64(landing.goals.len()).checked_mul(u64::try_from(size_of::<BlamedGoal>()).ok()?)?,
            )?
            .checked_add(
                skein_lib::len_u64(landing.members.len())
                    .checked_mul(u64::try_from(size_of::<BlamedMember>()).ok()?)?,
            )?;
    }
    Some(held)
}
