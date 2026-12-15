//! The check of the tree a turn will land (temper/docs/design/domain/forge/temper-dir.md, 4).
use super::{
    GatherRead, Pending, Stage, ask, decide, observe_tip, park_walk, path_patterns, policy, read_failed, repository,
    step, wait_for_record,
};
use crate::domain::temper_dir::{
    FaultAt, Probed, Tip, ci_touch, covered, fault_words, guards, inherited_words, keep_temper_probe, probed,
    tree_fault, tree_uncovered,
};
use crate::{CiEvidence, Domain, LandingRow, Limits, Request, TemperDirCheck, TemperDirEvidence, tree_reads};
use alloc::boxed::Box;
use skein_forge::api::{Answer, Commit, Error, Read};
use skein_lib::{Env, List, Map, Queue, Token};
use temper_protocol_temper_dir::{Reading, Touch, Verdict, Workflows};

/// The merge this gather may admit. No result survives the gather or applies
/// to a different prefix, tip or preparation.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(super) struct Target {
    member: u16,
    tree: Commit,
    tip: Commit,
    preparation: u16,
}

impl Target {
    pub(super) fn new(row: &LandingRow, p: &Pending, member: u16, tree: Commit) -> Self {
        let tip = p.facts.get(usize::from(member)).expect("target facts").main;
        Self { member, tree, tip, preparation: row.landing.preparation }
    }

    fn participates(self, row: &LandingRow, index: usize, member: &policy::Member) -> bool {
        let top = usize::from(self.member);
        member.left.is_none()
            && member.landed.is_none()
            && if row.landing.round.branch.is_empty() { index == top } else { index <= top }
    }
}

#[derive(Hash, Debug)]
pub(super) struct Check {
    target: Target,
    force: bool,
    touches: Box<[Touch]>,
    sign_offs: Box<[bool]>,
    guarded: Box<[bool]>,
    candidate: Option<Token>,
    member_probe: Option<Probed>,
    touch: Touch,
    progress: Progress,
    trees: Map<Commit, Tree>,
    initial_fault: Option<InitialFault>,
    workflows: Workflows,
    charter_revision: u64,
}

#[derive(Hash, Debug)]
struct Tree {
    reading: Reading,
    judged: Option<TreeJudgement>,
}

#[derive(Hash, Debug)]
struct TreeJudgement {
    charter_revision: u64,
    fault: Option<Verdict>,
}

/// The judgement laid on nothing only decides whether to read the base.
#[derive(Hash, Debug)]
struct InitialFault {
    charter_revision: u64,
    faulted: bool,
}

#[derive(Hash, Debug)]
enum Progress {
    Member(u16),
    MemberBase(u16),
    MemberWalk(u16),
    CandidateProbe(Commit),
    CandidateWalk,
    Probing { member: u16, commit: Commit },
    Reading(Commit),
    Tip(Judgement),
    Checked(Judgement),
}

#[derive(Hash, Debug)]
pub(super) enum Judgement {
    Pass { members: Box<[TemperDirEvidence]> },
    Fault(CandidateFault),
}

#[derive(Hash, Debug)]
pub(super) struct CandidateFault {
    pub(super) departing: Box<[bool]>,
    pub(super) why: policy::Leave,
    words: Box<[u8]>,
}

pub(super) fn checked(p: &Pending, target: Target, force: bool) -> Option<&Judgement> {
    let check = p.temper_dir.as_deref()?;
    if check.target == target
        && check.force == force
        && let Progress::Checked(judgement) = &check.progress
    {
        Some(judgement)
    } else {
        None
    }
}

pub(super) fn evidence(p: &Pending, member: u16) -> TemperDirEvidence {
    let check = p.temper_dir.as_deref().expect("merge's candidate was checked");
    let Progress::Checked(Judgement::Pass { members }) = &check.progress else {
        unreachable!("a merge requires a completed pass")
    };
    *members.get(usize::from(member)).expect("one judgement per member")
}

pub(super) fn merge_paths(p: &Pending) -> (Commit, Option<Token>) {
    let check = p.temper_dir.as_deref().expect("merge checked its target");
    (check.target.tip, check.candidate)
}

