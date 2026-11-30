//! The check of the tree a turn will land (temper/docs/design/domain/forge/temper-dir.md, 4).
use super::{
    GatherRead, Pending, Stage, ask, decide, observe_tip, policy, read_failed, repository, step, wait_for_record,
};
use crate::domain::temper_dir::{
    FaultAt, Probed, Tip, ci_touch, covered, fault_words, guards, in_force, inherited_words, keep_temper_probe, probed,
    tree_fault, tree_uncovered,
};
use crate::{CiEvidence, Domain, LandingRow, Limits, Request, TemperDirCheck, TemperDirEvidence};
use alloc::boxed::Box;
use skein_forge::api::{Answer, Commit, Error, Read};
use skein_lib::{Env, List, Map, Queue, Token, len_u64};
use temper_protocol_temper_dir::{Reading, Touch, Verdict, Workflows, touched};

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
pub(super) struct Comparison {
    before: Commit,
    after: Commit,
    touch: Touch,
    whole: bool,
}

impl Comparison {
    pub(super) fn new(before: Commit, after: Commit, answer: &Result<Answer, Error>) -> Self {
        let (touch, whole) = if let Ok(Answer::Compare { before: from, after: to, changed, files, .. }) = answer
            && *from == before
            && *to == after
        {
            let whole = len_u64(files.len()) == *changed;
            (touched(files, whole), whole)
        } else {
            (Touch::Unknown, false)
        };
        Self { before, after, touch, whole }
    }
}

