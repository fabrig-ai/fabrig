//! The turn's `.temper/` check across the connector and a fake forge.
#![expect(
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "ordinary Rust world and assertions"
)]
use super::*;
use crate::history;
use crate::tests::check_temper_dir::{LONG_LINE_FAULT, LONG_WAY, edited_long_way, ways_with_long_lines};
use crate::tests::temper_revision::{GOOD, PROJECT, World, file};
use skein_fake_forge_domain::{api as raw, commit_bytes, commit_count};
use skein_forge::api::{self, Answer, Commit, Error, Op, Read, Write};
use temper_engine_domain_forge_change as change;

#[path = "../landing_checks.rs"]
mod landing_checks;

const TASK: u64 = 61;
const FIRST: u64 = fixtures::CHANGE;
const SECOND: u64 = 52;
const THIRD: u64 = 53;
const MAIN: &[u8] = b"main";
// The held landing requirement (change/gates.md, 2).
const LANDING_REQUIREMENT: u16 = 5;
const STACK: &[u8] = b"temper/1/l61";
const LOWER: &[u8] = b"temper/1/l61-1";
const METHOD: &[u8] = b".temper/ways/x.toml";
const BAD: &[u8] = b"format = 99\n";

struct Turn {
    d: Domain,
    clock: Env<Limits>,
    forge: World,
    reads: Vec<Read>,
    base: Commit,
    head: Commit,
    candidate: Commit,
}

impl Turn {
    fn new(single: bool, covered: bool, fault: bool) -> Self {
        Self::with_method(single, covered, fault, &[])
    }

    fn with_method(single: bool, covered: bool, fault: bool, files: &[raw::File]) -> Self {
        let path = if covered { METHOD } else { b"src/first" };
        Self::with_path(single, path, fault, files)
    }

    fn with_path(single: bool, path: &[u8], fault: bool, files: &[raw::File]) -> Self {
        let landing = skein_lib::bytes::concat(&[standing::UNMATCHED_RULE, b"[landing]\nby = 'turn'\n"]);
        Self::with_home(single, path, fault, files, &landing, false)
    }

    fn with_home(single: bool, path: &[u8], fault: bool, files: &[raw::File], landing: &[u8], in_tree: bool) -> Self {
        let base_files =
            if in_tree { vec![file(temper_protocol_temper_dir::LANDING_TOML, landing)] } else { Vec::new() };
        let mut forge = World::new(33, base_files);
        let base = forge.tip();
        fork(&mut forge, MAIN, base);
        fork(&mut forge, b"temper/51", base);
        let mut head = forge.push(b"temper/51", path, GOOD);
        for file in files {
            head = forge.push(b"temper/51", &file.path, &file.content);
        }
        let first = open(&mut forge, b"temper/51");
        let mut d = landing_fixture();
        standing::keep_home_at(&mut d, PROJECT, base, landing);
        install_change(&mut d, FIRST, b"temper/51", first, head);
        let mut row = merge_landing_row(single);
        row.landing.members[0].head = Some(head);
        row.landing.members[0].base = Some(base);
        row.landing.members[0].pull = Some(first);
        let candidate = if single {
            row.landing.members[0].candidate = Some(head);
            head
        } else {
            fork(&mut forge, LOWER, head);
            let prefix = forge.push(LOWER, path, GOOD);
            row.landing.members[0].branch = LOWER.into();
            row.landing.members[0].candidate = Some(prefix);
            fork(&mut forge, b"temper/52", base);
            let upper_head = forge.push(b"temper/52", b"src/other", b"other\n");
            let second = open(&mut forge, b"temper/52");
            install_change(&mut d, SECOND, b"temper/52", second, upper_head);
            fork(&mut forge, STACK, prefix);
            let mut tree = forge.push(STACK, b"src/other", b"other\n");
            if fault {
                tree = forge.push(STACK, METHOD, BAD);
                for n in 0_u16..17 {
                    tree = forge.push(STACK, format!(".temper/ways/y{n:02}.toml").as_bytes(), BAD);
                }
            }
            let round = open(&mut forge, STACK);
            let upper = policy::Member {
                unit: 1,
                change: SECOND,
                head: Some(upper_head),
                pull: Some(second),
                branch: STACK.into(),
                candidate: Some(tree),
                ..row.landing.members[0].clone()
            };
            row.landing.members = Box::new([row.landing.members[0].clone(), upper]);
            row.landing.round.pull = Some(round);
            tree
        };
        outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
        outputs(&mut d, Event::CatchUp);
        fixtures::repository_heard(&mut d, &env(), REPO);
        outputs(&mut d, Event::Landing { row });
        Self { d, clock: env(), forge, reads: Vec::new(), base, head, candidate }
    }

    fn blame(base_faults: bool, units: &[Unit]) -> Self {
        Self::blame_with(base_faults, units, Vec::new())
    }

    fn blame_with(base_faults: bool, units: &[Unit], mut files: Vec<raw::File>) -> Self {
        files.push(file(METHOD, if base_faults { BAD } else { GOOD }));
        let mut forge = World::new(33, files);
        let base = forge.tip();
        fork(&mut forge, MAIN, base);
        let mut clock = env();
        clock.limits.landing_members = 3;
        let mut d = landing_fixture_with(domain_with_limits(&clock.limits));
        let mut row = merge_landing_row(false);
        row.landing.preparation = 1;
        let template = row.landing.members[0].clone();
        let mut members = Vec::new();
        let mut candidate = base;
        for (index, unit) in units.iter().enumerate() {
            let change = FIRST.checked_add(u64::try_from(index).unwrap()).unwrap();
            let own = format!("temper/{change}");
            let prefix = if index.checked_add(1).unwrap() == units.len() {
                STACK.to_vec()
            } else {
                format!("temper/1/l61-{}", index.checked_add(1).unwrap()).into_bytes()
            };
            let (path, bytes) = match unit {
                Unit::Unchanged => (format!("src/member{index}").into_bytes(), GOOD.to_vec()),
                Unit::Changed | Unit::Fault => (format!(".temper/ways/member{index}.toml").into_bytes(), GOOD.to_vec()),
                Unit::WritesLongWay => (LONG_WAY.to_vec(), edited_long_way()),
            };
            fork(&mut forge, own.as_bytes(), base);
            let head = forge.push(own.as_bytes(), &path, &bytes);
            let pull = open(&mut forge, own.as_bytes());
            install_change(&mut d, change, own.as_bytes(), pull, head);
            fork(&mut forge, &prefix, candidate);
            candidate = forge.push(&prefix, &path, &bytes);
            if let Unit::Fault = unit {
                candidate = forge.push(&prefix, METHOD, BAD);
            }
            members.push(policy::Member {
                unit: u16::try_from(index).unwrap(),
                branch: prefix.into(),
                change,
                head: Some(head),
                base: Some(base),
                candidate: Some(candidate),
                pull: Some(pull),
                ..template.clone()
            });
        }
        let head = members[0].head.unwrap();
        row.landing.members = members.into_boxed_slice();
        row.landing.round.pull = Some(open(&mut forge, STACK));
        outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
        outputs(&mut d, Event::CatchUp);
        fixtures::connect(&mut d);
        fixtures::repository_heard(&mut d, &clock, REPO);
        for member in &row.landing.members {
            let resource = crate::tiers::name(REPO, &member.branch);
            outputs(&mut d, Event::Hold { entry: 0, task: TASK, resource, from: None });
        }
        let mut turn = Self { d, clock, forge, reads: Vec::new(), base, head, candidate };
        turn.event(Event::Landing { row });
        turn
    }

