//! The landing check at a change's own head (temper/docs/design/domain/forge/temper-dir.md, 4–5,
//! and temper/docs/design/domain/forge/goal-plan.md, 5).
use alloc::boxed::Box;
use skein_forge::api::{Answer, Commit, Error, Read, State};
use skein_lib::{Decimal, Env, List, Overflow, Queue, Token, Wall, Writer};
use temper_engine_domain_forge_change as change;
use temper_protocol_temper_dir::{Home, Reading, Touch, Verdict};

mod path_bound;
pub use path_bound::{judge_tree, project_charters, revision_files};

use super::{PendingStep, StepStage, finish_step, gather_read, prepared_head, step_evidence};
use crate::{
    ChangeRow, CiEvidence, Domain, DotGoal, Limits, OwnerAsk, OwnerAskEnd, Repository, Request, Reviewer, Role,
    SignOff, TemperDirCheck, TemperDirEvidence, dot_goal, judge, standing::owner_at,
};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
struct Pair {
    head: Commit,
    base: Commit,
}

impl Pair {
    fn at(step: &PendingStep) -> Option<Self> {
        let base = step.base_read?;
        if step.base_tip != Some(base) {
            return None;
        }
        Some(Self { head: step.branch?, base })
    }
}

#[derive(Hash, Debug)]
pub(super) enum Pass {
    Recheck,
    Kept { judged: Judged, owner_short: bool },
}

#[derive(Clone, Copy, Hash, Debug)]
pub(super) struct Judged {
    pair: Pair,
    tree: Commit,
    goal: bool,
    temper: bool,
    ci: CiEvidence,
}

impl Judged {
    fn evidence(self) -> TemperDirCheck {
        if self.goal {
            TemperDirCheck::GoalPassed {
                head: self.pair.head,
                base: self.pair.base,
                tree: self.tree,
                temper: self.temper,
                ci: self.ci,
            }
        } else if self.temper {
            TemperDirCheck::Passed { tree: self.tree, ci: self.ci }
        } else {
            TemperDirCheck::Uncovered
        }
    }
}

#[derive(Clone, Copy, Hash, Debug)]
struct GoalPair {
    head: bool,
    base: bool,
}

#[derive(Clone, Copy, Hash, Debug)]
pub(crate) struct Tip {
    pub(crate) method: bool,
    pub(crate) ci: bool,
    temper: bool,
}

impl Tip {
    #[cfg(test)]
    pub(crate) const fn uncovered() -> Self {
        Self { method: false, ci: false, temper: false }
    }

    pub(crate) fn from_root(root: &Reading) -> Option<Self> {
        Some(Self { method: root.method_present()?, ci: root.ci_present()?, temper: root.root_present()? })
    }
}

#[derive(Clone, Copy, Hash, Debug)]
pub(crate) struct Probed {
    pair: Pair,
    pub(crate) head: Tip,
    pub(crate) base: Tip,
    goal: Option<GoalPair>,
}

impl Probed {
    pub(crate) const fn new(head: Commit, base: Commit, head_tip: Tip, base_tip: Tip) -> Self {
        Self { pair: Pair { head, base }, head: head_tip, base: base_tip, goal: None }
    }

    pub(crate) const fn check_possible(self) -> bool {
        self.head.method || self.base.method || self.head.ci || self.base.ci
    }

    pub(crate) const fn has_temper(self) -> bool {
        self.head.temper || self.base.temper
    }

    pub(crate) const fn needs_walk(self, sign_off: bool) -> bool {
        self.check_possible() || (sign_off && self.has_temper())
    }

    pub(crate) const fn sign_off(self, touch: Touch) -> bool {
        match touch {
            Touch::Ci | Touch::Method | Touch::Temper => true,
            Touch::Unknown => self.has_temper(),
            Touch::None => false,
        }
    }
}

pub(crate) fn ci_touch(touch: Touch, whole: bool, head: Tip, base: Tip) -> Touch {
    let may_touch_ci = !whole && (head.ci || base.ci);
    if may_touch_ci { Touch::Ci } else { touch }
}

#[derive(Hash, Debug)]
enum Probe {
    Temper { root: Reading, head: Option<Tip> },
    Goal { probed: Probed, head: Option<bool> },
}

#[derive(Hash, Debug)]
pub(crate) struct Check {
    pub(super) touch: Touch,
    sign_off: bool,
    force: Option<bool>,
    probe: Option<Box<Probe>>,
    probed: Option<Probed>,
    head_listing: Option<Box<Reading>>,
    base_listing: Option<Box<Reading>>,
    fact: change::TemperDir,
    judged: Option<Judged>,
    pub(super) fault: Option<Box<[u8]>>,
    reading: Option<Box<Reading>>,
    faulted_head: Option<Box<Reading>>,
}

impl Check {
    pub(super) fn in_flight(&self) -> bool {
        self.force.is_some() && self.fact == change::TemperDir::Pending
    }

    pub(super) fn wait_for_walk(&mut self) {
        self.fact = change::TemperDir::Pending;
    }

    pub(super) fn probing_goal(&self) -> bool {
        match self.probe.as_deref() {
            Some(Probe::Goal { .. }) => true,
            Some(Probe::Temper { .. }) | None => false,
        }
    }

    pub(crate) const fn new() -> Self {
        Self {
            touch: Touch::Unknown,
            sign_off: false,
            force: None,
            probe: None,
            probed: None,
            head_listing: None,
            base_listing: None,
            fact: change::TemperDir::Uncovered,
            judged: None,
            fault: None,
            reading: None,
            faulted_head: None,
        }
    }
}

