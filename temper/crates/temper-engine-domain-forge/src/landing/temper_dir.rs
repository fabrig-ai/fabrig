//! The check of the tree a turn will land (temper/docs/design/domain/forge/temper-dir.md, 4).
use super::{
    GatherRead, Pending, Stage, ask, decide, observe_tip, policy, read_failed, repository, step, wait_for_record,
};
use crate::domain::temper_dir::{Presence, ci_touch, covered, fault_words, guards, judge_tree, probe_pair};
use crate::{CiEvidence, Domain, LandingRow, Limits, Request, TemperDirEvidence};
use alloc::boxed::Box;
use skein_forge::api::{Answer, Commit, Error, Read};
use skein_lib::{Env, List, Queue, Token, len_u64, usize_of};
use temper_protocol_temper_dir::{Reading, Touch, touched};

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
    progress: Progress,
    base: Option<Presence>,
    head: Option<Presence>,
}

#[derive(Hash, Debug)]
enum Progress {
    Comparing(u16),
    Candidate(Reading),
    Probe { index: u16, base: bool, reading: Reading },
    Tip(Judgement),
    Checked(Judgement),
}

#[derive(Hash, Debug)]
pub(super) enum Judgement {
    Pass { members: Box<[TemperDirEvidence]> },
    Fault(CandidateFault),
}

/// The turn's reason for making these members leave and hold. The durable
/// leave is `Held`; its change's hold retains this account.
#[derive(Hash, Debug)]
pub(super) struct CandidateFault {
    pub(super) covered: Box<[bool]>,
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
    *members.get(usize::from(member)).expect("member coverage")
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
        base: None,
        head: None,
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
        let index_u16 = u16::try_from(index).expect("member position");
        let mut cached = None;
        if let Some((head, base, touch)) = probe_pair(d, member.change, after, before) {
            check.head = Some(head);
            check.base = Some(base);
            cached = touch;
        }
        if before == after {
            check.head = check.base;
        }
        if check.base.is_none() || check.head.is_none() {
            let base = check.base.is_none();
            let commit = if base { before } else { after };
            let Some(reading) = crate::workflows::temper_reading(d, env, repo, commit) else {
                read_failed(d, row, &p, Some(Error::NotInstalled), out);
                return;
            };
            let read = reading.next().expect("new probe lists the root");
            check.progress = Progress::Probe { index: index_u16, base, reading };
            p.stage = Stage::TemperDir;
            p.temper_dir = Some(check);
            ask(d, env, owner, p, repo, read, out);
            return;
        }
        let head = check.head.expect("head probe");
        let base = check.base.expect("base probe");
        if !head.relevant() && !base.relevant() {
            check.head = None;
            continue;
        }
        let paths = p.paths.get(index).expect("member paths");
        let touch = if let Some(diff) = &paths.comparison
            && diff.before == before
            && diff.after == after
        {
            Some(ci_touch(diff.touch, diff.whole, head, base))
        } else {
            cached
        };
        if let Some(touch) = touch {
            *check.touches.get_mut(index).expect("member touch") = touch;
            check.head = None;
        } else {
            check.progress = Progress::Comparing(index_u16);
            p.stage = Stage::TemperDir;
            p.temper_dir = Some(check);
            ask(d, env, owner, p, repo, Read::Compare { before, after }, out);
            return;
        }
    }
    if could_cover(&check.touches, Presence { method: true, ci: true }, true) {
        let repo = repository(row.landing.members.get(usize::from(check.target.member)).expect("target member"));
        let Some(candidate) = crate::workflows::temper_reading(d, env, repo, check.target.tree) else {
            read_failed(d, row, &p, Some(Error::NotInstalled), out);
            return;
        };
        let read = candidate.next().expect("candidate root read");
        check.progress = Progress::Candidate(candidate);
        p.stage = Stage::TemperDir;
        p.temper_dir = Some(check);
        ask(d, env, owner, p, repo, read, out);
    } else {
        finish(d, owner, p, check, uncovered(), out);
    }
}

fn uncovered() -> Presence {
    Presence { method: false, ci: false }
}

