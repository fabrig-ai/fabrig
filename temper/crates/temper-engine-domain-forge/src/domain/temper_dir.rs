//! The landing check at a change's own head (temper/docs/design/domain/forge/temper-dir.md, 4–5,
//! and temper/docs/design/domain/forge/goal-plan.md, 5).
use alloc::boxed::Box;
use skein_forge::api::{Answer, Commit, Error, Read, State};
use skein_lib::{Decimal, Env, List, Map, Overflow, Queue, Token, Writer};
use temper_engine_domain_forge_change as change;
use temper_protocol_temper_dir::{Home, Reading, Signers, Touch, Verdict};

mod path_bound;
pub(crate) use path_bound::judge as judge_tree;

use super::{PendingStep, StepStage, finish_step, gather_read, prepared_head, step_evidence};
use crate::{
    ChangeRow, CiEvidence, Criterion, Domain, DotGoal, Limits, Repository, Request, Reviewer, Role, TemperDirEvidence,
    dot_goal, judge,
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
pub(super) struct Pass {
    judged: Judged,
    owner_short: bool,
}

#[derive(Clone, Copy, Hash, Debug)]
struct Judged {
    pair: Pair,
    tree: Commit,
    goal: bool,
    temper: bool,
    ci: CiEvidence,
}

impl Judged {
    fn evidence(self) -> TemperDirEvidence {
        if self.goal {
            TemperDirEvidence::GoalPassed {
                head: self.pair.head,
                base: self.pair.base,
                tree: self.tree,
                temper: self.temper,
                ci: self.ci,
            }
        } else {
            TemperDirEvidence::Passed { tree: self.tree, ci: self.ci }
        }
    }
}

#[derive(Clone, Copy, Hash, Debug)]
struct GoalPair {
    head: bool,
    base: bool,
}

#[derive(Clone, Copy, Hash, Debug)]
pub(super) struct Probed {
    pair: Pair,
    head: Presence,
    base: Presence,
    goal: Option<GoalPair>,
    touch: Option<Touch>,
}

/// What the pinned root listing establishes without reading files.
#[derive(Clone, Copy, Hash, Debug)]
pub(crate) struct Presence {
    pub(crate) method: bool,
    pub(crate) ci: bool,
}

impl Presence {
    pub(crate) fn read(root: &Reading) -> Option<Self> {
        Some(Self { method: root.method_present()?, ci: root.ci_present()? })
    }

    pub(crate) fn relevant(self) -> bool {
        self.method || self.ci
    }
}

pub(crate) fn ci_touch(touch: Touch, whole: bool, head: Presence, base: Presence) -> Touch {
    let removed = base.ci && !head.ci;
    let may_touch_ci = !whole && (head.ci || base.ci);
    if removed || may_touch_ci { Touch::Ci } else { touch }
}

#[derive(Hash, Debug)]
enum Probe {
    Temper { root: Reading, head: Option<Presence> },
    Goal { probed: Probed, head: Option<bool> },
}

#[derive(Hash, Debug)]
pub(crate) struct Check {
    pub(super) touch: Touch,
    pub(super) compared: bool,
    started: bool,
    probe: Option<Box<Probe>>,
    head_listing: Option<Box<Reading>>,
    fact: change::TemperDir,
    judged: Option<Judged>,
    pub(super) fault: Option<Box<[u8]>>,
    reading: Option<Box<Reading>>,
}

impl Check {
    pub(super) fn in_flight(&self) -> bool {
        self.started && self.fact == change::TemperDir::Pending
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
            compared: false,
            started: false,
            probe: None,
            head_listing: None,
            fact: change::TemperDir::Uncovered,
            judged: None,
            fault: None,
            reading: None,
        }
    }
}

/// A projected landing head can establish coverage for a `.temper/`-only change;
/// a partial comparison can also use the method at the base tip.
pub(crate) fn covered(touch: Touch, head_method: bool, base_method: bool) -> bool {
    match touch {
        Touch::Ci | Touch::Method => true,
        Touch::Temper => head_method,
        Touch::Unknown => head_method || base_method,
        Touch::None => false,
    }
}

fn eligible(d: &Domain, row: &ChangeRow, repository: &Repository) -> bool {
    guards(row, repository)
        // Already joined members use the turn's candidate, not this check of their own head.
        && !(row.change.way == change::Way::Turn && d.landing_of(row.task).is_some())
}

/// The check only guards a writable repository's landing branch.
pub(crate) fn guards(row: &ChangeRow, repository: &Repository) -> bool {
    repository.role != Role::Context && repository.kinds.push && row.base == repository.landing
}