/// A projected landing head can establish coverage for a `.temper/`-only change;
/// an incomplete walk can also use the method at the base tip.
pub(crate) fn covered(touch: Touch, head_method: bool, base_method: bool) -> bool {
    match touch {
        Touch::Ci | Touch::Method => true,
        Touch::Temper => head_method,
        Touch::Unknown => head_method || base_method,
        Touch::None => false,
    }
}

fn eligible(d: &Domain, row: &ChangeRow, repository: &Repository) -> bool {
    guards_change(d, row, repository)
        // Already joined members use the turn's candidate, not this check of their own head.
        && !(row.change.way == change::Way::Turn && d.landing_of(row.task).is_some())
}

fn writable(repository: &Repository) -> bool {
    repository.role != Role::Context && repository.kinds.push
}

/// The check guards a writable repository's landing branch.
pub(crate) fn guards(row: &ChangeRow, repository: &Repository) -> bool {
    writable(repository) && row.base == repository.landing
}

/// The `.temper/` guard also follows direct changes into an adopted goal's branch.
fn guards_change(d: &Domain, row: &ChangeRow, repository: &Repository) -> bool {
    if !writable(repository) {
        return false;
    }
    if row.base == repository.landing {
        return true;
    }
    if row.direct
        && let DotGoal::Goal | DotGoal::Project | DotGoal::Documents =
            d.dot_goal(&crate::tiers::name(row.repository, &row.base))
    {
        return true;
    }
    false
}

fn goal_owner(d: &Domain, row: &ChangeRow) -> Option<u64> {
    let name = crate::tiers::name(row.repository, row.writing_branch());
    let hold = d.hold(&name)?;
    (hold.dot_goal == DotGoal::Goal && hold.task != row.task).then_some(hold.task)
}

pub(crate) fn covers_goal(d: &Domain, row: &ChangeRow, repository: &Repository) -> bool {
    guards(row, repository) && goal_owner(d, row).is_some()
}

/// Ready members with a moved sign-off or their own `.goal/` need a current
/// check before joining. Once joined, only the turn's candidate is judged.
pub(crate) fn member_checked(d: &Domain, row: &ChangeRow) -> bool {
    let Some(repository) = d.repository(row.repository) else { return true };
    if recheck_member(d, row.task) && eligible(d, row, repository) {
        return false;
    }
    let pass = d.temper_dir_passes.get(&row.task);
    if !covers_goal(d, row, repository) {
        return true;
    }
    if let Some(Pass::Kept { judged, owner_short }) = pass {
        judged.goal
            && !owner_short
            && row.change.last_head == Some(judged.pair.head)
            && d.branch_head(&crate::tiers::name(row.repository, &row.base)) == Some(judged.pair.base)
    } else {
        false
    }
}

fn can_check(d: &Domain, row: &ChangeRow, repository: &Repository, step: &PendingStep) -> bool {
    if !eligible(d, row, repository)
        || step.heard.cancelled
        || step.contains_head == change::Status::Passed
        || Pair::at(step).is_none()
        || super::matches_updating(&row.change.state)
    {
        return false;
    }
    if row.direct {
        true
    } else if let Some(pull) = &step.pull {
        pull.state == State::Open && pull.merged.is_none()
    } else {
        false
    }
}

pub(super) fn needs_probe(d: &Domain, row: &ChangeRow, step: &PendingStep, decision: &change::Decision) -> bool {
    if step.temper_dir.force.is_some() || step.woken {
        return false;
    }
    let landing = if let change::Decision::Delegate(change::Delegate::Land { .. }) = decision {
        true
    } else if let change::Decision::Effect(change::Effect::Merge { .. }) = decision {
        !d.landing.held
    } else if let change::Decision::Ready = decision {
        row.direct || row.change.way == change::Way::Turn
    } else if row.direct
        && let change::Decision::Wait { .. } = decision
        && let change::State::Queued { .. } | change::State::First { .. } = row.change.state
    {
        true
    } else if let change::Decision::Wait { .. } = decision
        && row.change.way == change::Way::Turn
        && let change::State::Ready { .. } = row.change.state
    {
        !member_checked(d, row)
    } else if let change::Decision::Effect(change::Effect::Update { .. })
    | change::Decision::Delegate(
        change::Delegate::Resolve { .. } | change::Delegate::Merge { from: Some(_), .. },
    ) = decision
        && let change::State::First { .. } = row.change.state
    {
        goal_owner(d, row).is_some()
    } else {
        false
    };
    // An owner-short change waits out of the queue. A new review must be
    // judged before it can become first and propose a merge again.
    if !landing && !d.temper_dir_owner_short(row) {
        return false;
    }
    let Some(pair) = Pair::at(step) else { return false };
    let Some(repository) = d.repository(row.repository) else { return false };
    // A complete probe can establish Uncovered for both the check and sign-off.
    if let Some(probed) = probed(d, row.task, pair.head, pair.base)
        && !probed.needs_walk(in_force(d, repository))
        && goal_owner(d, row).is_none()
        && !recheck_member(d, row.task)
    {
        return false;
    }
    can_check(d, row, repository, step)
}

pub(super) fn probe(d: &mut Domain, env: &Env<Limits>, mut pending: PendingStep, out: &mut Queue<Request>) {
    let pair = Pair::at(&pending).expect("probe has current endpoints");
    let Some(seq) = d.sequence.checked_add(1) else { return };
    d.sequence = seq;
    let owner = Token::new(seq | (1_u64 << 62));
    let row = d.changes.get(&pending.task).expect("probing change");
    let repository = d.repository(row.repository).expect("adopted repository");
    pending.temper_dir.force = Some(in_force(d, repository));
    pending.temper_dir.fact = change::TemperDir::Pending;
    if let Some(probed) = d.temper_dir_probes.get(&pending.task).copied()
        && probed.pair == pair
    {
        probed_temper(d, env, owner, pending, probed, out);
    } else {
        probe_root(d, env, owner, pending, pair.head, None, out);
    }
}