    fn roots(&self) -> Vec<Commit> {
        self.file_heads(b".temper")
    }

    fn file_heads(&self, path: &[u8]) -> Vec<Commit> {
        let mut heads = Vec::new();
        for read in &self.reads {
            if let Read::File { head, path: found, .. } = read
                && found.as_ref() == path
            {
                heads.push(*head);
            }
        }
        heads
    }

    fn probed(&self) -> Vec<Commit> {
        let mut roots = vec![self.head, self.base];
        for member in self.d.landing(TASK).unwrap().landing.members.iter().skip(1) {
            roots.push(member.head.unwrap());
        }
        roots
    }

    fn prefix(&self, member: usize) -> Commit {
        self.d.landing(TASK).unwrap().landing.members[member].candidate.unwrap()
    }

    fn event(&mut self, event: Event) -> Box<[Request]> {
        let mut out = Queue::uncapped();
        step(&mut self.d, &self.clock, event, &mut out);
        collected(out)
    }

    fn repair(&mut self, change: u64, red: Commit, green: Commit) {
        let head = self.d.change(change).unwrap().change.last_head.unwrap();
        let why = change::Repair::TemperDir { head };
        let row = self.d.change(change).unwrap();
        assert_eq!(row.change.state, change::State::Repairing { requested: false, why: why.clone() });
        assert_eq!(row.change.repairs, 0, "only the change's own step takes the repair");
        let Event::StepChange { heard, .. } = fixtures::change_step() else { panic!("change step") };
        let requests = self.event(Event::StepChange {
            merge_job: false,
            task: change,
            entry: 90,
            heard,
            gates: Box::new([]),
            queue_repair_active: false,
            pending: Box::new([]),
            kept: false,
        });
        let requests = self.drain(requests, ReadFault::None);
        assert!(
            requests.iter().any(|r| matches!(r, Request::ChangeDecision {
            task, decision: change::Decision::Delegate(change::Delegate::Repair(reason)), ..
        } if *task == change && *reason == why)),
            "{requests:?}"
        );
        let row = self.d.change(change).unwrap();
        assert_eq!(row.change.repairs, 1);
        let words = change_words::repair_words(row, &why, None, &[], 4096).unwrap();
        assert!(
            words.starts_with(
                &[
                    b"temper's check of .temper/ at ",
                    commit_text(&red).as_ref(),
                    b", above ",
                    commit_text(&green).as_ref(),
                    b":\n.temper/ways/x.toml:1: "
                ]
                .concat()
            )
        );
    }

    fn advance(&mut self, entry: u64) -> Vec<Request> {
        let second = Duration::from_secs(1);
        self.clock.now = self.clock.now.saturating_add(second);
        self.clock.wall = advanced_wall(self.clock.wall, second);
        let mut out = Queue::uncapped();
        fire(&mut self.d, &self.clock, &mut out);
        let mut requests = self.drain(collected(out), ReadFault::None);
        if !requests.iter().any(|r| matches!(r, Request::LandingDecision { .. })) {
            requests.extend(self.step(entry, ReadFault::None));
        }
        requests
    }

    fn after_cleanup(&mut self) -> u64 {
        let mut decisions = Vec::new();
        for entry in 92..120 {
            for request in self.advance(entry) {
                if let Request::LandingDecision { decision, entry, .. } = request {
                    decisions.push(decision);
                    if let Some(entry) = entry {
                        let requests = self.event(Event::Committed { entry });
                        self.drain(requests, ReadFault::None);
                    }
                }
            }
            if self.d.landing(TASK).unwrap().landing.round.ending.is_none() {
                return entry.checked_add(1).unwrap();
            }
        }
        panic!("round never cleaned up: {decisions:?}");
    }

    fn land_next_round(&mut self) {
        let next = self.after_cleanup();
        self.candidate = self.prefix(0);
        let mut decisions = Vec::new();
        for number in next..next.checked_add(16).unwrap() {
            for request in self.advance(number) {
                if let Request::LandingDecision { decision, entry, .. } = request {
                    decisions.push(decision);
                    if let Some(entry) = entry {
                        if let policy::Decision::Merge { .. } = decision {
                            self.merge(entry);
                            assert_eq!(self.d.landing(TASK).unwrap().landing.preparation, 2);
                            return;
                        }
                        let requests = self.event(Event::Committed { entry });
                        self.drain(requests, ReadFault::None);
                    }
                }
            }
        }
        panic!("the survivor never landed: {decisions:?}");
    }

    fn step(&mut self, entry: u64, fault: ReadFault) -> Vec<Request> {
        let requests = self.event(Event::StepLanding {
            task: TASK,
            entry,
            heard: preparing_heard(Some(policy::Preparation::Idle)),
        });
        self.drain(requests, fault)
    }