pub(super) fn start(
    d: &mut Domain,
    env: &Env<Limits>,
    owner: Token,
    p: Pending,
    row: &LandingRow,
    target: Target,
    out: &mut Queue<Request>,
) {
    if p.temper_dir.is_some() {
        step(d, env, p.task, p.entry, p.heard, out);
        return;
    }
    let repo = repository(row.landing.members.get(usize::from(target.member)).expect("target member"));
    let Some(configured) = d.configured(repo.forge) else {
        read_failed(d, row, &p, Some(Error::NotInstalled), out);
        return;
    };
    let workflows = crate::workflows::directories(configured.kind);
    let count = u32::try_from(row.landing.members.len()).expect("bounded members");
    let mut touches = List::with_capacity(count);
    let mut sign_offs = List::with_capacity(count);
    let mut guarded = List::with_capacity(count);
    for _ in &row.landing.members {
        touches.push(Touch::None).expect("one touch per member");
        sign_offs.push(false).expect("one sign-off per member");
        guarded.push(false).expect("one coverage bit per member");
    }
    let check = Box::new(Check {
        target,
        force: d.temper_dir_sign_off_in_force(row.landing.project),
        touches: touches.into_boxed(),
        sign_offs: sign_offs.into_boxed(),
        guarded: guarded.into_boxed(),
        candidate: None,
        member_probe: None,
        touch: Touch::None,
        progress: Progress::Member(0),
        trees: Map::with_capacity(count.saturating_mul(2).saturating_add(2)),
        initial_fault: None,
        workflows,
        charter_revision: d.charter_revision,
    });
    members(d, env, owner, p, row, check, out);
}

fn members(
    d: &mut Domain,
    env: &Env<Limits>,
    owner: Token,
    mut p: Pending,
    row: &LandingRow,
    mut check: Box<Check>,
    out: &mut Queue<Request>,
) {
    let Progress::Member(from) = check.progress else { unreachable!("walking members in order") };
    let before = check.target.tip;
    for (index, member) in row.landing.members.iter().enumerate().skip(usize::from(from)) {
        if !check.target.participates(row, index, member) {
            continue;
        }
        let change = d.change(member.change).expect("member change");
        let repo = change.repository;
        let repository = d.repository(repo).expect("adopted member repository");
        if !guards(change, repository) {
            continue;
        }
        *check.guarded.get_mut(index).expect("member coverage") = true;
        let facts = p.facts.get(index).expect("member facts");
        let after = facts.head;
        let position = u16::try_from(index).expect("member position");
        let probe = if let Some(probe) = probed(d, member.change, after, before) {
            probe
        } else {
            // A joined member may have no probe at these tips after restart.
            for commit in [after, before] {
                if let Some(read) = check.read(env, commit, true) {
                    check.progress = Progress::Probing { member: position, commit };
                    p.stage = Stage::TemperDir;
                    p.temper_dir = Some(check);
                    ask(d, env, owner, p, repo, read, out);
                    return;
                }
            }
            let head = check.tip(after).expect("member head was probed");
            let base = check.tip(before).expect("base was probed");
            let probe = Probed::new(after, before, head, base);
            keep_temper_probe(d, member.change, probe);
            probe
        };
        if !probe.needs_walk(check.force) {
            continue;
        }
        check.member_probe = Some(probe);
        let pair = tree_reads::Pair { repository: repo, before, after };
        if before == after || (facts.contains_main == policy::Status::Passed && facts.main == before) {
            member_walk(d, env, owner, p, row, check, position, pair, out);
        } else {
            check.progress = Progress::MemberBase(position);
            p.stage = Stage::TemperDir;
            p.temper_dir = Some(check);
            ask(d, env, owner, p, repo, pair.comparison(), out);
        }
        return;
    }
    candidate(d, env, owner, p, row, check, out);
}

#[expect(clippy::too_many_arguments, reason = "the walk continues the pinned member gather")]
fn member_walk(
    d: &mut Domain,
    env: &Env<Limits>,
    owner: Token,
    mut p: Pending,
    row: &LandingRow,
    mut check: Box<Check>,
    index: u16,
    pair: tree_reads::Pair,
    out: &mut Queue<Request>,
) {
    check.progress = Progress::MemberWalk(index);
    p.stage = Stage::TemperDir;
    p.temper_dir = Some(check);
    let scope = tree_reads::Scope::Member(p.task, index);
    let (_, patterns) = path_patterns(d, row);
    park_walk(d, env, owner, p, scope, pair, patterns, out);
}