fn probe_root(
    d: &mut Domain,
    env: &Env<Limits>,
    owner: Token,
    mut pending: PendingStep,
    commit: Commit,
    head: Option<Tip>,
    out: &mut Queue<Request>,
) {
    // The earlier gather has finished; this probe still owes its reads.
    // Refresh retains the count when probing the next endpoint of the pair.
    let Some(row) = d.changes.get(&pending.task) else { return };
    let Some(root) = crate::workflows::temper_reading(d, env, row.repository, commit) else {
        finish_step(d, env, pending, out);
        return;
    };
    super::arm_gather(d, env, &pending, out);
    let read = root.next().expect("new reader lists the root");
    pending.temper_dir.probe = Some(Box::new(Probe::Temper { root, head }));
    ask(d, env, owner, pending, StepStage::TemperProbe, read, out);
}

pub(super) fn probe_answered(
    d: &mut Domain,
    env: &Env<Limits>,
    owner: Token,
    mut pending: PendingStep,
    answer: &Result<Answer, Error>,
    out: &mut Queue<Request>,
) {
    let probe = *pending.temper_dir.probe.take().expect("probe read pending");
    if pending.woken {
        finish_step(d, env, pending, out);
        return;
    }
    match probe {
        Probe::Temper { mut root, head } => {
            if root.take(answer).is_err() {
                finish_step(d, env, pending, out);
                return;
            }
            let Some(tip) = Tip::from_root(&root) else {
                finish_step(d, env, pending, out);
                return;
            };
            let pair = Pair::at(&pending).expect("probe has current endpoints");
            let probed = if let Some(head) = head {
                pending.temper_dir.base_listing = Some(Box::new(root));
                Probed::new(pair.head, pair.base, head, tip)
            } else {
                pending.temper_dir.head_listing = Some(Box::new(root));
                if pair.head != pair.base {
                    probe_root(d, env, owner, pending, pair.base, Some(tip), out);
                    return;
                }
                Probed::new(pair.head, pair.base, tip, tip)
            };
            probed_temper(d, env, owner, pending, probed, out);
        }
        Probe::Goal { mut probed, head } => {
            let commit = if head.is_some() { probed.pair.base } else { probed.pair.head };
            let holds = match dot_goal::result(commit, answer) {
                Some(dot_goal::Probe::None) => false,
                Some(dot_goal::Probe::Holds { .. }) => true,
                None => {
                    finish_step(d, env, pending, out);
                    return;
                }
            };
            if let Some(head) = head {
                probed.goal = Some(GoalPair { head, base: holds });
            } else if probed.pair.head == probed.pair.base {
                probed.goal = Some(GoalPair { head: holds, base: holds });
            } else {
                goal_part(d, env, owner, pending, probed, Some(holds), out);
                return;
            }
            keep_probe(d, env, owner, pending, probed, out);
        }
    }
}

fn probed_temper(
    d: &mut Domain,
    env: &Env<Limits>,
    owner: Token,
    pending: PendingStep,
    mut probed: Probed,
    out: &mut Queue<Request>,
) {
    let Some(row) = d.changes.get(&pending.task) else { return };
    if goal_owner(d, row).is_none() {
        probed.goal = None;
    } else if probed.goal.is_none() {
        keep_temper_probe(d, pending.task, probed);
        goal_part(d, env, owner, pending, probed, None, out);
        return;
    }
    keep_probe(d, env, owner, pending, probed, out);
}

fn goal_part(
    d: &mut Domain,
    env: &Env<Limits>,
    owner: Token,
    mut pending: PendingStep,
    mut probed: Probed,
    head: Option<bool>,
    out: &mut Queue<Request>,
) {
    let Some(row) = d.changes.get(&pending.task) else { return };
    let repository = row.repository;
    let head = match head {
        Some(head) => Some(head),
        None => crate::closer::goal_root(d, repository, probed.pair.head),
    };
    if let Some(head) = head {
        let base = if probed.pair.head == probed.pair.base {
            Some(head)
        } else {
            crate::closer::goal_root(d, repository, probed.pair.base)
        };
        if let Some(base) = base {
            probed.goal = Some(GoalPair { head, base });
            keep_probe(d, env, owner, pending, probed, out);
            return;
        }
    }
    let commit = if head.is_some() { probed.pair.base } else { probed.pair.head };
    pending.temper_dir.probe = Some(Box::new(Probe::Goal { probed, head }));
    ask(
        d,
        env,
        owner,
        pending,
        StepStage::TemperProbe,
        dot_goal::read_bounded(commit, env.limits.client.answer_bytes),
        out,
    );
}

fn keep_probe(
    d: &mut Domain,
    env: &Env<Limits>,
    owner: Token,
    pending: PendingStep,
    probed: Probed,
    out: &mut Queue<Request>,
) {
    keep_temper_probe(d, pending.task, probed);
    probed_pair(d, env, owner, pending, probed, out);
}

#[derive(Clone, Copy)]
enum GoalJudgement {
    Pass,
    Remake(Commit),
    Reprepare,
    Hold,
}

