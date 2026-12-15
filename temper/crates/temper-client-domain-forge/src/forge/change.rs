//! A change panel's drawing facts (client/pages/task.md, 3).
use super::{
    panel,
    words::{self, ChangeWord as W},
};
use alloc::boxed::Box;
use skein_lib::bytes::copy_of;
use skein_ui::phrases::Hole;
use temper_client_protocol_wire::v1 as w;

/// Maximum supplied forge address; the view prices its label beside it.
pub const ADDRESS_BYTES: u32 = temper_client_protocol_wire::ADDRESS_BYTES;
pub type Said = (W, Box<[Hole]>);
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slots {
    pub current: Option<u8>,
    pub done: u8,
}
#[must_use]
pub fn slot(step: &w::Step) -> Slots {
    let current = match step {
        w::Step::Taking | w::Step::Producing => 0,
        w::Step::Opening | w::Step::Recreating | w::Step::Reopening => 1,
        w::Step::Checking => 2,
        w::Step::Gating => 3,
        w::Step::Ready(_)
        | w::Step::Preparing(_)
        | w::Step::Queued(_)
        | w::Step::First
        | w::Step::Updating
        | w::Step::Resolving => 4,
        w::Step::Repairing(repair) => match &repair.reason {
            w::Reason::Ci => 2,
            w::Reason::Gate(_) | w::Reason::Review => 3,
            w::Reason::Semantic | w::Reason::Landing(_) => 4,
        },
        w::Step::Landing => 5,
        w::Step::Ended => return Slots { current: None, done: 0 },
        w::Step::Landed(_) | w::Step::Verifying(_) | w::Step::Red(_) | w::Step::Cleared(_) => {
            return Slots { current: None, done: 6 };
        }
    };
    Slots { current: Some(current), done: current }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ordinal {
    St,
    Nd,
    Rd,
    Th,
}
#[must_use]
pub const fn ordinal(n: u32) -> Ordinal {
    match n % 100 {
        11..=13 => Ordinal::Th,
        _ => match n % 10 {
            1 => Ordinal::St,
            2 => Ordinal::Nd,
            3 => Ordinal::Rd,
            _ => Ordinal::Th,
        },
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Queue<'a> {
    pub place: u32,
    pub ahead: &'a [u64],
    pub unnamed: u32,
}
#[must_use]
pub fn queue(step: &w::Step) -> Option<Queue<'_>> {
    match step {
        w::Step::Queued(q) => Some(Queue {
            place: q.place,
            ahead: q.ahead.as_slice(),
            unnamed: q.place.saturating_sub(1).saturating_sub(q.ahead.len()),
        }),
        w::Step::First => Some(Queue { place: 1, ahead: &[], unnamed: 0 }),
        w::Step::Ready(_)
        | w::Step::Preparing(_)
        | w::Step::Taking
        | w::Step::Producing
        | w::Step::Opening
        | w::Step::Recreating
        | w::Step::Reopening
        | w::Step::Checking
        | w::Step::Gating
        | w::Step::Updating
        | w::Step::Resolving
        | w::Step::Repairing(_)
        | w::Step::Landing
        | w::Step::Landed(_)
        | w::Step::Verifying(_)
        | w::Step::Red(_)
        | w::Step::Cleared(_)
        | w::Step::Ended => None,
    }
}
#[must_use]
pub const fn ordinal_word(n: u32, bar: bool) -> W {
    match (ordinal(n), bar) {
        (Ordinal::St, true) => W::QueuedSt,
        (Ordinal::Nd, true) => W::QueuedNd,
        (Ordinal::Rd, true) => W::QueuedRd,
        (Ordinal::Th, true) => W::QueuedTh,
        (Ordinal::St, false) => W::QueueSt,
        (Ordinal::Nd, false) => W::QueueNd,
        (Ordinal::Rd, false) => W::QueueRd,
        (Ordinal::Th, false) => W::QueueTh,
    }
}
#[must_use]
pub fn line(panel: &w::ChangePanel) -> Said {
    let word = match &panel.step {
        w::Step::Ended => W::EndedLine,
        w::Step::Ready(ready) => match &ready.landing {
            Some(task) => return (W::ReadyLine, Box::new([Hole::Number(*task)])),
            None => W::ReadyAloneLine,
        },
        w::Step::Preparing(_) => return landing_line(W::PrepareLine, panel),
        w::Step::Taking => return taking_line(panel),
        w::Step::Producing => W::ProduceLine,
        w::Step::Opening => W::OpenLine,
        w::Step::Recreating => W::RecreateLine,
        w::Step::Reopening => W::ReopenLine,
        w::Step::Checking => W::CheckLine,
        w::Step::Gating => W::GateLine,
        w::Step::Queued(q) => {
            return (
                ordinal_word(q.place, false),
                Box::new([Hole::Number(u64::from(q.place)), Hole::Name(copy_of(&panel.landing))]),
            );
        }
        w::Step::First => return landing_line(W::FirstLine, panel),
        w::Step::Updating => return landing_line(W::UpdateLine, panel),
        w::Step::Resolving => return landing_line(W::ResolveLine, panel),
        w::Step::Repairing(value) => return repair(&value.reason),
        w::Step::Landing => W::LandingLine,
        w::Step::Landed(landed) => {
            return if panel.direct {
                direct_landed(panel, &landed.merge)
            } else {
                commit_line(W::LandedLine, &landed.merge)
            };
        }
        w::Step::Verifying(value) => return commit_line(W::VerifyingLine, &value.merge),
        w::Step::Red(value) => return commit_line(W::RedLine, &value.merge),
        w::Step::Cleared(value) => {
            return commit_line(if value.uncleared { W::UnclearedLine } else { W::ClearedLine }, &value.merge);
        }
    };
    (word, Box::new([]))
}
/// The panel's words for a repair and any number they name.
#[must_use]
pub fn repair(reason: &w::Reason) -> Said {
    let word = match reason {
        w::Reason::Ci => W::RepairCi,
        w::Reason::Gate(gate) => return (W::RepairGate, Box::new([Hole::Number(gate.gate)])),
        w::Reason::Semantic => W::RepairUpdatedHead,
        w::Reason::Review => W::RepairReview,
        w::Reason::Landing(gate) => return (W::RepairLanding, Box::new([Hole::Number(gate.gate)])),
    };
    (word, Box::new([]))
}

fn taking_line(panel: &w::ChangePanel) -> Said {
    let Some(source) = &panel.source else { return (W::Taking, Box::new([])) };
    let branch = Hole::Name(copy_of(&source.branch));
    match &source.kept {
        Some(kept) => (W::TakingKept, Box::new([branch, Hole::Name(source_commit(kept))])),
        None => (W::TakingBranch, Box::new([branch])),
    }
}
/// Render a source commit whole: a zero tail after byte 20 denotes SHA-1.
#[must_use]
pub fn source_commit(commit: &[u8; 32]) -> Box<[u8]> {
    let mut length = 20;
    for byte in commit.get(20..).expect("commit tail") {
        if *byte != 0 {
            length = 32;
            break;
        }
    }
    let mut digits = skein_lib::List::with_capacity(64);
    for byte in commit.get(..length).expect("twenty or thirty-two bytes") {
        for nibble in [byte >> 4_u8, byte & 15] {
            digits.push(*b"0123456789abcdef".get(usize::from(nibble)).expect("hex nibble")).expect("commit digits fit");
        }
    }
    digits.into_boxed()
}
fn landing_line(word: W, panel: &w::ChangePanel) -> Said {
    (word, Box::new([Hole::Name(copy_of(&panel.landing))]))
}
#[must_use]
pub fn held_step(step: &w::Step) -> W {
    match step {
        w::Step::Ready(_) => W::HeldReady,
        w::Step::Preparing(_) => W::HeldPreparing,
        w::Step::Taking => W::Taking,
        w::Step::Producing => W::HeldProducing,
        w::Step::Opening => W::HeldOpening,
        w::Step::Recreating => W::HeldRecreating,
        w::Step::Reopening => W::HeldReopening,
        w::Step::Checking => W::HeldChecking,
        w::Step::Gating => W::HeldGating,
        w::Step::Queued(_) => W::HeldQueued,
        w::Step::First => W::HeldFirst,
        w::Step::Updating => W::HeldUpdating,
        w::Step::Resolving => W::HeldResolving,
        w::Step::Repairing(_) => W::HeldRepairing,
        w::Step::Landing => W::HeldLanding,
        w::Step::Ended => W::EndedLine,
        w::Step::Landed(_) => W::HeldLanded,
        w::Step::Verifying(_) => W::HeldVerifying,
        w::Step::Red(_) => W::HeldRed,
        w::Step::Cleared(value) => {
            if value.uncleared {
                W::HeldUncleared
            } else {
                W::HeldCleared
            }
        }
    }
}
#[must_use]
pub const fn hold(hold: &w::Hold) -> W {
    hold_words(hold).0
}

const fn hold_words(hold: &w::Hold) -> (W, Option<&w::AuthorityHold>) {
    match hold {
        w::Hold::Stalled => (W::Stalled, None),
        w::Hold::Repairs => (W::RepairsSpent, None),
        w::Hold::Questions => (W::QuestionsSpent, None),
        w::Hold::Resolutions => (W::ResolutionsSpent, None),
        w::Hold::Updates => (W::UpdatesSpent, None),
        w::Hold::Moved => (W::Moved, None),
        w::Hold::Missing => (W::Missing, None),
        w::Hold::Closed => (W::Closed, None),
        w::Hold::Retargeted => (W::Retargeted, None),
        w::Hold::Failed => (W::FailedHold, None),
        w::Hold::Runner => (W::RunnerHold, None),
        w::Hold::RedStands => (W::RedStandsHold, None),
        w::Hold::CloseRefused => (W::CloseRefusedHold, None),
        w::Hold::Copy => (W::CopyHold, None),
        w::Hold::GoalBase => (W::GoalBaseHold, None),
        w::Hold::Flake => (W::FlakeHold, None),
        w::Hold::NoTest => (W::NoTestHold, None),
        w::Hold::Rejected => (W::Rejected, None),
        w::Hold::Authority(value) => (W::AuthorityHold, Some(value)),
    }
}
/// The panel's hold cause, without the step it was held at.
#[must_use]
pub fn hold_cause(cause: &w::Hold) -> Said {
    let (word, authority) = hold_words(cause);
    let holes: Box<[Hole]> = match authority {
        Some(value) => Box::new([Hole::Name(copy_of(&value.reason))]),
        None => Box::new([]),
    };
    (word, holes)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Gate {
    pub name: W,
    pub number: u64,
    pub verdict: W,
}
#[must_use]
pub fn gate(gate: &w::Gate) -> Gate {
    let name = match (&gate.kind, gate.blocks) {
        (w::GateKind::Review, true) => W::ReviewBlocking,
        (w::GateKind::Review, false) => W::ReviewAdvisory,
        (w::GateKind::Approval, true) => W::ApprovalBlocking,
        (w::GateKind::Approval, false) => W::ApprovalAdvisory,
        (w::GateKind::Check, true) => W::CheckBlocking,
        (w::GateKind::Check, false) => W::CheckAdvisory,
    };
    let verdict = match &gate.verdict {
        w::Verdict::None => W::NotYet,
        w::Verdict::Pending => W::Waiting,
        w::Verdict::Approved => W::Approved,
        w::Verdict::Changes => W::Changes,
    };
    Gate { name, number: gate.number, verdict }
}
/// A task of the forge's change procedure, with either change result kind.
#[must_use]
pub fn is_task(task: &jig_client::contract::Task, forge: u16) -> bool {
    use jig_client::contract::TaskContractDocument;
    procedure(&task.chip, forge)
        && if let TaskContractDocument::Change { connector, .. } = task.result_contract {
            connector == forge
        } else {
            false
        }
}

#[must_use]
pub fn procedure(chip: &jig_client::contract::Chip, forge: u16) -> bool {
    if let jig_client::contract::ChipExecutor::Procedure { connector, kind: 2 } = chip.executor {
        connector == forge
    } else {
        false
    }
}

/// A page owns only the panel for its own subject.
#[must_use]
pub fn for_task(panel: Option<&panel::Panel>, task: u64) -> Option<&panel::Panel> {
    match panel {
        Some(panel) if panel.subject.task == task => Some(panel),
        Some(_) | None => None,
    }
}
/// A borrowed drawing projection, never retained by the page.
#[derive(Clone, Copy, Debug)]
pub struct Change<'a> {
    panel: &'a w::ChangePanel,
}
#[must_use]
pub fn shown(state: &panel::State) -> Option<Change<'_>> {
    match state {
        panel::State::Shown(panel) => Some(Change { panel }),
        panel::State::Loading | panel::State::Unknown | panel::State::Ended(_) | panel::State::TooLarge(_) => None,
    }
}
#[must_use]
pub const fn unavailable(state: &panel::State) -> Option<W> {
    match state {
        panel::State::Loading => Some(W::Loading),
        panel::State::Unknown => Some(W::Unknown),
        panel::State::Ended(_) => Some(W::Ended),
        panel::State::Shown(_) | panel::State::TooLarge(_) => None,
    }
}
impl<'a> Change<'a> {
    #[must_use]
    pub fn forge(self) -> u16 {
        self.panel.forge
    }