    fn drain(&mut self, initial: Box<[Request]>, read_fault: ReadFault) -> Vec<Request> {
        let mut all = Vec::new();
        let mut queue = alloc::collections::VecDeque::from(initial.into_vec());
        let mut checked = false;
        for _ in 0_u16..240 {
            if queue.is_empty() {
                let mut out = Queue::uncapped();
                resume(&mut self.d, &self.clock, &mut out);
                queue.extend(collected(out).into_vec());
                if queue.is_empty() {
                    return all;
                }
            }
            let request = queue.pop_front().unwrap();
            if let Request::Call { call, op, repository } = request {
                assert_eq!(repository, REPO);
                let answer = match op {
                    Op::Read(read) => {
                        checked |= matches!(&read, Read::File { head, path, .. } if *head == self.candidate && path.as_ref() == METHOD);
                        self.reads.push(read.clone());
                        match read_fault {
                            ReadFault::File if matches!(&read, Read::File { path, .. } if path.as_ref() == METHOD) => {
                                Err(Error::Forbidden)
                            }
                            ReadFault::MoveTip
                                if checked
                                    && matches!(&read, Read::Branch { branch } if branch.as_ref() == MAIN)
                                    && self.forge.branch_tip(MAIN) == self.base =>
                            {
                                self.forge.push(MAIN, b"src/moved", b"moved\n");
                                self.read(&read)
                            }
                            ReadFault::RemoveSettings { at } if matches!(&read, Read::File { head, path, .. } if *head == at && path.as_ref() == b".temper") =>
                            {
                                self.d.give_deployment_charters(DeploymentCharters {
                                    reviewer: None,
                                    offered: Box::new([]),
                                    limit: 32,
                                });
                                self.read(&read)
                            }
                            ReadFault::SignOffTurnsOn
                                if matches!(&read, Read::File { head, path, .. } if *head == self.head && path.as_ref() == b".temper")
                                    && !self.d.temper_dir_sign_off_in_force(PROJECT) =>
                            {
                                check_temper_dir::take_landing_file(
                                    &mut self.d,
                                    [22; 32],
                                    check_temper_dir::SIGN_OFF_ON,
                                );
                                self.read(&read)
                            }
                            ReadFault::None
                            | ReadFault::File
                            | ReadFault::MoveTip
                            | ReadFault::SignOffTurnsOn
                            | ReadFault::RemoveSettings { .. } => self.read(&read),
                        }
                    }
                    Op::Write(Write::Merge { number, head, how: api::MergeHow::FastForwardOnly }) => {
                        let answer = self.forge.call(raw::Op::Write(raw::Write::Merge {
                            number,
                            head: commit_count(&head).unwrap(),
                            how: raw::MergeHow::FastForwardOnly,
                        }));
                        assert!(matches!(answer, Ok(raw::Answer::Merged { .. })), "{answer:?}");
                        Ok(Answer::Done)
                    }
                    Op::Write(Write::Close { number }) => {
                        assert_eq!(
                            self.forge.call(raw::Op::Write(raw::Write::Close { number })),
                            Ok(raw::Answer::Done)
                        );
                        Ok(Answer::Done)
                    }
                    Op::Write(Write::DeleteBranch { branch }) => {
                        assert_eq!(
                            self.forge.call(raw::Op::Write(raw::Write::DeleteBranch { branch })),
                            Ok(raw::Answer::Done)
                        );
                        Ok(Answer::Done)
                    }
                    Op::Write(Write::OpenPull { title, body, head, base }) => {
                        let raw::Answer::Created(number) = self
                            .forge
                            .call(raw::Op::Write(raw::Write::OpenPull { title, body, head, base, opens_empty: false }))
                            .unwrap()
                        else {
                            panic!("pull was not opened")
                        };
                        Ok(Answer::Created(number))
                    }
                    Op::Write(write) => panic!("unexpected write: {write:?}"),
                };
                queue.extend(collected(fixtures::answer_at(&mut self.d, &self.clock, call, answer)).into_vec());
            } else {
                all.push(request);
            }
        }
        panic!("landing's reads did not settle: {:?}", self.reads);
    }

    fn read(&mut self, read: &Read) -> Result<Answer, Error> {
        if let Read::Checks { .. } = read {
            return Ok(fixtures::checks(api::Check::Passed));
        }
        if let Read::Pull { number, .. } | Read::Reviews { number, .. } = read {
            let raw::Answer::Pull(pull) = self.forge.call(raw::Op::Read(raw::Read::Pull { number: *number })).unwrap()
            else {
                panic!("not a pull")
            };
            if matches!(read, Read::Reviews { .. }) {
                assert!(pull.reviews.is_empty(), "review mapping is exercised at the merge judge");
                return Ok(Answer::Reviews { reviews: Box::new([]), more: false, cut: false });
            }
            Ok(Self::pull(pull))
        } else if let Read::PullFor { head, base } = read {
            match self.forge.call(raw::Op::Read(raw::Read::PullFor { head: head.clone(), base: base.clone() })) {
                Ok(raw::Answer::Pull(pull)) => Ok(Self::pull(pull)),
                Err(raw::Error::Missing(_)) => Err(Error::Missing),
                other => panic!("pull for branch: {other:?}"),
            }
        } else if let Read::Commits { before, after, .. } = read {
            let raw::Answer::Commits { commits } = self
                .forge
                .call(raw::Op::Read(raw::Read::Commits {
                    before: commit_count(before).unwrap(),
                    after: commit_count(after).unwrap(),
                }))
                .unwrap()
            else {
                panic!("not a commit range")
            };
            Ok(Answer::Commits {
                commits: commits
                    .into_vec()
                    .into_iter()
                    .map(|c| api::CommitMessage {
                        time: 0,
                        id: commit_bytes(c.id),
                        parents: c.parents.into_vec().into_iter().map(commit_bytes).collect(),
                        message: c.message,
                    })
                    .collect(),
                more: false,
            })
        } else {
            self.forge.answer_for(REPO, read)
        }
    }

    fn pull(pull: raw::Pull) -> Answer {
        Answer::Pull(api::Pull {
            reviewers: pull.reviewers,
            number: pull.number,
            state: match pull.state {
                raw::State::Open => api::State::Open,
                raw::State::Closed => api::State::Closed,
            },
            head: pull.head,
            base: pull.base,
            commit: commit_bytes(pull.commit),
            base_commit: pull.base_commit.map(commit_bytes),
            merge_base: pull.merge_base.map(commit_bytes),
            merged: pull.merged.map(commit_bytes),
            mergeable: pull.mergeable,
            ci: api::Ci::None,
            queued: None,
            dequeued: None,
            size: None,
        })
    }

    fn merge(&mut self, entry: u64) {
        let requests = self.event(Event::Committed { entry });
        self.drain(requests, ReadFault::None);
        assert_eq!(self.forge.branch_tip(MAIN), self.candidate);
    }
}

#[derive(Clone, Copy)]
enum Unit {
    Unchanged,
    Changed,
    Fault,
    WritesLongWay,
}

#[derive(Clone, Copy)]
enum ReadFault {
    None,
    File,
    MoveTip,
    SignOffTurnsOn,
    RemoveSettings { at: Commit },
}

fn fork(forge: &mut World, branch: &[u8], commit: Commit) {
    forge
        .call(raw::Op::Write(raw::Write::CreateBranch {
            branch: branch.into(),
            commit: commit_count(&commit).unwrap(),
        }))
        .unwrap();
}

fn open(forge: &mut World, branch: &[u8]) -> u64 {
    let raw::Answer::Created(number) = forge
        .call(raw::Op::Write(raw::Write::OpenPull {
            title: b"a change".as_slice().into(),
            body: Box::new([]),
            head: branch.into(),
            base: MAIN.into(),
            opens_empty: false,
        }))
        .unwrap()
    else {
        panic!("pull did not open")
    };
    number
}

fn install_change(d: &mut Domain, task: u64, branch: &[u8], pull: u64, head: Commit) {
    let mut row = fixtures::opening_row();
    row.task = task;
    row.change.task = task;
    row.branch = branch.into();
    row.pull = Some(pull);
    row.change.way = change::Way::Turn;
    row.change.state = change::State::Ready { head, ready_since: env().wall };
    row.change.last_head = Some(head);
    d.changes.insert(task, row).unwrap();
}

fn evidence(requests: &[Request], id: u64) -> &[LandingEvidence] {
    for request in requests {
        if let Request::LandingDecision {
            decision: policy::Decision::Merge { .. },
            entry: Some(entry),
            evidence: Some(evidence),
            ..
        } = request
            && *entry == id
        {
            return evidence;
        }
    }
    panic!("no merge evidence for {id}: {requests:?}");
}