fn judge_goal(row: &ChangeRow, pair: Pair, goal: GoalPair) -> GoalJudgement {
    if row.source.is_none() {
        if goal.head {
            GoalJudgement::Remake(pair.head)
        } else if goal.base {
            GoalJudgement::Remake(pair.base)
        } else {
            GoalJudgement::Pass
        }
    } else if goal.base {
        if !row.goal_base_released {
            GoalJudgement::Hold
        } else if row.prepared_base != Some(pair.base) {
            GoalJudgement::Reprepare
        } else {
            GoalJudgement::Pass
        }
    } else if goal.head {
        GoalJudgement::Reprepare
    } else {
        GoalJudgement::Pass
    }
}

fn probed_pair(
    d: &mut Domain,
    env: &Env<Limits>,
    owner: Token,
    mut pending: PendingStep,
    probed: Probed,
    out: &mut Queue<Request>,
) {
    let Some(row) = d.changes.get(&pending.task) else { return };
    if let Some(goal) = probed.goal {
        match judge_goal(row, probed.pair, goal) {
            GoalJudgement::Pass => {}
            GoalJudgement::Remake(at) => {
                pending.temper_dir.fact = change::TemperDir::GoalRemake { at };
                finish_step(d, env, pending, out);
                return;
            }
            GoalJudgement::Reprepare => {
                prepared_head::reprepare(d, env, &pending, out);
                return;
            }
            GoalJudgement::Hold => {
                pending.temper_dir.fact = change::TemperDir::GoalBase;
                finish_step(d, env, pending, out);
                return;
            }
        }
    }
    pending.temper_dir.probed = Some(probed);
    if !probed.needs_walk(pending.temper_dir.force.expect("probing sign-off")) {
        without_temper(d, env, owner, pending, probed, out);
    } else if pending.walked.is_some() {
        after_walk(d, env, owner, pending, out);
    } else {
        super::start_step_walk(d, env, owner, pending, out);
    }
}

fn ask(
    d: &mut Domain,
    env: &Env<Limits>,
    owner: Token,
    mut pending: PendingStep,
    stage: StepStage,
    read: Read,
    out: &mut Queue<Request>,
) {
    let Some(row) = d.changes.get(&pending.task) else { return };
    let repository = row.repository;
    pending.stage = stage;
    d.steps.insert(owner, pending).expect("one step per change");
    gather_read(d, env, owner, repository, read, out);
}

pub(crate) fn probed(d: &Domain, task: u64, head: Commit, base: Commit) -> Option<Probed> {
    let probed = d.temper_dir_probes.get(&task)?;
    (probed.pair == Pair { head, base }).then_some(*probed)
}

pub(crate) fn keep_temper_probe(d: &mut Domain, task: u64, probed: Probed) {
    d.temper_dir_probes.insert(task, probed).expect("one probe per live change");
}

/// A kept pass includes owner eligibility. Probes only describe the two tips.
pub(crate) fn forget_pass(d: &mut Domain, task: u64) {
    if let Some(row) = d.change(task)
        && row.change.way == change::Way::Turn
        && crate::landing::ready_state(&row.change.state)
        && let Some(repository) = d.repository(row.repository)
        && eligible(d, row, repository)
    {
        // A ready member can wait without proposing Ready again. Fence its
        // admission until its own step checks it under the new sign-off.
        d.temper_dir_passes.insert(task, Pass::Recheck).expect("one pass per live change");
    } else {
        d.temper_dir_passes.remove(&task);
    }
}

#[expect(clippy::match_like_matches_macro, reason = "the foundation requires explicit matching")]
fn recheck_member(d: &Domain, task: u64) -> bool {
    if let Some(Pass::Recheck) = d.temper_dir_passes.get(&task) { true } else { false }
}

pub(crate) fn in_force(d: &Domain, repository: &Repository) -> bool {
    d.temper_dir_sign_off_in_force(repository.project)
}

pub(super) fn unread(d: &Domain, row: &ChangeRow) -> TemperDirEvidence {
    match d.repository(row.repository) {
        Some(repository) if eligible(d, row, repository) => {
            TemperDirEvidence { check: TemperDirCheck::Pending, sign_off: false }
        }
        Some(_) | None => TemperDirEvidence::UNCOVERED,
    }
}

pub(super) fn fact(d: &Domain, row: &ChangeRow, step: &PendingStep) -> change::TemperDir {
    if step.temper_dir.fact == change::TemperDir::Uncovered || unread(d, row) == TemperDirEvidence::UNCOVERED {
        change::TemperDir::Uncovered
    } else {
        step.temper_dir.fact
    }
}

pub(super) fn evidence(d: &Domain, row: &ChangeRow, step: &PendingStep) -> TemperDirEvidence {
    let check = if fact(d, row, step) == change::TemperDir::Uncovered {
        if unread(d, row).check == TemperDirCheck::Pending && goal_owner(d, row).is_some() {
            TemperDirCheck::Pending
        } else {
            TemperDirCheck::Uncovered
        }
    } else if let Some(judged) = step.temper_dir.judged
        && Some(judged.pair) == Pair::at(step)
    {
        judged.evidence()
    } else {
        TemperDirCheck::Pending
    };
    TemperDirEvidence { check, sign_off: step.temper_dir.sign_off && unread(d, row) != TemperDirEvidence::UNCOVERED }
}