fn goal_owner(d: &Domain, row: &ChangeRow) -> Option<u64> {
    let name = crate::tiers::name(row.repository, row.writing_branch());
    let hold = d.hold(&name)?;
    (hold.dot_goal == DotGoal::Goal && hold.task != row.task).then_some(hold.task)
}

pub(crate) fn covers_goal(d: &Domain, row: &ChangeRow, repository: &Repository) -> bool {
    guards(row, repository) && goal_owner(d, row).is_some()
}

/// Restored ready members still need a pass. Once joined, only the turn's
/// candidate is judged, even if its base subsequently gains `.goal/`.
pub(crate) fn member_checked(d: &Domain, row: &ChangeRow) -> bool {
    let Some(repository) = d.repository(row.repository) else { return true };
    if !covers_goal(d, row, repository) {
        return true;
    }
    if let Some(pass) = d.temper_dir_passes.get(&row.task) {
        pass.judged.goal
            && !pass.owner_short
            && row.change.last_head == Some(pass.judged.pair.head)
            && d.branch_head(&crate::tiers::name(row.repository, &row.base)) == Some(pass.judged.pair.base)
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
    if let Some(pull) = &step.pull { pull.state == State::Open && pull.merged.is_none() } else { false }
}

pub(super) fn needs_probe(d: &Domain, row: &ChangeRow, step: &PendingStep, decision: change::Decision) -> bool {
    if step.temper_dir.started || step.woken {
        return false;
    }
    let landing = if let change::Decision::Effect(change::Effect::Merge { .. }) = decision {
        !d.landing.held
    } else if let change::Decision::Ready = decision {
        row.change.way == change::Way::Turn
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
    // A complete probe can establish the step's default, Uncovered, for
    // a non-goal pair without method or CI. A goal still needs a joint pass.
    if let Some((head, base, _)) = probe_pair(d, row.task, pair.head, pair.base)
        && !head.relevant()
        && !base.relevant()
        && goal_owner(d, row).is_none()
    {
        return false;
    }
    if let Some(repository) = d.repository(row.repository) { can_check(d, row, repository, step) } else { false }
}

pub(super) fn probe(d: &mut Domain, env: &Env<Limits>, mut pending: PendingStep, out: &mut Queue<Request>) {
    let pair = Pair::at(&pending).expect("probe has current endpoints");
    let Some(seq) = d.sequence.checked_add(1) else { return };
    d.sequence = seq;
    let owner = Token::new(seq | (1_u64 << 62));
    pending.temper_dir.started = true;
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
    head: Option<Presence>,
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
            let Some(presence) = Presence::read(&root) else {
                finish_step(d, env, pending, out);
                return;
            };
            let pair = Pair::at(&pending).expect("probe has current endpoints");
            let (head, base) = if let Some(head) = head {
                (head, presence)
            } else {
                pending.temper_dir.head_listing = Some(Box::new(root));
                if pair.head != pair.base {
                    probe_root(d, env, owner, pending, pair.base, Some(presence), out);
                    return;
                }
                (presence, presence)
            };
            let probed = Probed { pair, head, base, goal: None, touch: None };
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
        d.temper_dir_probes.insert(pending.task, probed).expect("one probe per live change");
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
    d.temper_dir_probes.insert(pending.task, probed).expect("one probe per live change");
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
    if !probed.head.relevant() && !probed.base.relevant() {
        without_temper(d, env, owner, pending, probed, out);
    } else if pending.temper_dir.compared {
        after_paths(d, env, owner, pending, out);
    } else if let Some(touch) = probed.touch {
        pending.temper_dir.touch = touch;
        after_paths(d, env, owner, pending, out);
    } else {
        let Pair { head: after, base: before } = probed.pair;
        ask(d, env, owner, pending, StepStage::Paths, Read::Compare { before, after }, out);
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

pub(crate) fn probe_pair(
    d: &Domain,
    task: u64,
    head: Commit,
    base: Commit,
) -> Option<(Presence, Presence, Option<Touch>)> {
    let probed = d.temper_dir_probes.get(&task)?;
    if probed.pair == (Pair { head, base }) { Some((probed.head, probed.base, probed.touch)) } else { None }
}

pub(super) fn unread(d: &Domain, row: &ChangeRow) -> TemperDirEvidence {
    match d.repository(row.repository) {
        Some(repository) if eligible(d, row, repository) => TemperDirEvidence::Pending,
        Some(_) | None => TemperDirEvidence::Uncovered,
    }
}

pub(super) fn fact(d: &Domain, row: &ChangeRow, step: &PendingStep) -> change::TemperDir {
    if step.temper_dir.fact == change::TemperDir::Uncovered || unread(d, row) == TemperDirEvidence::Uncovered {
        change::TemperDir::Uncovered
    } else {
        step.temper_dir.fact
    }
}

pub(super) fn evidence(d: &Domain, row: &ChangeRow, step: &PendingStep) -> TemperDirEvidence {
    if fact(d, row, step) == change::TemperDir::Uncovered {
        if unread(d, row) == TemperDirEvidence::Pending && goal_owner(d, row).is_some() {
            TemperDirEvidence::Pending
        } else {
            TemperDirEvidence::Uncovered
        }
    } else if let Some(judged) = step.temper_dir.judged
        && Some(judged.pair) == Pair::at(step)
    {
        judged.evidence()
    } else {
        TemperDirEvidence::Pending
    }
}

pub(super) fn after_paths(
    d: &mut Domain,
    env: &Env<Limits>,
    owner: Token,
    mut pending: PendingStep,
    out: &mut Queue<Request>,
) {
    let Some(row) = d.changes.get(&pending.task) else { return };
    let Some(repository) = d.repository(row.repository) else { return };
    if !pending.temper_dir.started || pending.woken || !can_check(d, row, repository, &pending) {
        finish_step(d, env, pending, out);
        return;
    }
    let pair = Pair::at(&pending).expect("comparison has endpoints");
    let stored_probe = d.temper_dir_probes.get_mut(&pending.task).expect("comparison follows the probe");
    let mut touch = pending.temper_dir.touch;
    if pending.temper_dir.compared {
        touch = ci_touch(touch, pending.paths_whole, stored_probe.head, stored_probe.base);
    }
    pending.temper_dir.touch = touch;
    stored_probe.touch = Some(touch);
    let probed = *stored_probe;
    let base_method = probed.base.method;
    // Before a queue update the base's method could enter the head that will land.
    let head_method = probed.head.method
        || (touch == Touch::Temper
            && base_method
            && crate::readiness::selected_way(d, row) == change::Way::Queue
            && pending.contains_base != change::Status::Passed);
    if !covered(touch, head_method, base_method) {
        without_temper(d, env, owner, pending, probed, out);
    } else if !may_judge(d, row, &mut pending) {
        finish_step(d, env, pending, out);
    } else if let Some(pass) = d.temper_dir_passes.get(&pending.task)
        && pass.judged.pair == pair
        && pass.judged.temper
        && pass.judged.ci.touched == (touch == Touch::Ci)
        && pass.judged.goal == probed.goal.is_some()
    {
        passed(d, env, owner, pending, pass.judged, out);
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

fn may_judge(d: &Domain, row: &ChangeRow, pending: &mut PendingStep) -> bool {
    if crate::readiness::selected_way(d, row) == change::Way::Turn || pending.contains_base == change::Status::Passed {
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
    let reader = pending.temper_dir.reading.as_ref().expect("working reading");
    if let Some(read) = reader.next() {
        ask(d, env, owner, pending, StepStage::TemperDir, read, out);
        return;
    }
    let pair = Pair::at(&pending).expect("judgement has endpoints");
    let root_known = Presence::read(reader).is_some();
    let verdict = judge_tree(d, row.repository, reader, &env.limits);
    pending.temper_dir.reading = None;
    if (verdict.method || verdict.ci || !root_known) && !verdict.faults.is_empty() {
        pending.temper_dir.fact = change::TemperDir::Fault { head: pair.head };
        pending.temper_dir.fault = fault_words(pair.head, &verdict, 65_536);
        finish_step(d, env, pending, out);
    } else {
        let probed = d.temper_dir_probes.get(&pending.task).expect("judgement follows the probe");
        let ci = CiEvidence { touched: pending.temper_dir.touch == Touch::Ci, present: verdict.ci };
        keep_pass(
            d,
            env,
            owner,
            pending,
            Judged { pair, tree: pair.head, goal: probed.goal.is_some(), temper: true, ci },
            out,
        );
    }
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

pub(crate) fn fault_words(head: Commit, verdict: &Verdict, bound: usize) -> Option<Box<[u8]>> {
    let digits = crate::commit_text(&head);
    let mut size = Writer::measure(bound);
    let mut count = verdict.faults.len();
    loop {
        if write_faults(&mut size, &digits, verdict, count).is_ok() {
            let mut words = Writer::new(size.written());
            write_faults(&mut words, &digits, verdict, count).expect("measured fault words");
            return Some(words.finish());
        }
        count = count.checked_sub(1)?;
        size = Writer::measure(bound);
    }
}

fn write_faults(words: &mut Writer, head: &[u8], verdict: &Verdict, count: usize) -> Result<(), Overflow> {
    words.put(b"temper's check of .temper/ at ")?;
    words.put(head)?;
    words.put(b":")?;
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
    if probed.goal.is_some() {
        let pair = probed.pair;
        keep_pass(
            d,
            env,
            owner,
            pending,
            Judged { pair, tree: pair.head, goal: true, temper: false, ci: CiEvidence::default() },
            out,
        );
    } else {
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
    d.temper_dir_passes
        .insert(pending.task, Pass { judged, owner_short: false })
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
    let sign_off = d.temper_dir_sign_off(repository, judged.evidence()).is_some();
    if (judged.goal || judged.ci.touched)
        && let Some(pass) = d.temper_dir_passes.get_mut(&pending.task)
    {
        pass.owner_short = sign_off;
    }
    if sign_off {
        // The owner check changes eligibility before the root returns the reviews.
        if (super::in_queue(&row.change.state)
            || ((judged.goal || judged.ci.touched) && crate::landing::ready_state(&row.change.state)))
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

impl Domain {
    /// The root's volatile word, replaced before the forge judges again.
    pub fn give_signers(&mut self, signers: Map<(u32, u16), Signers>) {
        let mut stale = List::uncapped();
        for (task, pass) in &self.temper_dir_passes {
            if pass.judged.ci.present
                && let Some(row) = self.changes.get(task)
                && let Some(repository) = self.repository(row.repository)
                && self.signers(repository.project, row.repository.forge)
                    != signers.get(&(repository.project, row.repository.forge)).unwrap_or(&Signers::Owners)
            {
                stale.push(*task).expect("bounded live changes");
            }
        }
        for task in &stale {
            self.temper_dir_passes.remove(task);
        }
        self.signers = signers;
    }

    #[must_use]
    pub fn signers(&self, project: u32, forge: u16) -> &Signers {
        self.signers.get(&(project, forge)).unwrap_or(&Signers::Owners)
    }

    pub(crate) fn temper_dir_owner_short(&self, row: &ChangeRow) -> bool {
        let Some(pass) = self.temper_dir_passes.get(&row.task) else { return false };
        pass.owner_short
            && row.change.last_head == Some(pass.judged.pair.head)
            && self.branch_head(&crate::tiers::name(row.repository, &row.base)) == Some(pass.judged.pair.base)
    }

    /// Take the root's mapped reviews for this very step before deciding readiness.
    pub fn temper_dir_reviewed(
        &mut self,
        env: &Env<Limits>,
        owner: Token,
        reviewers: &[Reviewer],
        out: &mut Queue<Request>,
    ) {
        let before = out.len();
        let Some(mut pending) = self.steps.remove(&owner) else { return };
        let Some(row) = self.changes.get(&pending.task) else { return };
        let Some(repository) = self.repository(row.repository) else { return };
        let judged = pending.temper_dir.judged.expect("only a passed check asks for sign-off");
        if judged.ci.present && self.signers(repository.project, row.repository.forge) != &Signers::Owners {
            pending.temper_dir.fact = change::TemperDir::Pending;
            pending.temper_dir.judged = None;
            finish_step(self, env, pending, out);
            return;
        }
        let head = judged.tree;
        if let Some(Criterion::Approval { role, freshness, people }) =
            self.temper_dir_sign_off(repository, judged.evidence())
        {
            pending.temper_dir.fact = match judge::approval(
                role,
                people,
                freshness,
                head,
                &row.change.clean,
                reviewers,
                pending.reviews_complete,
            ) {
                crate::JudgeVerdict::Met => change::TemperDir::Passed,
                crate::JudgeVerdict::Wait => change::TemperDir::AwaitingOwner {
                    until: skein_lib::Wall::from_nanos(
                        env.wall.as_nanos().saturating_add(env.limits.queue_window.as_nanos()),
                    ),
                },
                crate::JudgeVerdict::Refuse => {
                    let (_, requested) = judge::approval_count(role, freshness, head, &row.change.clean, reviewers);
                    change::TemperDir::OwnerRequested { head: requested.expect("approval refusal names a review") }
                }
            };
        }
        if let Some(pass) = self.temper_dir_passes.get_mut(&pending.task)
            && Some(pass.judged.pair) == Pair::at(&pending)
            && !pending.woken
        {
            pass.owner_short = match pending.temper_dir.fact {
                change::TemperDir::AwaitingOwner { .. } => true,
                change::TemperDir::Uncovered
                | change::TemperDir::Pending
                | change::TemperDir::Update
                | change::TemperDir::Passed
                | change::TemperDir::Fault { .. }
                | change::TemperDir::OwnerRequested { .. }
                | change::TemperDir::GoalRemake { .. }
                | change::TemperDir::GoalBase => false,
            };
        }
        finish_step(self, env, pending, out);
        crate::status::recount_marked(self, &env.limits, before, out);
    }
}