#[test]
fn the_turn_checks_the_stack_tree_not_the_members_own_head() {
    let mut turn = Turn::new(false, true, false);
    let requests = turn.step(91, ReadFault::None);
    let evidence = evidence(&requests, 91);
    assert!(turn.reads.contains(&Read::Tree { object: turn.head, page: 1 }));
    assert!(turn.reads.contains(&Read::Tree { object: turn.base, page: 1 }));
    assert!(turn.reads.contains(&Read::Tree { object: turn.candidate, page: 1 }));
    assert_ne!(evidence[0].facts.head, Some(turn.candidate));
    assert_eq!(
        evidence[0].facts.temper_dir.check,
        TemperDirCheck::Passed { tree: turn.candidate, ci: CiEvidence::default() }
    );
    assert_eq!(evidence[1].facts.temper_dir.check, TemperDirCheck::Uncovered);
    assert!(
        turn.reads
            .iter()
            .any(|r| matches!(r, Read::File { head, path, .. } if *head == turn.candidate && path.as_ref() == METHOD))
    );
    assert!(
        !turn
            .reads
            .iter()
            .any(|r| matches!(r, Read::File { head, path, .. } if *head == turn.head && path.as_ref() != b".temper"))
    );
    turn.merge(91);
}

fn owner_at(head: Commit) -> Reviewer {
    Reviewer {
        person: 8,
        role: jig_domain_people::Role::Owner.number(),
        head,
        verdict: api::Verdict::Approve,
        at: env().wall,
    }
}

#[test]
fn the_turns_owner_sign_off_judges_each_covered_prefix() {
    let mut turn = Turn::new(false, true, false);
    let requests = turn.step(91, ReadFault::None);
    let members = evidence(&requests, 91);
    let prefix = members[0].facts.head.unwrap();
    let owner = owner_at(turn.head);
    let judge = |evidence: &ChangeEvidence, reviewers: &[Reviewer]| {
        turn.d.judge_landing(PROJECT, LANDING_REQUIREMENT, 0, TASK, evidence.head.unwrap(), evidence, (reviewers, None))
    };
    assert_eq!(judge(&members[1].facts, &[]), Some(JudgeVerdict::Met));
    assert_eq!(judge(&members[0].facts, &[]), Some(JudgeVerdict::Wait));
    assert_eq!(
        judge(&members[0].facts, &[Reviewer { role: jig_domain_people::Role::Member.number(), ..owner }]),
        Some(JudgeVerdict::Wait)
    );
    assert_eq!(judge(&members[0].facts, &[owner]), Some(JudgeVerdict::Met));
    for stale in [
        ChangeEvidence {
            temper_dir: TemperDirEvidence {
                check: TemperDirCheck::Passed { tree: prefix, ci: CiEvidence::default() },
                ..members[0].facts.temper_dir
            },
            ..members[0].facts.clone()
        },
        ChangeEvidence { base_tip: turn.head, ..members[0].facts.clone() },
    ] {
        assert_eq!(judge(&stale, &[owner]), Some(JudgeVerdict::Wait));
    }
}

#[test]
fn the_turn_counts_a_temper_sign_off_at_the_members_head() {
    let mut turn = Turn::new(false, true, false);
    let signed = SignOff { person: 8, head: turn.head, at: env().wall };
    turn.d.changes.get_mut(&FIRST).unwrap().owner_signed = Some(signed);
    let requests = turn.step(91, ReadFault::None);
    let members = evidence(&requests, 91);
    let facts = &members[0].facts;
    let prefix = facts.head.unwrap();
    assert_ne!(prefix, signed.head);
    for (eligible, verdict, kept) in
        [(Some(signed), JudgeVerdict::Met, [signed].as_slice()), (None, JudgeVerdict::Wait, [].as_slice())]
    {
        let reviews: (&[Reviewer], _) = (&[], eligible);
        assert_eq!(turn.d.judge_landing(PROJECT, LANDING_REQUIREMENT, 0, TASK, prefix, facts, reviews), Some(verdict));
        assert_eq!(turn.d.landing_sign_offs(TASK, prefix, facts, reviews).as_ref(), kept);
    }
}

#[test]
fn the_turn_requires_sign_off_without_judging_a_hooks_only_tree() {
    const ENTRY: u64 = 91;
    let mut turn = Turn::with_path(false, b".temper/hooks/deliver", false, &[]);
    let requests = turn.step(ENTRY, ReadFault::None);
    let members = evidence(&requests, ENTRY);
    let judge = |member: &LandingEvidence, reviewers: &[Reviewer]| {
        let facts = &member.facts;
        turn.d.judge_landing(PROJECT, LANDING_REQUIREMENT, 0, TASK, facts.head.unwrap(), facts, (reviewers, None))
    };
    assert!(turn.reads.contains(&Read::Tree { object: turn.head, page: 1 }));
    assert!(!turn.reads.iter().any(|read| matches!(read, Read::File { path, .. } if path.starts_with(b".temper/"))));
    assert_eq!(members[0].facts.temper_dir.check, TemperDirCheck::Uncovered);
    assert_eq!(judge(&members[0], &[]), Some(JudgeVerdict::Wait));
    assert_eq!(judge(&members[1], &[]), Some(JudgeVerdict::Met));
    assert_eq!(judge(&members[0], &[owner_at(turn.head)]), Some(JudgeVerdict::Met));
}

#[test]
fn the_turn_rechecks_coverage_when_sign_off_turns_on_during_a_gather() {
    const ENTRY: u64 = 91;
    let mut turn = Turn::with_path(false, b".temper/hooks/deliver", false, &[]);
    check_temper_dir::take_landing_file(&mut turn.d, [21; 32], check_temper_dir::SIGN_OFF_OFF);
    let requests = turn.step(ENTRY, ReadFault::SignOffTurnsOn);
    let facts = &evidence(&requests, ENTRY)[0].facts;
    assert_eq!(
        turn.d.judge_landing(PROJECT, LANDING_REQUIREMENT, 0, TASK, facts.head.unwrap(), facts, (&[], None)),
        Some(JudgeVerdict::Wait),
    );
    assert_eq!(turn.forge.branch_tip(MAIN), turn.base);
}

#[test]
fn a_turn_releases_a_members_ask_when_the_home_turns_sign_off_off() {
    const ENTRY: u64 = 91;
    let mut turn = Turn::with_path(false, b".temper/hooks/deliver", false, &[]);
    check_temper_dir::take_landing_file(&mut turn.d, [21; 32], check_temper_dir::SIGN_OFF_ON);
    let ask = OwnerAsk { task: 71, revision: 1, head: turn.head, since: Wall::from_nanos(1) };
    turn.event(Event::OwnerAskLinked { change: FIRST, ask });
    assert_eq!(turn.d.change(FIRST).unwrap().owner_ask, Some(ask));
    check_temper_dir::take_landing_file(&mut turn.d, [22; 32], check_temper_dir::SIGN_OFF_OFF);
    let requests = turn.step(ENTRY, ReadFault::None);
    assert!(requests.contains(&Request::WithdrawOwnerAsk {
        change: FIRST,
        task: ask.task,
        reason: b"the sign-off in force no longer covers its change".as_slice().into(),
    }));
    assert!(turn.d.change(FIRST).unwrap().owner_ask.is_none());
    let facts = &evidence(&requests, ENTRY)[0].facts;
    assert_eq!(
        turn.d.judge_landing(PROJECT, LANDING_REQUIREMENT, 0, TASK, facts.head.unwrap(), facts, (&[], None)),
        Some(JudgeVerdict::Met),
    );
    turn.merge(ENTRY);
}