pub(super) fn after_walk(
    d: &mut Domain,
    env: &Env<Limits>,
    owner: Token,
    mut pending: PendingStep,
    out: &mut Queue<Request>,
) {
    let Some(row) = d.changes.get(&pending.task) else { return };
    let Some(repository) = d.repository(row.repository) else { return };
    if pending.temper_dir.force.is_none()
        || pending.woken
        || !current(d, row, &pending)
        || !can_check(d, row, repository, &pending)
    {
        finish_step(d, env, pending, out);
        return;
    }
    let pair = Pair::at(&pending).expect("walk has endpoints");
    let probed = pending.temper_dir.probed.expect("walk follows the pinned probe");
    let Some(walked) = (if let Some(id) = pending.walked { d.tree_walks.result(id) } else { None }) else {
        super::walk_failed(d, env, pending, out);
        return;
    };
    let touch = walked.touch;
    pending.temper_dir.sign_off = probed.sign_off(touch);
    let touch = ci_touch(touch, walked.temper_whole, probed.head, probed.base);
    pending.temper_dir.touch = touch;
    let base_method = probed.base.method;
    // Before a queue update the base's method could enter the head that will land.
    let head_method = probed.head.method
        || (touch == Touch::Temper
            && base_method
            && row.change.way == change::Way::Queue
            && pending.contains_base != change::Status::Passed);
    if !covered(touch, head_method, base_method) {
        without_temper(d, env, owner, pending, probed, out);
    } else if !may_judge(row, &mut pending) {
        finish_step(d, env, pending, out);
    } else if let Some(Pass::Kept { judged, .. }) = d.temper_dir_passes.get(&pending.task)
        && judged.pair == pair
        && judged.temper
        && judged.ci.touched == (touch == Touch::Ci)
        && judged.goal == probed.goal.is_some()
    {
        passed(d, env, owner, pending, *judged, out);
    } else {
        pending.temper_dir.reading = match pending.temper_dir.head_listing.take() {
            Some(listing) => Some(listing),
            None => {
                let Some(reading) = crate::workflows::temper_reading(d, env, row.repository, pair.head) else {
                    finish_step(d, env, pending, out);
                    return;
                };
                Some(Box::new(reading))
            }
        };
        next(d, env, owner, pending, out);
    }
}

fn may_judge(row: &ChangeRow, pending: &mut PendingStep) -> bool {
    if row.change.way == change::Way::Turn || pending.contains_base == change::Status::Passed {
        true
    } else {
        if pending.contains_base == change::Status::Failed {
            pending.temper_dir.fact = change::TemperDir::Update;
        }
        false
    }
}

pub(super) fn answered(
    d: &mut Domain,
    env: &Env<Limits>,
    owner: Token,
    mut pending: PendingStep,
    answer: &Result<Answer, Error>,
    out: &mut Queue<Request>,
) {
    let reading = pending.temper_dir.reading.as_mut().expect("file read has its reader");
    if pending.woken || reading.take(answer).is_err() {
        finish_step(d, env, pending, out);
    } else {
        next(d, env, owner, pending, out);
    }
}

fn next(d: &mut Domain, env: &Env<Limits>, owner: Token, mut pending: PendingStep, out: &mut Queue<Request>) {
    let Some(row) = d.changes.get(&pending.task) else { return };
    let repo = row.repository;
    let reader = pending.temper_dir.reading.take().expect("working reading");
    let below = pending.temper_dir.faulted_head.is_some();
    if (!below || !tree_uncovered(&reader))
        && let Some(read) = reader.next()
    {
        pending.temper_dir.reading = Some(reader);
        ask(d, env, owner, pending, StepStage::TemperDir, read, out);
        return;
    }
    let pair = Pair::at(&pending).expect("judgement has endpoints");
    let (head, mut base) =
        if let Some(head) = pending.temper_dir.faulted_head.take() { (head, Some(reader)) } else { (reader, None) };
    // Rejudge after reading the base so all judgements use the current charters.
    if tree_fault(d, repo, &head, &env.limits, None).is_some() {
        if base.is_none() && pair.head != pair.base {
            let reading = match pending.temper_dir.base_listing.take() {
                Some(base) => base,
                None => {
                    let Some(reading) = crate::workflows::temper_reading(d, env, repo, pair.base) else {
                        finish_step(d, env, pending, out);
                        return;
                    };
                    Box::new(reading)
                }
            };
            if !tree_uncovered(&reading)
                && let Some(read) = reading.next()
            {
                pending.temper_dir.faulted_head = Some(head);
                pending.temper_dir.reading = Some(reading);
                ask(d, env, owner, pending, StepStage::TemperDir, read, out);
                return;
            }
            base = Some(reading);
        }
        let below = base.as_deref().unwrap_or(&head);
        if let Some(fault) = tree_fault(d, repo, below, &env.limits, Some(below)) {
            inherited(&mut pending, pair.base, &fault);
            finish_step(d, env, pending, out);
            return;
        }
        // A shared head and base already passed laid on itself.
        if let Some(base) = base.as_deref()
            && let Some(fault) = tree_fault(d, repo, &head, &env.limits, Some(base))
        {
            pending.temper_dir.fact = change::TemperDir::Fault { head: pair.head };
            pending.temper_dir.fault = fault_words(FaultAt::Head(pair.head), &fault, 65_536);
            finish_step(d, env, pending, out);
            return;
        }
    }
    let probed = d.temper_dir_probes.get(&pending.task).expect("judgement follows the probe");
    let ci = CiEvidence { touched: pending.temper_dir.touch == Touch::Ci, present: head.ci_present() == Some(true) };
    keep_pass(
        d,
        env,
        owner,
        pending,
        Judged { pair, tree: pair.head, goal: probed.goal.is_some(), temper: true, ci },
        out,
    );
}

pub(crate) fn tree_uncovered(reader: &Reading) -> bool {
    reader.method_present() == Some(false) && reader.ci_present() == Some(false)
}