fn candidate(
    d: &mut Domain,
    env: &Env<Limits>,
    owner: Token,
    mut p: Pending,
    row: &LandingRow,
    mut check: Box<Check>,
    out: &mut Queue<Request>,
) {
    let Target { tip: before, tree: after, member, .. } = check.target;
    let repo = repository(row.landing.members.get(usize::from(member)).expect("target member"));
    let (mut needed, patterns) = path_patterns(d, row);
    if check.guarded.contains(&true) {
        for commit in [after, before] {
            if let Some(read) = check.read(env, commit, true) {
                check.progress = Progress::CandidateProbe(commit);
                p.stage = Stage::TemperDir;
                p.temper_dir = Some(check);
                ask(d, env, owner, p, repo, read, out);
                return;
            }
        }
        let head = check.tip(after).expect("candidate was probed");
        let base = check.tip(before).expect("base was probed");
        let probe = Probed::new(after, before, head, base);
        needed |= probe.needs_walk(check.force);
    }
    if needed {
        check.progress = Progress::CandidateWalk;
        p.stage = Stage::TemperDir;
        p.temper_dir = Some(check);
        let pair = tree_reads::Pair { repository: repo, before, after };
        let scope = tree_reads::Scope::Candidate(p.task, member);
        park_walk(d, env, owner, p, scope, pair, patterns, out);
    } else {
        check.progress = Progress::Checked(pass(&check, false, false));
        p.temper_dir = Some(check);
        decide(d, owner, p, out);
    }
}

pub(super) fn walked(
    d: &mut Domain,
    env: &Env<Limits>,
    owner: Token,
    mut p: Pending,
    row: &LandingRow,
    id: Token,
    out: &mut Queue<Request>,
) {
    let mut check = p.temper_dir.take().expect("pending landing walk");
    let walked = d.tree_walks.result(id).expect("retained walk just completed");
    let touch = walked.touch;
    match check.progress {
        Progress::MemberWalk(index) => {
            let probe = check.member_probe.take().expect("member walk follows the pinned probe");
            let ci = ci_touch(touch, walked.temper_whole, probe.head, probe.base);
            *check.touches.get_mut(usize::from(index)).expect("member touch") = ci;
            *check.sign_offs.get_mut(usize::from(index)).expect("member sign-off") = probe.sign_off(touch);
            check.progress = Progress::Member(index.checked_add(1).expect("bounded members"));
            members(d, env, owner, p, row, check, out);
        }
        Progress::CandidateWalk => {
            check.candidate = Some(id);
            if check.guarded.contains(&true) {
                let head = check.tip(check.target.tree).expect("candidate was probed");
                let base = check.tip(check.target.tip).expect("base was probed");
                check.touch = ci_touch(touch, walked.temper_whole, head, base);
            }
            read_tree(d, env, owner, p, row, check, out);
        }
        Progress::Member(_)
        | Progress::MemberBase(_)
        | Progress::CandidateProbe(_)
        | Progress::Probing { .. }
        | Progress::Reading(_)
        | Progress::Tip(_)
        | Progress::Checked(_) => unreachable!("only walk stages receive a walk"),
    }
}