#[test]
fn a_turn_lands_hooks_and_method_unasked_with_sign_off_off() {
    const ENTRY: u64 = 91;
    for mode in check_temper_dir::FORGE_MODES {
        for path in [METHOD, b".temper/hooks/deliver"] {
            let mut turn = Turn::with_path(false, path, false, &[]);
            check_temper_dir::on_forge(&mut turn.d, mode);
            check_temper_dir::turn_off_sign_off(&mut turn.d);
            let requests = turn.step(ENTRY, ReadFault::None);
            let facts = &evidence(&requests, ENTRY)[0].facts;
            assert_eq!(
                turn.d.judge_landing(PROJECT, LANDING_REQUIREMENT, 0, TASK, facts.head.unwrap(), facts, (&[], None)),
                Some(JudgeVerdict::Met),
            );
            assert!(!requests.iter().any(|request| matches!(request, Request::OwnerApproval { .. })));
            assert!(!requests.iter().any(|request| matches!(request, Request::RuleApproval { .. })));
            turn.merge(ENTRY);
        }
    }
}

#[test]
fn the_turn_requires_an_owner_for_ci_even_with_sign_off_off() {
    const CI: &[u8] = b".temper/ci.toml";
    let mut turn = Turn::with_method(false, false, false, &[file(CI, b"format = 1\n")]);
    check_temper_dir::turn_off_sign_off(&mut turn.d);
    let requests = turn.step(91, ReadFault::None);
    let members = evidence(&requests, 91);
    assert_eq!(
        members[0].facts.temper_dir.check,
        TemperDirCheck::Passed { tree: turn.candidate, ci: CiEvidence { touched: true, present: true } }
    );
    assert_eq!(members[1].facts.temper_dir.check, TemperDirCheck::Uncovered);
    assert!(turn.reads.iter().any(|read| matches!(read, Read::File { head, path, .. }
        if *head == turn.candidate && path.as_ref() == CI)));
    let owner = Reviewer {
        person: 8,
        role: jig_domain_people::Role::Owner.number(),
        head: turn.head,
        verdict: api::Verdict::Approve,
        at: env().wall,
    };
    let facts = &members[0].facts;
    let judge =
        |reviewers: &[Reviewer]| turn.d.judge_landing(5, 5, 0, TASK, facts.head.unwrap(), facts, (reviewers, None));
    assert_eq!(judge(&[]), Some(JudgeVerdict::Wait));
    assert_eq!(
        judge(&[Reviewer { role: jig_domain_people::Role::Member.number(), ..owner }]),
        Some(JudgeVerdict::Wait)
    );
    assert_eq!(judge(&[owner]), Some(JudgeVerdict::Met));
    turn.merge(91);
}

#[test]
fn a_missing_ci_workflow_repairs_the_covered_change_at_the_candidate() {
    use crate::tests::ci_checks::GATE_A;
    use temper_protocol_temper_dir::CI_TOML;

    let mut turn = Turn::with_method(
        false,
        false,
        false,
        &[
            file(CI_TOML, GATE_A.as_bytes()),
            file(b".forgejo/workflows/other.yml", b""),
            file(b".github/workflows/alpha.yml", b""),
        ],
    );
    let requests = turn.step(91, ReadFault::None);
    let why = policy::Leave::TemperDir { red: turn.candidate, green: turn.base };
    assert!(requests.iter().any(|r| matches!(
        r,
        Request::LandingDecision { decision: policy::Decision::Leave { member: 0, why: actual }, .. } if *actual == why
    )));
    let repaired = turn.d.change(FIRST).expect("covered change");
    assert!(matches!(repaired.change.state, change::State::Repairing { requested: false, .. }));
    let words = repaired.temper_dir_fault.as_deref().expect("repair account");
    assert!(
        words.ends_with(
            b"\n.temper/ci.toml:1: `workflow` names `alpha.yml`, and .forgejo/workflows/alpha.yml is missing"
        )
    );
    let workflow_reads: Vec<_> = turn
        .reads
        .iter()
        .filter_map(|read| {
            if let Read::File { head, path, .. } = read
                && path.ends_with(b"/workflows")
            {
                Some((*head, path.as_ref()))
            } else {
                None
            }
        })
        .collect();
    assert_eq!(workflow_reads, [(turn.candidate, b".forgejo/workflows".as_slice())]);
    assert!(turn.d.landing(TASK).unwrap().landing.members[1].left.is_none());
    assert_eq!(turn.forge.branch_tip(MAIN), turn.base);
}

#[test]
fn a_green_prefix_gets_its_own_judgement() {
    let mut turn = Turn::new(false, true, true);
    let round = open(&mut turn.forge, LOWER);
    let mut row = turn.d.landing(TASK).unwrap().clone();
    row.landing.round.search = Some(policy::Search { tests: policy::SearchTests::Whole, green: 1, red: 2 });
    row.landing.round.pull = Some(round);
    restore_landing(&mut turn.d, row);
    let green = turn.forge.branch_tip(LOWER);
    let requests = turn.step(91, ReadFault::None);
    let members = evidence(&requests, 91);
    assert_eq!(members.len(), 1);
    assert_eq!(members[0].facts.temper_dir.check, TemperDirCheck::Passed { tree: green, ci: CiEvidence::default() });
    assert!(
        turn.reads
            .iter()
            .any(|r| matches!(r, Read::File { head, path, .. } if *head == green && path.as_ref() == METHOD))
    );
    assert!(
        !turn.reads.iter().any(
            |r| matches!(r, Read::File { head, path, .. } if *head == turn.candidate && path.as_ref() != b".temper")
        )
    );
    turn.candidate = green;
    turn.merge(91);
}

#[test]
fn a_direct_turn_checks_the_method_before_requesting_the_push() {
    let mut turn = Turn::blame(false, &[Unit::Unchanged, Unit::Fault]);
    let mut row = erase_landing(&mut turn.d, TASK);
    row.direct = true;
    row.landing.round.pull = None;
    restore_landing(&mut turn.d, row);
    let requests = turn.step(91, ReadFault::None);
    let changed = turn.d.landing(TASK).expect("landing");
    assert_eq!(
        changed.landing.members[1].left,
        Some(policy::Leave::TemperDir { red: turn.candidate, green: turn.base })
    );
    assert!(
        requests.iter().all(|request| !matches!(
            request,
            Request::LandingDecision { decision: policy::Decision::Push { .. }, .. }
        ))
    );
}