pub(crate) fn tree_fault(
    d: &Domain,
    repo: skein_forge::api::Repository,
    reader: &Reading,
    limits: &Limits,
    laid_on: Option<&Reading>,
) -> Option<Verdict> {
    if tree_uncovered(reader) {
        return None;
    }
    let verdict = judge_tree(d, repo, reader, limits, laid_on);
    if verdict.faults.is_empty() { None } else { Some(verdict) }
}

fn inherited(pending: &mut PendingStep, base: Commit, verdict: &Verdict) {
    pending.temper_dir.fact = change::TemperDir::Inherited;
    pending.temper_dir.fault = Some(inherited_words(base, verdict));
}

pub(crate) fn inherited_words(base: Commit, verdict: &Verdict) -> Box<[u8]> {
    fault_words(
        FaultAt::Base(base),
        verdict,
        skein_lib::usize_of(jig_domain_core_vocabulary::tasks::HOLD_ACCOUNT_BYTES),
    )
    .expect("task hold fits the check's heading and count")
}

pub(crate) fn home(d: &Domain, provider: skein_forge::api::Repository) -> Home {
    let repository = d.repository(provider).expect("adopted repository");
    match d.home(repository.project) {
        Some(home) if home.provider == provider => Home::Here,
        Some(home) => {
            let mut name = Writer::new(home.owner.len().saturating_add(1).saturating_add(home.name.len()));
            name.put(&home.owner).expect("sized owner");
            name.put(b"/").expect("sized separator");
            name.put(&home.name).expect("sized name");
            Home::Elsewhere { name: name.finish() }
        }
        None => Home::None,
    }
}

#[derive(Clone, Copy)]
pub(crate) enum FaultAt {
    Head(Commit),
    Base(Commit),
    Boundary { red: Commit, green: Commit },
}

pub(crate) fn fault_words(at: FaultAt, verdict: &Verdict, bound: usize) -> Option<Box<[u8]>> {
    let mut size = Writer::measure(bound);
    let mut count = verdict.faults.len();
    loop {
        if write_faults(&mut size, at, verdict, count).is_ok() {
            let mut words = Writer::new(size.written());
            write_faults(&mut words, at, verdict, count).expect("measured fault words");
            return Some(words.finish());
        }
        count = count.checked_sub(1)?;
        size = Writer::measure(bound);
    }
}

fn write_faults(words: &mut Writer, at: FaultAt, verdict: &Verdict, count: usize) -> Result<(), Overflow> {
    words.put(b"temper's check of .temper/ at ")?;
    match at {
        FaultAt::Head(head) => {
            words.put(&crate::commit_text(&head))?;
            words.put(b":")?;
        }
        FaultAt::Base(base) => {
            words.put(&crate::commit_text(&base))?;
            words.put(
                b", the tree this change lands on, found faults no change here made; mend the base, then release:",
            )?;
        }
        FaultAt::Boundary { red, green } => {
            words.put(&crate::commit_text(&red))?;
            words.put(b", above ")?;
            words.put(&crate::commit_text(&green))?;
            words.put(b":")?;
        }
    }

    for fault in verdict.faults.get(..count).expect("bounded fault count") {
        words.put(b"\n")?;
        fault.write(words)?;
    }
    let more = u64::from(verdict.more).saturating_add(skein_lib::len_u64(verdict.faults.len().saturating_sub(count)));
    if more != 0 {
        words.put(b"\nand ")?;
        words.put(Decimal::of(more).as_bytes())?;
        words.put(b" more")?;
    }
    Ok(())
}

fn without_temper(
    d: &mut Domain,
    env: &Env<Limits>,
    owner: Token,
    mut pending: PendingStep,
    probed: Probed,
    out: &mut Queue<Request>,
) {
    let Some(row) = d.changes.get(&pending.task) else { return };
    if !current(d, row, &pending) {
        finish_step(d, env, pending, out);
        return;
    }
    let goal = probed.goal.is_some();
    if goal || (pending.temper_dir.force == Some(true) && pending.temper_dir.sign_off) {
        let pair = probed.pair;
        keep_pass(
            d,
            env,
            owner,
            pending,
            Judged { pair, tree: pair.head, goal, temper: false, ci: CiEvidence::default() },
            out,
        );
    } else {
        if recheck_member(d, pending.task) {
            d.temper_dir_passes.remove(&pending.task);
        }
        pending.temper_dir.fact = change::TemperDir::Uncovered;
        finish_step(d, env, pending, out);
    }
}

fn keep_pass(
    d: &mut Domain,
    env: &Env<Limits>,
    owner: Token,
    pending: PendingStep,
    judged: Judged,
    out: &mut Queue<Request>,
) {
    let Some(row) = d.changes.get(&pending.task) else { return };
    if !current(d, row, &pending) {
        finish_step(d, env, pending, out);
        return;
    }
    d.temper_dir_passes
        .insert(pending.task, Pass::Kept { judged, owner_short: false })
        .expect("one pass per bounded live change");
    passed(d, env, owner, pending, judged, out);
}

fn passed(
    d: &mut Domain,
    env: &Env<Limits>,
    owner: Token,
    mut pending: PendingStep,
    judged: Judged,
    out: &mut Queue<Request>,
) {
    pending.temper_dir.judged = Some(judged);
    pending.temper_dir.fact = change::TemperDir::Passed;
    let Some(row) = d.changes.get(&pending.task) else { return };
    let repository = d.repository(row.repository).expect("adopted repository");
    let sign_off = d.temper_dir_sign_off(repository, evidence(d, row, &pending)).is_some();
    let ready = crate::landing::ready_state(&row.change.state);
    if (judged.goal || judged.ci.touched || ready)
        && let Some(Pass::Kept { owner_short, .. }) = d.temper_dir_passes.get_mut(&pending.task)
    {
        *owner_short = sign_off;
    }
    if sign_off {
        // The owner check changes eligibility before the root returns the reviews.
        if (super::in_queue(&row.change.state) || ready)
            && let Some(tasks) = crate::views::changes_mark(d, row.repository)
        {
            super::emit(out, Request::Marked { tasks: Box::new(tasks) });
        }
        let evidence = step_evidence(d, row, &pending, row.change.clone());
        let task = pending.task;
        pending.read = None;
        d.steps.insert(owner, pending).expect("one step per change");
        super::emit(out, Request::Reviewed { task, evidence, temper_dir: Some(owner) });
    } else {
        finish_step(d, env, pending, out);
    }
}