#[derive(Hash, Debug)]
pub(super) struct Check {
    target: Target,
    touches: Box<[Touch]>,
    sign_offs: Box<[bool]>,
    progress: Progress,
    trees: Map<Commit, Tree>,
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

#[derive(Hash, Debug)]
enum Progress {
    Comparing(u16),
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

pub(super) fn checked(p: &Pending, target: Target) -> Option<&Judgement> {
    let check = p.temper_dir.as_deref()?;
    if check.target == target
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
    let members = u32::try_from(row.landing.members.len()).expect("bounded members");
    let mut touches = List::with_capacity(members);
    let mut sign_offs = List::with_capacity(members);
    for _ in &row.landing.members {
        touches.push(Touch::None).expect("one touch per member");
        sign_offs.push(false).expect("one sign-off per member");
    }
    let check = Box::new(Check {
        target,
        touches: touches.into_boxed(),
        sign_offs: sign_offs.into_boxed(),
        progress: Progress::Comparing(0),
        trees: Map::with_capacity(members.saturating_mul(2).saturating_add(2)),
        workflows,
        charter_revision: d.charter_revision,
    });
    compare(d, env, owner, p, row, check, out);
}

fn compare(
    d: &mut Domain,
    env: &Env<Limits>,
    owner: Token,
    mut p: Pending,
    row: &LandingRow,
    mut check: Box<Check>,
    out: &mut Queue<Request>,
) {
    let Progress::Comparing(from) = check.progress else { unreachable!("comparing members") };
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
        let force = in_force(d, repository);
        let after = p.facts.get(index).expect("member facts").head;
        let position = u16::try_from(index).expect("member position");
        let mut probe = probed(d, member.change, after, before);
        if probe.is_none() {
            // A joined member may have no probe at these endpoints (for example, after a restart).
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
            let base = check.tip(before).expect("member base was probed");
            probe = Some(Probed::new(after, before, head, base));
        }
        let check_possible = match probe {
            Some(probe) => probe.check_possible(),
            None => true,
        };
        let sign_off_possible = force
            && match probe {
                Some(probe) => probe.has_temper(),
                None => false,
            };
        if !check_possible && !sign_off_possible {
            if let Some(probe) = probe {
                keep_temper_probe(d, member.change, probe);
            }
            continue;
        }
        if let Some(touch) = member_touch(&p, index, before, after, probe) {
            if check_possible {
                *check.touches.get_mut(index).expect("member touch") = touch;
            }
            if let Some(mut probe) = probe {
                *check.sign_offs.get_mut(index).expect("member sign-off") = force && probe.sign_off(touch);
                probe.touch = Some(touch);
                keep_temper_probe(d, member.change, probe);
            }
        } else {
            check.progress = Progress::Comparing(position);
            p.stage = Stage::TemperDir;
            p.temper_dir = Some(check);
            ask(d, env, owner, p, repo, Read::Compare { before, after }, out);
            return;
        }
    }
    if could_cover(&check.touches, true, true) {
        read_tree(d, env, owner, p, row, check, out);
    } else {
        finish(d, owner, p, check, out);
    }
}

fn member_touch(p: &Pending, index: usize, before: Commit, after: Commit, probe: Option<Probed>) -> Option<Touch> {
    let paths = p.paths.get(index).expect("member paths");
    if let Some(diff) = &paths.comparison
        && diff.before == before
        && diff.after == after
    {
        Some(match probe {
            Some(probe) => ci_touch(diff.touch, diff.whole, probe.head, probe.base),
            None => diff.touch,
        })
    } else if let Some(probe) = probe {
        probe.touch
    } else {
        None
    }
}

fn could_cover(touches: &[Touch], candidate_method: bool, base_method: bool) -> bool {
    for touch in touches {
        if covered(*touch, candidate_method, base_method) {
            return true;
        }
    }
    false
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
        Progress::Comparing(index) => {
            let Read::Compare { before, after } = p.read else { unreachable!("member comparison") };
            // Even with a failed comparison, the candidate and base can establish coverage.
            p.paths.get_mut(usize::from(*index)).expect("member paths").comparison =
                Some(Comparison::new(before, after, answer));
            compare(d, env, owner, p, row, check, out);
        }
        Progress::Probing { member, commit } => {
            let tree = check.trees.get_mut(commit).expect("pending root");
            if tree.reading.take(answer).is_err() || Tip::from_root(&tree.reading).is_none() {
                read_failed(d, row, &p, answer.as_ref().err().copied(), out);
            } else {
                check.progress = Progress::Comparing(*member);
                compare(d, env, owner, p, row, check, out);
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
                let seen = observe_tip(d, &env.limits, p.repository, &row.landing.branch, Some(*tip), out);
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
        Progress::Checked(_) => unreachable!("completed check reads nothing"),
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
        Assessment::Uncovered => {
            finish(d, owner, p, check, out);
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
    Uncovered,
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

    fn method(&self, commit: Commit) -> bool {
        self.trees.get(&commit).expect("root read").reading.method_present() != Some(false)
    }

    fn ci(&self, commit: Commit) -> bool {
        self.trees.get(&commit).expect("root read").reading.ci_present() == Some(true)
    }

    fn fault(
        &mut self,
        d: &Domain,
        limits: &Limits,
        repo: skein_forge::api::Repository,
        commit: Commit,
    ) -> Option<&Verdict> {
        let tree = self.trees.get_mut(&commit).expect("judge a read tree");
        if match &tree.judged {
            Some(judged) => judged.charter_revision != d.charter_revision,
            None => true,
        } {
            tree.judged = Some(TreeJudgement {
                charter_revision: d.charter_revision,
                fault: tree_fault(d, repo, &tree.reading, limits),
            });
        }
        tree.judged.as_ref()?.fault.as_ref()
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
    if let Some(read) = check.read(env, tree, true) {
        return Assessment::Read { commit: tree, read };
    }
    let method = check.method(tree);
    let ci = check.ci(tree);
    if ci {
        for touch in &mut check.touches {
            if *touch == Touch::Unknown {
                *touch = Touch::Ci;
            }
        }
    }
    let base_method = if !method && could_cover(&check.touches, false, true) && tree != tip {
        if let Some(read) = check.read(env, tip, true) {
            return Assessment::Read { commit: tip, read };
        }
        check.method(tip)
    } else {
        false
    };
    if !could_cover(&check.touches, method, base_method) {
        return Assessment::Uncovered;
    }
    if let Some(read) = check.read(env, tree, false) {
        return Assessment::Read { commit: tree, read };
    }
    if check.fault(d, &env.limits, repo, tree).is_none() {
        return Assessment::Judged(pass(check, method, base_method, ci));
    }
    if let Some(read) = check.read(env, tip, false) {
        return Assessment::Read { commit: tip, read };
    }
    if let Some(fault) = check.fault(d, &env.limits, repo, tip) {
        let words = inherited_words(tip, fault);
        let departing = departing(row, &check.touches, None);
        return Assessment::Judged(Judgement::Fault(CandidateFault { departing, why: policy::Leave::Held, words }));
    }
    search(d, env, row, check, repo)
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

fn pass(check: &Check, method: bool, base_method: bool, ci_present: bool) -> Judgement {
    let mut members = List::with_capacity(u32::try_from(check.touches.len()).expect("bounded members"));
    for (&touch, &sign_off) in check.touches.iter().zip(&check.sign_offs) {
        let check = if covered(touch, method, base_method) {
            let ci = CiEvidence { touched: touch == Touch::Ci, present: ci_present };
            TemperDirCheck::Passed { tree: check.target.tree, ci }
        } else {
            TemperDirCheck::Uncovered
        };
        members.push(TemperDirEvidence { check, sign_off }).expect("one judgement per member");
    }
    Judgement::Pass { members: members.into_boxed() }
}

fn finish(d: &mut Domain, owner: Token, mut p: Pending, mut check: Box<Check>, out: &mut Queue<Request>) {
    check.progress = Progress::Checked(pass(&check, false, false, false));
    p.temper_dir = Some(check);
    decide(d, owner, p, out);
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