#[test]
fn one_suspect_repairs_without_a_probe_and_the_survivor_lands_next_round() {
    let mut turn = Turn::blame(false, &[Unit::Unchanged, Unit::Fault]);
    let (red, green) = (turn.candidate, turn.base);
    let mut roots = turn.probed();
    roots.push(red);
    let requests = turn.step(91, ReadFault::None);
    assert_eq!(turn.roots(), roots);
    let why = policy::Leave::TemperDir { red, green };
    let row = turn.d.landing(TASK).unwrap();
    assert_eq!(row.landing.members[1].left, Some(why));
    assert_eq!(row.landing.round.ending, Some(policy::RoundEnd::Leave));
    assert_eq!(turn.forge.branch_tip(MAIN), green, "the faulty round lands nothing");
    assert!(requests.iter().any(|r| matches!(r, Request::Save { record: Stored::HistoryEvent(event), .. }
    if event.change == SECOND && event.what == history::What::Departed {
        line: history::Line::Landing, cause: history::Departure::Landing(why),
    })));
    assert_eq!(
        turn.d.landing_leave_words(TASK, 1).unwrap().as_ref(),
        &[
            b"temper's check of .temper/ failed at ",
            commit_text(&red).as_ref(),
            b", above ",
            commit_text(&green).as_ref(),
        ]
        .concat()
    );
    turn.repair(SECOND, red, green);
    turn.land_next_round();
    assert_eq!(turn.d.change(FIRST).unwrap().change.repairs, 0);
}

#[test]
fn the_turn_lands_way_edits_beside_untouched_long_lines() {
    let units = [Unit::Changed, Unit::Changed];
    let mut turn = Turn::blame_with(false, &units, ways_with_long_lines());
    let requests = turn.step(91, ReadFault::None);
    assert_eq!(turn.file_heads(LONG_WAY), [turn.candidate, turn.base], "rejudge without rereading files");
    let members = evidence(&requests, 91);
    assert_eq!(members.len(), units.len());
    for member in members {
        assert_eq!(
            member.facts.temper_dir.check,
            TemperDirCheck::Passed { tree: turn.candidate, ci: CiEvidence::default() }
        );
    }
    turn.merge(91);
    for change in [FIRST, SECOND] {
        assert_eq!(turn.d.change(change).unwrap().change.repairs, 0);
    }
}

#[test]
fn the_turn_blames_only_the_unit_that_writes_the_long_way() {
    let mut turn =
        Turn::blame_with(false, &[Unit::Changed, Unit::WritesLongWay, Unit::Changed], ways_with_long_lines());
    let (green, red) = (turn.prefix(0), turn.prefix(1));
    turn.step(91, ReadFault::None);
    assert_eq!(turn.file_heads(LONG_WAY), [turn.candidate, turn.base, green, red]);
    let row = turn.d.landing(TASK).unwrap();
    assert_eq!(row.landing.members[1].left, Some(policy::Leave::TemperDir { red, green }));
    assert_eq!(row.landing.round.ending, Some(policy::RoundEnd::Leave));
    assert_eq!(turn.forge.branch_tip(MAIN), turn.base);
    for index in [0, 2] {
        assert_eq!(row.landing.members[index].left, None);
    }
    let change = turn.d.change(SECOND).unwrap();
    let why = change::Repair::TemperDir { head: change.change.last_head.unwrap() };
    assert_eq!(change.change.state, change::State::Repairing { requested: false, why });
    assert_eq!(
        change.temper_dir_fault.as_deref().expect("repair account"),
        &[
            b"temper's check of .temper/ at ",
            commit_text(&red).as_ref(),
            b", above ",
            commit_text(&green).as_ref(),
            b":\n",
            LONG_LINE_FAULT,
        ]
        .concat()
    );
}

#[test]
fn several_suspects_probe_the_midpoints_and_only_the_boundary_repairs() {
    let mut turn = Turn::blame(false, &[Unit::Changed, Unit::Fault, Unit::Changed]);
    let (green, red) = (turn.prefix(0), turn.prefix(1));
    let mut roots = turn.probed();
    roots.extend([turn.candidate, green, red]);
    turn.step(91, ReadFault::None);
    assert_eq!(turn.roots(), roots);
    let row = turn.d.landing(TASK).unwrap();
    assert_eq!(row.landing.members[1].left, Some(policy::Leave::TemperDir { red, green }));
    assert_eq!(row.landing.round.ending, Some(policy::RoundEnd::Leave));
    turn.repair(SECOND, red, green);
    let next = turn.after_cleanup();
    assert_eq!(turn.forge.branch_tip(MAIN), turn.base);
    for change in [FIRST, THIRD] {
        assert_eq!(turn.d.landing_of(change), Some(TASK));
        assert_eq!(turn.d.change(change).unwrap().change.repairs, 0);
    }
    assert_eq!(turn.prefix(0), green, "keep the surviving lower prefix");
    let requests = turn.advance(next);
    assert!(
        requests
            .iter()
            .any(|r| matches!(r, Request::LandingDecision { decision: policy::Decision::Prepare { .. }, .. })),
        "{requests:?}"
    );
}

#[test]
fn an_inherited_candidate_fault_holds_all_suspects_and_lands_the_rest() {
    let mut turn = Turn::blame(true, &[Unit::Unchanged, Unit::Changed, Unit::Changed]);
    let mut roots = turn.probed();
    roots.push(turn.candidate);
    turn.step(91, ReadFault::None);
    assert_eq!(turn.roots(), roots);
    let row = turn.d.landing(TASK).unwrap();
    assert_eq!(row.landing.round.ending, Some(policy::RoundEnd::Leave));
    for (index, change) in [(1, SECOND), (2, THIRD)] {
        assert_eq!(row.landing.members[index].left, Some(policy::Leave::Held));
        let row = turn.d.change(change).unwrap();
        let change::State::Held { hold, .. } = &row.change.state else { panic!("inherited fault holds") };
        assert_eq!(hold.cause, change::Cause::Failed);
        assert_eq!(row.change.repairs, 0);
        assert!(hold.words.starts_with(&[b"temper's check of .temper/ at ", commit_text(&turn.base).as_ref(),
            b", the tree this change lands on, found faults no change here made; mend the base, then release:\n.temper/ways/x.toml:1: ",
        ].concat()));
    }
    turn.land_next_round();
    assert_eq!(turn.d.change(FIRST).unwrap().change.repairs, 0);
}