pub(super) fn current(d: &Domain, row: &ChangeRow, step: &PendingStep) -> bool {
    if let Some(force) = step.temper_dir.force
        && let Some(repository) = d.repository(row.repository)
    {
        in_force(d, repository) == force
    } else {
        true
    }
}

/// The walk, or just the pinned probes, can rule out the mandatory CI guard.
pub(super) fn uncovered_ask(d: &Domain, row: &ChangeRow, step: &PendingStep) -> Option<Commit> {
    let ask = row.owner_ask?;
    let pair = Pair::at(step)?;
    let repository = d.repository(row.repository)?;
    if Some(ask.head) != row.change.last_head
        || ask.head != pair.head
        || !can_check(d, row, repository, step)
        || in_force(d, repository)
    {
        return None;
    }
    let probe = probed(d, row.task, pair.head, pair.base)?;
    let no_ci = if let Some(id) = step.walked
        && let Some(walked) = d.tree_walks.result(id)
    {
        ci_touch(walked.touch, walked.temper_whole, probe.head, probe.base) != Touch::Ci
    } else {
        !probe.head.ci && !probe.base.ci
    };
    no_ci.then_some(ask.head)
}

pub(crate) fn covers_ci(evidence: TemperDirEvidence) -> bool {
    match evidence.check {
        TemperDirCheck::Passed { ci, .. } | TemperDirCheck::GoalPassed { ci, .. } => ci.touched,
        TemperDirCheck::Pending | TemperDirCheck::Uncovered => false,
    }
}

pub(crate) fn withdraw_uncovered(d: &mut Domain, task: u64, head: Commit, out: &mut Queue<Request>) {
    if let Some(row) = d.changes.get(&task)
        && let Some(ask) = row.owner_ask
        && ask.head == head
        && row.change.last_head == Some(head)
    {
        withdraw_saved(d, task, b"the sign-off in force no longer covers its change", out);
    }
}

pub(super) fn ask_owner(d: &Domain, row: &ChangeRow, step: &PendingStep, until: Wall, out: &mut Queue<Request>) {
    let walked = d.tree_walks.result(step.walked.expect("an owner wait follows a walk")).expect("the kept walk");
    let head = step.branch.expect("an owner wait has a head");
    let what = owner_what(walked);
    super::emit(out, Request::OwnerApproval { task: row.task, head, what, until });
}

fn owner_what(walked: &crate::tree_reads::Kept) -> Box<[u8]> {
    let prefix: &[u8] = match walked.touch {
        Touch::Ci => return Box::from(&b".temper/ci.toml, which decides the project's gates and tiers"[..]),
        Touch::Method => b"temper's method in .temper/: ",
        Touch::Temper => b".temper/: ",
        Touch::Unknown => return Box::from(&b"more than temper could read through, so it may touch .temper/"[..]),
        Touch::None => unreachable!("an uncovered change asks no owner"),
    };
    let mut words = List::uncapped();
    crate::routing::append(&mut words, prefix);
    let mut count = 0_u64;
    for path in &walked.paths() {
        if !path.starts_with(b".temper/") {
            continue;
        }
        if count < 3 {
            if count > 0 {
                crate::routing::append(&mut words, b", ");
            }
            crate::routing::append(&mut words, path);
        }
        count = count.saturating_add(1);
    }
    if count > 3 {
        crate::routing::append(&mut words, b" and ");
        crate::routing::append(&mut words, Decimal::of(count.saturating_sub(3)).as_bytes());
        crate::routing::append(&mut words, b" more");
    }
    words.into_boxed()
}

pub(super) fn link(d: &mut Domain, change: u64, ask: OwnerAsk, out: &mut Queue<Request>) {
    let Some(row) = d.changes.get_mut(&change) else { return };
    if row.frozen() || row.change.last_head != Some(ask.head) || row.owner_ask.is_some() {
        return;
    }
    row.owner_ask = Some(ask);
    let row = row.clone();
    super::save_change(d, out, row);
}

pub(super) fn no_person(d: &mut Domain, env: &Env<Limits>, task: u64, words: &[u8], out: &mut Queue<Request>) {
    withdraw_saved(d, task, b"no person owns the project", out);
    super::hold_candidate_member(d, env, task, words, out);
}

pub(super) fn withdraw_saved(d: &mut Domain, task: u64, reason: &'static [u8], out: &mut Queue<Request>) {
    let Some(row) = d.changes.get_mut(&task) else { return };
    if withdraw(row, reason, out) {
        let row = row.clone();
        super::save_change(d, out, row);
    }
}

fn withdraw(row: &mut ChangeRow, reason: &'static [u8], out: &mut Queue<Request>) -> bool {
    let Some(ask) = row.owner_ask.take() else { return false };
    let reason = if row.direct && row.change.last_head != Some(ask.head) {
        super::approval_ask::new_head(row.change.last_head)
    } else {
        Box::from(reason)
    };
    super::emit(out, Request::WithdrawOwnerAsk { change: row.task, task: ask.task, reason });
    true
}