fn at_candidate(touch: Touch, candidate: Presence) -> Touch {
    if touch == Touch::Unknown && candidate.ci { Touch::Ci } else { touch }
}

fn could_cover(touches: &[Touch], candidate: Presence, base_method: bool) -> bool {
    for touch in touches {
        if covered(at_candidate(*touch, candidate), candidate.method, base_method) {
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
        Progress::Probe { index, base, reading } => {
            if reading.take(answer).is_ok()
                && let Some(presence) = Presence::read(reading)
            {
                if *base {
                    check.base = Some(presence);
                } else {
                    check.head = Some(presence);
                }
                check.progress = Progress::Comparing(*index);
                compare(d, env, owner, p, row, check, out);
            } else {
                read_failed(d, row, &p, answer.as_ref().err().copied(), out);
            }
        }
        Progress::Candidate(reading) => {
            if reading.take(answer).is_err() {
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
    let Progress::Candidate(reading) = &check.progress else { unreachable!("reading the candidate") };
    let candidate =
        Presence { method: reading.method_present() != Some(false), ci: reading.ci_present() == Some(true) };
    let base = check.base.expect("candidate follows base probe");
    if !could_cover(&check.touches, candidate, base.method) {
        finish(d, owner, p, check, candidate, out);
        return;
    }
    if candidate.relevant()
        && let Some(read) = reading.next()
    {
        p.temper_dir = Some(check);
        ask(d, env, owner, p, repo, read, out);
        return;
    }
    let words = if candidate.relevant() {
        let verdict = judge_tree(d, repo, reading, &env.limits);
        if verdict.faults.is_empty() {
            None
        } else {
            Some(
                fault_words(check.target.tree, &verdict, usize_of(jig_domain_tasks::HOLD_ACCOUNT_BYTES))
                    .expect("task hold fits the check's heading and count"),
            )
        }
    } else {
        None
    };
    let judgement = judgement(&check, candidate, words);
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

fn judgement(check: &Check, candidate: Presence, words: Option<Box<[u8]>>) -> Judgement {
    let base = check.base.unwrap_or(uncovered());
    let capacity = u32::try_from(check.touches.len()).expect("bounded members");
    let mut members = List::with_capacity(capacity);
    let mut coverage = List::with_capacity(capacity);
    for touch in &check.touches {
        let touch = at_candidate(*touch, candidate);
        let covers = covered(touch, candidate.method, base.method);
        if words.is_some() {
            coverage.push(covers).expect("one coverage per member");
        } else {
            let evidence = if covers {
                let ci = CiEvidence { touched: touch == Touch::Ci, present: candidate.ci };
                TemperDirEvidence::Passed { tree: check.target.tree, ci }
            } else {
                TemperDirEvidence::Uncovered
            };
            members.push(evidence).expect("one coverage per member");
        }
    }
    match words {
        Some(words) => Judgement::Fault(CandidateFault { covered: coverage.into_boxed(), words }),
        None => Judgement::Pass { members: members.into_boxed() },
    }
}

fn finish(
    d: &mut Domain,
    owner: Token,
    mut p: Pending,
    mut check: Box<Check>,
    candidate: Presence,
    out: &mut Queue<Request>,
) {
    check.progress = Progress::Checked(judgement(&check, candidate, None));
    p.temper_dir = Some(check);
    decide(d, owner, p, out);
}

pub(super) fn take_fault(p: &mut Pending) -> CandidateFault {
    let check = p.temper_dir.take().expect("faulted check");
    let Progress::Checked(Judgement::Fault(fault)) = check.progress else { unreachable!("only a fault holds members") };
    fault
}

pub(super) fn hold_members(
    d: &mut Domain,
    env: &Env<Limits>,
    row: &LandingRow,
    fault: CandidateFault,
    out: &mut Queue<Request>,
) {
    for (member, covers) in row.landing.members.iter().zip(fault.covered) {
        if covers && member.left == Some(policy::Leave::Held) {
            crate::domain::hold_candidate_member(d, env, member.change, &fault.words, out);
        }
    }
}