    #[must_use]
    pub fn direct(self) -> bool {
        self.panel.direct
    }

    #[must_use]
    pub fn checks(self) -> Option<&'a w::HeadChecks> {
        self.panel.checks.as_ref()
    }

    #[must_use]
    pub fn check_line(self) -> Option<Said> {
        let checks = self.checks()?;
        let word = match checks.finish {
            w::FinishCheck::Passed => W::FinishPassed,
            w::FinishCheck::NoHook => W::FinishNoHook,
            w::FinishCheck::NotRun => W::FinishNotRun,
        };
        Some(commit_line(word, &checks.head))
    }

    #[must_use]
    pub fn compare(self) -> Option<&'a w::Compare> {
        self.panel.compare.as_ref()
    }

    #[must_use]
    pub fn slots(self) -> Slots {
        slot(&self.panel.step)
    }
    #[must_use]
    pub fn queue(self) -> Option<Queue<'a>> {
        queue(&self.panel.step)
    }
    #[must_use]
    pub fn tiers(self) -> &'a [Box<[u8]>] {
        match &self.panel.step {
            w::Step::Verifying(value) => value.tiers.as_slice(),
            w::Step::Red(value) => value.tiers.as_slice(),
            w::Step::Cleared(value) => value.tiers.as_slice(),
            w::Step::Ready(_)
            | w::Step::Preparing(_)
            | w::Step::Taking
            | w::Step::Producing
            | w::Step::Opening
            | w::Step::Recreating
            | w::Step::Reopening
            | w::Step::Checking
            | w::Step::Gating
            | w::Step::Queued(_)
            | w::Step::First
            | w::Step::Updating
            | w::Step::Resolving
            | w::Step::Repairing(_)
            | w::Step::Landing
            | w::Step::Landed(_)
            | w::Step::Ended => &[],
        }
    }
    #[must_use]
    pub fn line(self) -> Said {
        line(self.panel)
    }
    #[must_use]
    pub fn wait(self) -> Option<W> {
        match &self.panel.wait {
            Some(w::ChangeWait::OutboxRoom) => Some(W::OutboxRoom),
            None => None,
        }
    }
    #[must_use]
    pub fn hold(self) -> Option<(W, W, Box<[Hole]>)> {
        let cause = self.panel.hold.as_ref()?;
        let (word, holes) = hold_cause(cause);
        Some((held_step(&self.panel.step), word, holes))
    }
    #[must_use]
    pub fn way(self) -> W {
        match &self.panel.way {
            w::Way::Queue => W::WayQueue,
            w::Way::Turn => W::WayTurn,
        }
    }
    #[must_use]
    pub fn landing(self) -> Option<u64> {
        self.panel.in_landing
    }
    #[must_use]
    pub fn runs(self) -> Option<u64> {
        self.panel.runs
    }
    #[must_use]
    pub fn pull(self) -> Said {
        if self.direct() {
            return (W::DirectNoPull, Box::new([]));
        }
        match &self.panel.pull {
            Some(pull) => (W::Pull, Box::new([Hole::Number(pull.number)])),
            None => (W::NoPull, Box::new([])),
        }
    }
    #[must_use]
    pub fn repository(self) -> Said {
        (
            W::Repository,
            Box::new([
                Hole::Name(words::full_name(&self.panel.owner, &self.panel.name)),
                Hole::Name(copy_of(&self.panel.branch)),
                Hole::Name(copy_of(&self.panel.landing)),
            ]),
        )
    }
    #[must_use]
    pub fn address(self) -> Option<&'a [u8]> {
        let address = if self.direct() { &self.compare()?.address } else { &self.panel.pull.as_ref()?.address };
        if address.is_empty() { None } else { Some(address) }
    }
    /// Distinguish CI the rules do not ask for from its observed verdict
    /// and from terminal evidence absent after restart (domain/forge/change/panel.md, 1).
    #[must_use]
    pub fn ci(self) -> W {
        if !self.panel.ci_required {
            return W::NotRequired;
        }
        match &self.panel.ci {
            w::Ci::Unknown => match &self.panel.step {
                w::Step::Landed(_) | w::Step::Verifying(_) | w::Step::Red(_) | w::Step::Cleared(_) | w::Step::Ended => {
                    W::NotRead
                }
                w::Step::Ready(_)
                | w::Step::Preparing(_)
                | w::Step::Taking
                | w::Step::Producing
                | w::Step::Opening
                | w::Step::Recreating
                | w::Step::Reopening
                | w::Step::Checking
                | w::Step::Gating
                | w::Step::Queued(_)
                | w::Step::First
                | w::Step::Updating
                | w::Step::Resolving
                | w::Step::Repairing(_)
                | w::Step::Landing => W::NotYet,
            },
            w::Ci::Pending => W::Running,
            w::Ci::Passed => W::Passed,
            w::Ci::Failed => W::Failed,
        }
    }
    #[must_use]
    pub fn gates(self) -> u32 {
        self.panel.gates.len()
    }
    #[must_use]
    pub fn gate(self, index: u32) -> Option<Gate> {
        Some(gate(self.panel.gates.get(index)?))
    }
    #[must_use]
    pub fn bounds(self) -> [Said; 3] {
        let mut result: [Said; 3] =
            [(W::Repairs, Box::new([])), (W::Resolutions, Box::new([])), (W::Updates, Box::new([]))];
        for ((_, holes), used) in
            result.iter_mut().zip([&self.panel.repairs, &self.panel.resolutions, &self.panel.updates])
        {
            *holes = Box::new([Hole::Number(u64::from(used.used)), Hole::Number(u64::from(used.limit))]);
        }
        result
    }
}

fn direct_landed(panel: &w::ChangePanel, merge: &[u8; 32]) -> Said {
    (W::DirectLanded, Box::new([Hole::Name(copy_of(&panel.landing)), Hole::Name(short_commit(merge))]))
}

fn commit_line(word: W, commit: &[u8; 32]) -> Said {
    (word, Box::new([Hole::Name(short_commit(commit))]))
}

/// The first seven hexadecimal digits used on a change's panel.
#[must_use]
pub fn short_commit(commit: &[u8; 32]) -> Box<[u8]> {
    let mut digits = [0; 7];
    for (i, digit) in digits.iter_mut().enumerate() {
        let byte = *commit.get(i / 2).expect("seven nibbles in 32 bytes");
        *digit = skein_lib::bytes::hex_digit(if i % 2 == 0 { byte >> 4_u8 } else { byte });
    }
    copy_of(&digits)
}