/// The link survives holds and a turn's departure as long as the change and its head still qualify.
pub(super) fn withdraw_if_superseded(d: &Domain, row: &mut ChangeRow, out: &mut Queue<Request>) -> bool {
    let Some(ask) = row.owner_ask else { return false };
    let reason: &[u8] = if super::landed_commit(&row.change.state).is_some() {
        b"its change landed"
    } else if row.frozen() {
        b"its change ended"
    } else if row.change.last_head != Some(ask.head) {
        b"its change has a new head"
    } else if let Some(repository) = d.repository(row.repository)
        && guards_change(d, row, repository)
    {
        return false;
    } else {
        b"its change left its landing branch"
    };
    withdraw(row, reason, out)
}

pub(super) fn owner_ask_ended(
    d: &mut Domain,
    env: &Env<Limits>,
    change: u64,
    task: u64,
    end: OwnerAskEnd,
    out: &mut Queue<Request>,
) {
    let Some(mut row) = d.changes.get(&change).cloned() else { return };
    let Some(ask) = row.owner_ask else { return };
    if row.frozen() || ask.task != task || row.change.last_head != Some(ask.head) {
        return;
    }
    let before = crate::panel::ready(&row);
    let owned = row.change.owns_turn;
    match end {
        OwnerAskEnd::Cancelled => return,
        OwnerAskEnd::Approved { by, at } => {
            row.owner_signed = Some(SignOff { person: by, head: ask.head, at });
            row.owner_words = None;
        }
        OwnerAskEnd::Declined { words } => {
            row.owner_signed = None;
            row.owner_words = Some(crate::owner_words(&words));
            let repair = change::State::Repairing { requested: false, why: change::Repair::Owner { head: ask.head } };
            if let change::State::Held { was, .. } = &mut row.change.state {
                **was = repair;
            } else {
                row.change.state = repair;
            }
            row.change.owns_turn = false;
        }
    }
    row.owner_ask = None;
    super::wake_after_turn(d, &row, owned);
    super::save_queue_change(d, env, before, row, out);
    d.procedure_wakes.insert(change, true).expect("one pending wake per change");
}

impl Domain {
    pub(crate) fn temper_dir_owner_short(&self, row: &ChangeRow) -> bool {
        if let Some(ask) = row.owner_ask
            && Some(ask.head) == row.change.last_head
        {
            return true;
        }
        let Some(Pass::Kept { judged, owner_short }) = self.temper_dir_passes.get(&row.task) else { return false };
        *owner_short
            && row.change.last_head == Some(judged.pair.head)
            && self.branch_head(&crate::tiers::name(row.repository, &row.base)) == Some(judged.pair.base)
    }

    /// Take the root's mapped reviews for this very step before deciding readiness.
    pub fn temper_dir_reviewed(
        &mut self,
        env: &Env<Limits>,
        owner: Token,
        reviews: (&[Reviewer], Option<SignOff>),
        out: &mut Queue<Request>,
    ) {
        let before = out.len();
        let Some(mut pending) = self.steps.remove(&owner) else { return };
        let Some(row) = self.changes.get(&pending.task) else { return };
        if !current(self, row, &pending) {
            finish_step(self, env, pending, out);
            return;
        }
        let Some(repository) = self.repository(row.repository) else { return };
        let judged = pending.temper_dir.judged.expect("only a passed check asks for sign-off");
        let head = judged.tree;
        if self.temper_dir_sign_off(repository, evidence(self, row, &pending)).is_some() {
            let owner = owner_at(row, Some(judged.pair.head), reviews.1);
            let (reviews, complete) = if row.direct { (&[][..], true) } else { (reviews.0, pending.reviews_complete) };
            pending.temper_dir.fact =
                match judge::temper_dir_approval(head, &row.change.clean, (reviews, owner), complete) {
                    (crate::JudgeVerdict::Met, _) => change::TemperDir::Passed,
                    (crate::JudgeVerdict::Wait, _) => change::TemperDir::AwaitingOwner {
                        until: Wall::from_nanos(env.wall.as_nanos().saturating_add(env.limits.queue_window.as_nanos())),
                    },
                    (crate::JudgeVerdict::Refuse, requested) => {
                        change::TemperDir::OwnerRequested { head: requested.expect("approval refusal names a review") }
                    }
                };
        }
        if let Some(Pass::Kept { judged, owner_short }) = self.temper_dir_passes.get_mut(&pending.task)
            && Some(judged.pair) == Pair::at(&pending)
            && !pending.woken
        {
            *owner_short = match pending.temper_dir.fact {
                change::TemperDir::AwaitingOwner { .. } => true,
                change::TemperDir::Uncovered
                | change::TemperDir::Pending
                | change::TemperDir::Update
                | change::TemperDir::Passed
                | change::TemperDir::Fault { .. }
                | change::TemperDir::Inherited
                | change::TemperDir::OwnerRequested { .. }
                | change::TemperDir::GoalRemake { .. }
                | change::TemperDir::GoalBase => false,
            };
        }
        if !row.direct
            && pending.temper_dir.fact == change::TemperDir::Passed
            && !pending.woken
            && let Some(ask) = row.owner_ask
            && ask.head == judged.pair.head
            && judge::temper_dir_approval(head, &row.change.clean, (reviews.0, None), pending.reviews_complete).0
                == crate::JudgeVerdict::Met
        {
            withdraw_saved(self, pending.task, b"an owner's approval on the forge counted first", out);
        }
        finish_step(self, env, pending, out);
        crate::status::recount_marked(self, &env.limits, before, out);
    }
}
