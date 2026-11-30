//! The check of the tree a turn will land (temper/docs/design/domain/forge/temper-dir.md, 4).
use super::{
    GatherRead, Pending, Stage, ask, decide, observe_tip, policy, read_failed, repository, step, wait_for_record,
};
use crate::domain::temper_dir::{FaultAt, covered, fault_words, guards, inherited_words, no_method, tree_fault};
use crate::{Domain, LandingRow, Limits, Request, TemperDirEvidence};
use alloc::boxed::Box;
use skein_forge::api::{Answer, Commit, Error, Read};
use skein_lib::{Env, List, Map, Queue, Token, len_u64};
use temper_protocol_temper_dir::{Reading, Touch, Verdict, touched};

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
}

impl Comparison {
    pub(super) fn new(before: Commit, after: Commit, answer: &Result<Answer, Error>) -> Self {
        let touch = if let Ok(Answer::Compare { before: from, after: to, changed, files, .. }) = answer
            && *from == before
            && *to == after
        {
            touched(files, len_u64(files.len()) == *changed)
        } else {
            Touch::Unknown
        };
        Self { before, after, touch }
    }
}

#[derive(Hash, Debug)]
pub(super) struct Check {
    target: Target,
    touches: Box<[Touch]>,
    progress: Progress,
    trees: Map<Commit, Tree>,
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
    Reading(Commit),
    Tip(Judgement),
    Checked(Judgement),
}

#[derive(Hash, Debug)]
pub(super) enum Judgement {
    Pass { covered: Box<[bool]> },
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
    let Progress::Checked(Judgement::Pass { covered }) = &check.progress else {
        unreachable!("a merge requires a completed pass")
    };
    if *covered.get(usize::from(member)).expect("member coverage") {
        TemperDirEvidence::Passed { tree: check.target.tree }
    } else {
        TemperDirEvidence::Uncovered
    }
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
    let mut touches = List::with_capacity(u32::try_from(row.landing.members.len()).expect("bounded members"));
    for _ in &row.landing.members {
        touches.push(Touch::None).expect("one touch per member");
    }
    let check = Box::new(Check {
        target,
        touches: touches.into_boxed(),
        progress: Progress::Comparing(0),
        trees: Map::with_capacity(env.limits.landing_members.saturating_add(2)),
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
        if !guards(change, d.repository(repo).expect("adopted member repository")) {
            continue;
        }
        let after = p.facts.get(index).expect("member facts").head;
        if no_method(d, member.change, after, before) {
            continue;
        }
        let paths = p.paths.get(index).expect("member paths");
        if let Some(diff) = &paths.comparison
            && diff.before == before
            && diff.after == after
        {
            *check.touches.get_mut(index).expect("member touch") = diff.touch;
        } else {
            check.progress = Progress::Comparing(u16::try_from(index).expect("member position"));
            p.stage = Stage::TemperDir;
            p.temper_dir = Some(check);
            ask(d, env, owner, p, repo, Read::Compare { before, after }, out);
            return;
        }
    }
    if could_cover(&check.touches, true, true) {
        read_tree(d, env, owner, p, row, check, out);
    } else {
        finish(d, owner, p, check, false, false, out);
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
        Assessment::Uncovered { method, base_method } => {
            finish(d, owner, p, check, method, base_method, out);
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
    Uncovered { method: bool, base_method: bool },
    Judged(Judgement),
}

impl Check {
    /// At `root_only`, read the listing just to establish coverage.
    fn read(&mut self, env: &Env<Limits>, commit: Commit, root_only: bool) -> Option<Assessment> {
        if !self.trees.contains_key(&commit) {
            let reading = Reading::new(commit, env.limits.client.answer_bytes);
            let read = reading.next().expect("new reader lists the root");
            self.trees.insert(commit, Tree { reading, judged: None }).expect("bounded prefix reads");
            return Some(Assessment::Read { commit, read });
        }
        let tree = self.trees.get(&commit).expect("tree is kept");
        if root_only || tree.reading.method_present() == Some(false) {
            return None;
        }
        Some(Assessment::Read { commit, read: tree.reading.next()? })
    }

    fn method(&self, commit: Commit) -> bool {
        self.trees.get(&commit).expect("root read").reading.method_present() != Some(false)
    }

    fn fault(&mut self, d: &Domain, repo: skein_forge::api::Repository, commit: Commit) -> Option<&Verdict> {
        let tree = self.trees.get_mut(&commit).expect("judge a read tree");
        if match &tree.judged {
            Some(judged) => judged.charter_revision != d.charter_revision,
            None => true,
        } {
            tree.judged =
                Some(TreeJudgement { charter_revision: d.charter_revision, fault: tree_fault(d, repo, &tree.reading) });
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
        return read;
    }
    let method = check.method(tree);
    let base_method = if !method && could_cover(&check.touches, false, true) && tree != tip {
        if let Some(read) = check.read(env, tip, true) {
            return read;
        }
        check.method(tip)
    } else {
        false
    };
    if !could_cover(&check.touches, method, base_method) {
        return Assessment::Uncovered { method, base_method };
    }
    if let Some(read) = check.read(env, tree, false) {
        return read;
    }
    if check.fault(d, repo, tree).is_none() {
        return Assessment::Judged(pass(&check.touches, method, base_method));
    }
    if let Some(read) = check.read(env, tip, false) {
        return read;
    }
    if let Some(fault) = check.fault(d, repo, tip) {
        let words = inherited_words(tip, fault);
        let departing = departing(row, &check.touches, None);
        return Assessment::Judged(Judgement::Fault(CandidateFault { departing, why: policy::Leave::Held, words }));
    }
    search(d, env, row, check, repo)
}

fn touches_temper(touch: Touch) -> bool {
    match touch {
        Touch::Method | Touch::Temper | Touch::Unknown => true,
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
            return read;
        }
        if check.fault(d, repo, prefix).is_some() {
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
    let fault = check.fault(d, repo, red).expect("red boundary faults");
    let why = policy::Leave::TemperDir { red, green };
    let words = fault_words(FaultAt::Boundary { red, green }, fault, 65_536).expect("bounded fault account");
    let departing = departing(row, &check.touches, Some(suspect.unit));
    Assessment::Judged(Judgement::Fault(CandidateFault { departing, why, words }))
}

fn pass(touches: &[Touch], method: bool, base_method: bool) -> Judgement {
    let mut coverage = List::with_capacity(u32::try_from(touches.len()).expect("bounded members"));
    for touch in touches {
        coverage.push(covered(*touch, method, base_method)).expect("one coverage per member");
    }
    Judgement::Pass { covered: coverage.into_boxed() }
}

fn finish(
    d: &mut Domain,
    owner: Token,
    mut p: Pending,
    mut check: Box<Check>,
    method: bool,
    base_method: bool,
    out: &mut Queue<Request>,
) {
    check.progress = Progress::Checked(pass(&check.touches, method, base_method));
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