#[test]
fn moved_deployment_charters_make_the_search_judge_the_base_again() {
    let charter = file(b".temper/charters/careful.md", b"+++\nsettings = 'implementer'\n+++\nFollow the brief.\n");
    let mut turn = Turn::blame_with(false, &[Unit::Changed, Unit::Fault, Unit::Changed], vec![charter]);
    turn.d.give_deployment_charters(DeploymentCharters {
        reviewer: None,
        offered: Box::new([CharterRoom {
            name: b"implementer".as_slice().into(),
            bytes: Some(100),
            parts: 8,
            wakes: WakeRoom::UNBOUNDED,
        }]),
        limit: 32,
    });
    let first_probe = turn.prefix(0);
    let mut roots = turn.probed();
    roots.extend([turn.candidate, first_probe]);
    turn.step(91, ReadFault::RemoveSettings { at: first_probe });
    assert_eq!(turn.roots(), roots, "reuse the base's pinned read");
    for change in [FIRST, SECOND, THIRD] {
        let row = turn.d.change(change).unwrap();
        let change::State::Held { hold, .. } = &row.change.state else { panic!("the base now faults") };
        assert_eq!(hold.cause, change::Cause::Failed);
        assert!(hold.words.ends_with(b".temper/charters/careful.md:2: `settings` names `implementer`, which this deployment's settings don't offer"));
        assert_eq!(row.change.repairs, 0);
    }
}

#[test]
fn candidate_repair_words_include_the_number_of_omitted_faults() {
    let mut turn = Turn::new(false, true, true);
    turn.step(91, ReadFault::None);
    let first = turn.d.change(FIRST).unwrap();
    let words = first.temper_dir_fault.as_deref().expect("repair account");
    let lines: Vec<_> = core::str::from_utf8(words).unwrap().lines().collect();
    let more: usize =
        lines.last().unwrap().strip_prefix("and ").unwrap().strip_suffix(" more").unwrap().parse().unwrap();
    assert_eq!(lines.len().saturating_sub(2).saturating_add(more), 18, "the count includes every omitted fault");
}

#[test]
fn an_uncovered_turn_only_probes_the_candidate() {
    let mut turn = Turn::new(false, false, false);
    let requests = turn.step(91, ReadFault::None);
    assert!(evidence(&requests, 91).iter().all(|e| e.facts.temper_dir.check == TemperDirCheck::Uncovered));
    assert!(
        !turn.reads.iter().any(
            |r| matches!(r, Read::File { head, path, .. } if *head == turn.candidate && path.as_ref() != b".temper")
        ),
        "{:?}",
        turn.reads
    );
    turn.merge(91);
}

#[test]
fn a_refused_candidate_file_reads_again_on_the_next_step() {
    let mut turn = Turn::new(false, true, false);
    let requests = turn.step(91, ReadFault::File);
    assert!(
        requests.iter().any(|r| matches!(
            r,
            Request::LandingDecision {
                decision: policy::Decision::Wait { until: Some(_), on: policy::Awaited::Read },
                ..
            }
        )),
        "{requests:?}"
    );
    assert!(!turn.d.entries.contains_key(&91));
    let requests = turn.step(92, ReadFault::None);
    assert_eq!(
        evidence(&requests, 92)[0].facts.temper_dir.check,
        TemperDirCheck::Passed { tree: turn.candidate, ci: CiEvidence::default() }
    );
}

#[test]
fn the_single_landing_checks_the_tree_its_merge_would_land() {
    let mut turn = Turn::new(true, true, false);
    let requests = turn.step(91, ReadFault::None);
    assert_eq!(
        evidence(&requests, 91)[0].facts.temper_dir.check,
        TemperDirCheck::Passed { tree: turn.candidate, ci: CiEvidence::default() }
    );
    turn.merge(91);
}

#[test]
fn a_moved_tip_stales_the_round_and_its_replacement_walks_the_new_pair() {
    let mut turn = Turn::new(false, true, false);
    let mut prepared = turn.d.landing(TASK).unwrap().clone();
    turn.step(91, ReadFault::MoveTip);
    let moved = turn.forge.branch_tip(MAIN);
    assert_ne!(moved, turn.base);
    assert!(!turn.d.entries.contains_key(&91));
    let row = turn.d.landing(TASK).unwrap();
    assert_eq!(row.landing.round.ending, Some(policy::RoundEnd::Stale));

    // Preparation returns new prefixes on the moved base, not the tree
    // which passed the check in the stale round.
    turn.forge.reset(REPO, b"temper/51", moved);
    let head = turn.forge.push(b"temper/51", METHOD, GOOD);
    turn.forge.reset(REPO, LOWER, head);
    let lower = turn.forge.push(LOWER, METHOD, GOOD);
    turn.forge.reset(REPO, STACK, lower);
    turn.candidate = turn.forge.push(STACK, b"src/other", b"other\n");
    install_change(&mut turn.d, FIRST, b"temper/51", prepared.landing.members[0].pull.unwrap(), head);
    prepared.landing.preparation = prepared.landing.preparation.checked_add(1).unwrap();
    prepared.landing.members[0].head = Some(head);
    prepared.landing.members[0].base = Some(moved);
    prepared.landing.members[0].candidate = Some(lower);
    prepared.landing.members[1].base = Some(moved);
    prepared.landing.members[1].candidate = Some(turn.candidate);
    landing::save(&mut turn.d, &turn.clock, prepared, &mut Queue::uncapped());
    turn.reads.clear();
    let requests = turn.step(92, ReadFault::None);
    assert!(turn.reads.contains(&Read::Tree { object: moved, page: 1 }));
    assert!(turn.reads.contains(&Read::Tree { object: turn.candidate, page: 1 }));
    let facts = &evidence(&requests, 92)[0].facts;
    assert_eq!(facts.base_tip, moved);
    assert_eq!(facts.temper_dir.check, TemperDirCheck::Passed { tree: turn.candidate, ci: CiEvidence::default() });
}

const REVIEW_TEXT: &[u8] = b"Read the result critically.";
const REVIEW_CHARTER: &[u8] = b"reviewer";
const REVIEW_FILE: &[u8] = b".temper/charters/reviewer.md";
const RECIPE_OVERRUN: &[u8] =
    b".temper/ways/x.toml: `goal`'s path into its parent's branch takes 33 stops; a nested path holds at most 32";
const KEPT_ENTRY: u64 = 91;
const NESTED_FLOOR_GATES: u32 = 3;
// Two segments, each adding two more reviews than at three gates: the ordinary path takes 25 stops.
const ORDINARY_FLOOR_GATES: u32 = 5;
const OFFERS: &[u8] = br#"offer = ["x"]

[[defaults.sets]]
name = "code"
patterns = ["src/**"]

[[defaults.rules]]
sets = ["code"]
approvals = [{ role = 1, people = 1 }]
"#;
const MILESTONE: &str = r#"
[tasks.milestone]
executor = "gathering"
gathers = "goal"
holds = ["branch"]
into = "base"
gates = []
catch_up = "after-each-landing"
landing = { ci = true, up_to_date = true, approvals = [{ role = "owner", people = 1 }] }
"#;