pub(super) fn answered(
    d: &mut Domain,
    env: &Env<Limits>,
    owner: Token,
    mut p: Pending,
    row: &LandingRow,
    answer: &Result<Answer, Error>,
    out: &mut Queue<Request>,
) {
    if p.woken {
        step(d, env, p.task, p.entry, p.heard, out);
        return;
    }
    let mut check = p.temper_dir.take().expect("pending candidate check");
    match &mut check.progress {
        Progress::MemberBase(index) => {
            let position = *index;
            let Read::Compare { before, after } = p.read else { unreachable!("member merge base read") };
            let pull_base = p.paths.get(usize::from(position)).expect("member paths").pull_base;
            let member = row.landing.members.get(usize::from(position)).expect("walked member");
            let checks = d.change(member.change).expect("member change").checks;
            let pair = tree_reads::Pair { repository: p.repository, before, after }.with_merge_base(
                checks,
                answer.as_ref().ok(),
                pull_base,
            );
            member_walk(d, env, owner, p, row, check, position, pair, out);
        }
        Progress::Probing { member, commit } => {
            let tree = check.trees.get_mut(commit).expect("pending root");
            if tree.reading.take(answer).is_err() || Tip::from_root(&tree.reading).is_none() {
                read_failed(d, row, &p, answer.as_ref().err().copied(), out);
            } else {
                check.progress = Progress::Member(*member);
                members(d, env, owner, p, row, check, out);
            }
        }
        Progress::CandidateProbe(commit) => {
            let tree = check.trees.get_mut(commit).expect("pending candidate root");
            if tree.reading.take(answer).is_err() || Tip::from_root(&tree.reading).is_none() {
                read_failed(d, row, &p, answer.as_ref().err().copied(), out);
            } else {
                candidate(d, env, owner, p, row, check, out);
            }
        }
        Progress::Reading(commit) => {
            let tree = check.trees.get_mut(commit).expect("pending tree");
            if tree.reading.take(answer).is_err() {
                read_failed(d, row, &p, answer.as_ref().err().copied(), out);
            } else {
                read_tree(d, env, owner, p, row, check, out);
            }
        }
        Progress::Tip(_) => {
            let Ok(Answer::Commit(tip)) = answer else {
                read_failed(d, row, &p, answer.as_ref().err().copied(), out);
                return;
            };
            if !row.landing.round.branch.is_empty() {
                let seen = observe_tip(d, env, p.repository, &row.landing.branch, Some(*tip), out);
                if wait_for_record(d, row, &p, seen, out) {
                    return;
                }
            }
            if *tip != check.target.tip {
                step(d, env, p.task, p.entry, p.heard, out);
                return;
            }
            if check.charter_revision != d.charter_revision {
                read_tree(d, env, owner, p, row, check, out);
                return;
            }
            let Progress::Tip(judgement) = check.progress else { unreachable!("tip follows judgement") };
            check.progress = Progress::Checked(judgement);
            p.temper_dir = Some(check);
            decide(d, owner, p, out);
        }
        Progress::Member(_) | Progress::MemberWalk(_) | Progress::CandidateWalk | Progress::Checked(_) => {
            unreachable!("not waiting for a forge answer")
        }
    }
}

fn read_tree(
    d: &mut Domain,
    env: &Env<Limits>,
    owner: Token,
    mut p: Pending,
    row: &LandingRow,
    mut check: Box<Check>,
    out: &mut Queue<Request>,
) {
    let member = row.landing.members.get(usize::from(check.target.member)).expect("target member");
    let repo = repository(member);
    check.charter_revision = d.charter_revision;
    let judgement = match assess(d, env, row, &mut check, repo) {
        Assessment::Read { commit, read } => {
            check.progress = Progress::Reading(commit);
            p.stage = Stage::TemperDir;
            p.temper_dir = Some(check);
            ask(d, env, owner, p, repo, read, out);
            return;
        }
        Assessment::Unattributed => {
            // A faulty candidate can come from preparation rather than any
            // member's edits. Do not repair a member whose own walk is clean.
            read_failed(d, row, &p, Some(Error::InvalidAnswer), out);
            return;
        }
        Assessment::Judged(judgement) => judgement,
    };
    let branch = if row.landing.round.branch.is_empty() {
        d.change(member.change).expect("target change").base.clone()
    } else {
        row.landing.branch.clone()
    };
    check.progress = Progress::Tip(judgement);
    p.temper_dir = Some(check);
    // Don't reuse the tip cached before the file reads.
    p.reads.remove(&(repo, GatherRead::Branch(branch.clone())));
    ask(d, env, owner, p, repo, Read::Branch { branch }, out);
}

enum Assessment {
    Read { commit: Commit, read: Read },
    Unattributed,
    Judged(Judgement),
}

impl Check {
    /// At `root_only`, read the listing just to establish coverage.
    fn read(&mut self, env: &Env<Limits>, commit: Commit, root_only: bool) -> Option<Read> {
        if !self.trees.contains_key(&commit) {
            let reading = Reading::new(commit, env.limits.client.answer_bytes, self.workflows);
            let read = reading.next().expect("new reader lists the root");
            self.trees.insert(commit, Tree { reading, judged: None }).expect("bounded prefix reads");
            return Some(read);
        }
        let tree = self.trees.get(&commit).expect("tree is kept");
        if root_only || tree_uncovered(&tree.reading) {
            return None;
        }
        tree.reading.next()
    }

    fn tip(&self, commit: Commit) -> Option<Tip> {
        Tip::from_root(&self.trees.get(&commit)?.reading)
    }

    fn candidate_faults(&mut self, d: &Domain, limits: &Limits, repo: skein_forge::api::Repository) -> bool {
        if let Some(initial) = &self.initial_fault
            && initial.charter_revision == d.charter_revision
        {
            return initial.faulted;
        }
        let tree = self.trees.get(&self.target.tree).expect("judge the read candidate");
        let faulted = tree_fault(d, repo, &tree.reading, limits, None).is_some();
        self.initial_fault = Some(InitialFault { charter_revision: d.charter_revision, faulted });
        faulted
    }

    /// Every verdict used for attribution is laid on the round's base.
    fn fault(
        &mut self,
        d: &Domain,
        limits: &Limits,
        repo: skein_forge::api::Repository,
        commit: Commit,
    ) -> Option<&Verdict> {
        let tree = self.trees.get(&commit).expect("judge a read tree");
        if match &tree.judged {
            Some(judged) => judged.charter_revision != d.charter_revision,
            None => true,
        } {
            let base = self.trees.get(&self.target.tip).expect("base was read");
            let fault = tree_fault(d, repo, &tree.reading, limits, Some(&base.reading));
            let tree = self.trees.get_mut(&commit).expect("judged tree is kept");
            tree.judged = Some(TreeJudgement { charter_revision: d.charter_revision, fault });
        }
        self.trees.get(&commit)?.judged.as_ref()?.fault.as_ref()
    }
}

fn assess(
    d: &Domain,
    env: &Env<Limits>,
    row: &LandingRow,
    check: &mut Check,
    repo: skein_forge::api::Repository,
) -> Assessment {
    let Target { tree, tip, .. } = check.target;
    if !check.guarded.contains(&true) {
        return Assessment::Judged(pass(check, false, false));
    }
    let head = check.tip(tree).expect("candidate was probed");
    let base = check.tip(tip).expect("base was probed");
    if !covered(check.touch, head.method, base.method) {
        return Assessment::Judged(pass(check, false, head.ci));
    }
    if let Some(read) = check.read(env, tree, false) {
        return Assessment::Read { commit: tree, read };
    }
    if !check.candidate_faults(d, &env.limits, repo) {
        return Assessment::Judged(pass(check, true, head.ci));
    }
    if let Some(read) = check.read(env, tip, false) {
        return Assessment::Read { commit: tip, read };
    }
    let attributed = any_touch(&check.touches);
    if let Some(fault) = check.fault(d, &env.limits, repo, tip) {
        if !attributed {
            return Assessment::Unattributed;
        }
        let words = inherited_words(tip, fault);
        let departing = departing(row, &check.touches, None);
        return Assessment::Judged(Judgement::Fault(CandidateFault { departing, why: policy::Leave::Held, words }));
    }
    if check.fault(d, &env.limits, repo, tree).is_none() {
        return Assessment::Judged(pass(check, true, head.ci));
    }
    if !attributed {
        return Assessment::Unattributed;
    }
    search(d, env, row, check, repo)
}

fn any_touch(touches: &[Touch]) -> bool {
    for &touch in touches {
        if touches_temper(touch) {
            return true;
        }
    }
    false
}

fn touches_temper(touch: Touch) -> bool {
    match touch {
        Touch::Ci | Touch::Method | Touch::Temper | Touch::Unknown => true,
        Touch::None => false,
    }
}

#[derive(Clone, Copy, Debug)]
struct Suspect {
    unit: u16,
    prefix: Commit,
}

fn suspects(row: &LandingRow, check: &Check) -> Box<[Suspect]> {
    let mut units = List::with_capacity(u32::try_from(check.touches.len()).expect("bounded members"));
    let mut last = None;
    for (member, touch) in row.landing.members.iter().zip(&check.touches) {
        if !touches_temper(*touch) || last == Some(member.unit) {
            continue;
        }
        // Use the unit's whole prefix, even when its last member touched nothing of .temper/.
        let mut prefix = check.target.tree;
        for (index, sibling) in row.landing.members.iter().enumerate() {
            if sibling.unit == member.unit
                && check.target.participates(row, index, sibling)
                && let Some(candidate) = sibling.candidate
            {
                prefix = candidate;
            }
        }
        units.push(Suspect { unit: member.unit, prefix }).expect("at most one unit per member");
        last = Some(member.unit);
    }
    // Later non-suspects inherit this boundary's verdict; the candidate is its measured red.
    let length = units.len();
    units.get_mut(length.checked_sub(1).expect("a covered fault has a suspect")).expect("top suspect").prefix =
        check.target.tree;
    units.into_boxed()
}