fn path_bound_turn(nested: bool, floor_gates: u32, review_words: &[u8]) -> Turn {
    use crate::settings::{LandingRule, RuleGate};
    let (start, into, outer) = if nested { ("milestone", "parent", MILESTONE) } else { ("goal", "base", "") };
    let way = format!(
        r#"headline = "Build and land the work"
start = "{start}"
{outer}
[tasks.goal]
executor = {{ agent = "reviewer" }}
holds = ["branch"]
into = "{into}"
gates = ["review"]
landing = {{ ci = true, up_to_date = true }}
delegates = {{ change = {{ at_most = 2 }} }}

[tasks.change]
executor = "change"
into = "parent"
producer = "build"
gates = []
landing = {{ ci = false, up_to_date = true }}

[tasks.build]
executor = {{ agent = "reviewer" }}
contract = "change"

[tasks.review]
executor = {{ agent = "reviewer" }}
contract = "verdict"
"#
    );
    let files = [file(METHOD, way.as_bytes()), file(b".temper/ways.toml", OFFERS), file(REVIEW_FILE, REVIEW_TEXT)];
    let landing = skein_lib::bytes::concat(&[standing::UNMATCHED_RULE, b"[landing]\nby = 'turn'\n"]);
    let mut turn = Turn::with_home(true, METHOD, false, &files, &landing, true);
    // Three segments with three reviews each, the held branches' catch-up stops, and the milestone's approval.
    // The goal's recipe review shares the floor's review exactly when its charter's words match.
    let mut rule = standing::rule();
    rule.pattern.last = GateLast::Open(Box::default());
    let gates = (1..=floor_gates)
        .map(|number| RuleGate { number, blocking: false, freshness: JudgeFreshness::Clean })
        .collect();
    standing::keep(&mut turn.d, 0, 1, LandingRule { enforce: false, gates, ..rule });
    turn.d.give_deployment_charters(review_deployment(review_words));
    turn
}

fn review_deployment(review_words: &[u8]) -> DeploymentCharters {
    DeploymentCharters {
        reviewer: Some(FloorReviewer {
            name: Some(REVIEW_CHARTER.into()),
            instructions: review_words.into(),
            parts: Box::default(),
        }),
        offered: Box::new([CharterRoom {
            name: REVIEW_CHARTER.into(),
            bytes: Some(512),
            parts: 0,
            wakes: WakeRoom::UNBOUNDED,
        }]),
        limit: 1,
    }
}

#[test]
fn a_shared_review_keeps_a_nested_landing_at_thirty_two() {
    let mut turn = path_bound_turn(true, NESTED_FLOOR_GATES, REVIEW_TEXT);
    let requests = turn.step(KEPT_ENTRY, ReadFault::None);
    assert_eq!(
        evidence(&requests, KEPT_ENTRY)[0].facts.temper_dir.check,
        TemperDirCheck::Passed { tree: turn.candidate, ci: CiEvidence::default() }
    );
}

fn overrun() -> Turn {
    path_bound_turn(true, NESTED_FLOOR_GATES, b"Read the result, then look for gaps.")
}

#[test]
fn a_nested_landing_at_thirty_three_names_one_fault() {
    let mut turn = overrun();
    turn.step(KEPT_ENTRY, ReadFault::None);
    let words = turn.d.change(FIRST).unwrap().temper_dir_fault.as_deref().expect("repair account");
    let expected = [
        b"temper's check of .temper/ at ",
        commit_text(&turn.candidate).as_ref(),
        b", above ",
        commit_text(&turn.base).as_ref(),
        b":\n",
        RECIPE_OVERRUN,
    ]
    .concat();
    assert_eq!(core::str::from_utf8(words), core::str::from_utf8(&expected));
}

#[test]
fn the_home_read_refuses_the_same_thirty_three_stop_tree() {
    let turn = overrun();
    let mut forge = turn.forge;
    forge.d = turn.d;
    forge.settle();
    forge.trigger_on(MAIN, Some(turn.candidate));
    forge.settle();
    let kept = forge.revision();
    assert_eq!(kept.commit, Some(turn.base), "keep the preceding good revision");
    let refusal = kept.refused.as_ref().expect("the overrun was refused");
    assert_eq!(refusal.commit, Some(turn.candidate));
    assert_eq!(core::str::from_utf8(&refusal.words), core::str::from_utf8(RECIPE_OVERRUN));
}

#[test]
fn a_retained_revision_uses_the_prospective_reviewers_words_for_nested_paths() {
    let turn = path_bound_turn(true, NESTED_FLOOR_GATES, REVIEW_TEXT);
    let mut forge = turn.forge;
    forge.d = turn.d;
    forge.settle();
    forge.trigger_on(MAIN, Some(turn.candidate));
    forge.settle();
    let kept = forge.revision();
    assert_eq!(kept.commit, Some(turn.candidate));
    assert!(forge.d.judge_temper_revision(kept, forge.d.deployment_charters()).faults.is_empty());
    let next = review_deployment(b"Read the result, then look for gaps.");
    let verdict = forge.d.judge_temper_revision(kept, &next);
    let [fault] = verdict.faults.as_ref() else { panic!("one nested path fault: {verdict:?}") };
    assert_eq!(fault.line, 0);
    assert_eq!([fault.path.as_ref(), b": ", &fault.why].concat(), RECIPE_OVERRUN);
}

#[test]
fn an_ordinary_way_may_take_more_than_twenty_four_stops() {
    let mut turn = path_bound_turn(false, ORDINARY_FLOOR_GATES, REVIEW_TEXT);
    let requests = turn.step(KEPT_ENTRY, ReadFault::None);
    assert_eq!(
        evidence(&requests, KEPT_ENTRY)[0].facts.temper_dir.check,
        TemperDirCheck::Passed { tree: turn.candidate, ci: CiEvidence::default() }
    );
}

#[test]
fn a_turn_member_reports_the_owner_ask_and_keeps_it_when_the_turn_ends() {
    use jig_domain_core_vocabulary::waits::{AtBound, ReportedBound};
    use temper_client_protocol_wire::waits::{CHANGE_READY, THING_OWNER_SIGN_OFF, THING_TASK};
    let mut turn = Turn::new(false, true, false);
    assert_eq!(turn.d.landing_of(FIRST), Some(TASK));
    let ask = OwnerAsk { task: 71, revision: 1, head: turn.head, since: Wall::from_nanos(1) };
    let requests = outputs(&mut turn.d, Event::OwnerAskLinked { change: FIRST, ask });
    let wait = WaitReport {
        kind: WaitKind::SignOff,
        ..step_wait(
            CHANGE_READY,
            ask.since,
            ReportedBound::Figure(AtBound::Overdue),
            &[wait_thing(THING_OWNER_SIGN_OFF, u64::from(PROJECT)), wait_thing(THING_TASK, ask.task)],
        )
    };
    assert_eq!(wait_report(&requests, FIRST), Some([wait].as_slice()));
    let mut out = Queue::uncapped();
    landing::closing(&mut turn.d, &turn.clock, TASK, ReleaseEnding::Cancelled, &mut out);
    assert_eq!(turn.d.landing_of(FIRST), None);
    assert_eq!(turn.d.change(FIRST).unwrap().owner_ask, Some(ask));
    assert!(!out.iter().any(|request| matches!(request, Request::WithdrawOwnerAsk { .. })));
}