fn departing(row: &LandingRow, touches: &[Touch], unit: Option<u16>) -> Box<[bool]> {
    let mut marked = List::with_capacity(u32::try_from(touches.len()).expect("bounded members"));
    for (member, touch) in row.landing.members.iter().zip(touches) {
        marked
            .push(touches_temper(*touch) && (unit.is_none() || unit == Some(member.unit)))
            .expect("one fact per member");
    }
    marked.into_boxed()
}

fn search(
    d: &Domain,
    env: &Env<Limits>,
    row: &LandingRow,
    check: &mut Check,
    repo: skein_forge::api::Repository,
) -> Assessment {
    let suspects = suspects(row, check);
    let mut green = 0;
    let mut red = suspects.len();
    // Replay the midpoint rule from the base; cached verdicts never issue another read.
    for _ in &suspects {
        let distance = red.checked_sub(green).expect("green is below red");
        if distance == 1 {
            break;
        }
        let mid = green.saturating_add(distance / 2);
        let prefix = suspects.get(mid.saturating_sub(1)).expect("interior suspect boundary").prefix;
        if let Some(read) = check.read(env, prefix, false) {
            return Assessment::Read { commit: prefix, read };
        }
        if check.fault(d, &env.limits, repo, prefix).is_some() {
            red = mid;
        } else {
            green = mid;
        }
    }
    let suspect = suspects.get(red.saturating_sub(1)).expect("red suspect");
    let red = suspect.prefix;
    let green = if green == 0 {
        check.target.tip
    } else {
        suspects.get(green.saturating_sub(1)).expect("green suspect").prefix
    };
    let fault = check.fault(d, &env.limits, repo, red).expect("red boundary faults");
    let why = policy::Leave::TemperDir { red, green };
    let words = fault_words(FaultAt::Boundary { red, green }, fault, 65_536).expect("bounded fault account");
    let departing = departing(row, &check.touches, Some(suspect.unit));
    Assessment::Judged(Judgement::Fault(CandidateFault { departing, why, words }))
}

fn pass(check: &Check, covered: bool, ci_present: bool) -> Judgement {
    let mut members = List::with_capacity(u32::try_from(check.touches.len()).expect("bounded members"));
    let unattributed_ci = check.touch == Touch::Ci && !check.touches.contains(&Touch::Ci);
    let attributed = any_touch(&check.touches);
    for ((&touch, &sign_off), &guarded) in check.touches.iter().zip(&check.sign_offs).zip(&check.guarded) {
        let ci = CiEvidence { touched: touch == Touch::Ci || unattributed_ci, present: ci_present };
        let check = if guarded && (ci.touched || covered && (touches_temper(touch) || !attributed)) {
            TemperDirCheck::Passed { tree: check.target.tree, ci }
        } else {
            TemperDirCheck::Uncovered
        };
        members.push(TemperDirEvidence { check, sign_off }).expect("one judgement per member");
    }
    Judgement::Pass { members: members.into_boxed() }
}

pub(super) fn withdraw_uncovered(
    d: &mut Domain,
    row: &LandingRow,
    p: &Pending,
    target: Target,
    evidence: &[TemperDirEvidence],
    out: &mut Queue<Request>,
) {
    let check = p.temper_dir.as_deref().expect("checked candidate");
    for (index, member) in row.landing.members.iter().enumerate() {
        if target.participates(row, index, member)
            && *check.guarded.get(index).expect("member coverage")
            && !crate::domain::temper_dir::covers_ci(*evidence.get(index).expect("member evidence"))
        {
            let head = p.facts.get(index).expect("member facts").head;
            crate::domain::temper_dir::withdraw_uncovered(d, member.change, head, out);
        }
    }
}

pub(super) fn take_fault(p: &mut Pending) -> CandidateFault {
    let check = p.temper_dir.take().expect("faulted check");
    let Progress::Checked(Judgement::Fault(fault)) = check.progress else {
        unreachable!("only a fault makes members leave")
    };
    fault
}

pub(super) fn tell_members(
    d: &mut Domain,
    env: &Env<Limits>,
    row: &LandingRow,
    fault: CandidateFault,
    out: &mut Queue<Request>,
) {
    for (member, departing) in row.landing.members.iter().zip(fault.departing) {
        if !departing || member.left != Some(fault.why) {
            continue;
        }
        if fault.why == policy::Leave::Held {
            crate::domain::hold_candidate_member(d, env, member.change, &fault.words, out);
        } else {
            crate::domain::repair_candidate_member(d, env, member.change, member.head, &fault.words, out);
        }
    }
}
