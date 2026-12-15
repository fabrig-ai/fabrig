//! Direct change sections use immutable commit reads (domain/forge/change/direct.md, 5).
use super::*;
use skein_forge::api::{Answer, Commit, Error, Read};
use temper_engine_domain_forge_change as change;

const SECTION: Token = Token::new(99);
const PARTNER: Token = Token::new(100);
const CHANGE: u64 = fixtures::CHANGE;
const HEAD: Commit = fixtures::HEAD;
const TIP: Commit = fixtures::BASE;
const BASE: Commit = [5; 32];
const BRANCH: &[u8] = b"temper/51";
const TITLE: &[u8] = b"Small fix";
const REPORT: &[u8] = b"Checked the producer's work.";
const PATH: &[u8] = b"letter.txt";
const BUDGET: u32 = 4608;

fn fixture(state: change::State, report: &[u8]) -> (Domain, ChangeRow) {
    let mut domain = setup_domain(&configured(), false);
    outputs(&mut domain, Event::Restore { record: Stored::Repository(adopted()) });
    let mut row = fixtures::opening_row();
    row.direct = true;
    row.change.last_head = Some(HEAD);
    row.change.state = state;
    row.report = report.into();
    (domain, row)
}

fn gating() -> change::State {
    change::State::Gating { head: HEAD, asked: Box::new([1]) }
}

struct World {
    domain: Domain,
    out: Queue<Request>,
    env: Env<Limits>,
}

impl World {
    fn start(
        mut domain: Domain,
        row: ChangeRow,
        head: Commit,
        base: Option<BriefCommit>,
        budget: u32,
        pair: bool,
    ) -> Self {
        outputs(&mut domain, Event::Restore { record: Stored::Change(Box::new(row)) });
        if pair {
            outputs(
                &mut domain,
                Event::PlanBrief {
                    section: PARTNER,
                    source: BriefSource::ChangeReviews { task: CHANGE, head: BriefCommit(head) },
                    partner: None,
                },
            );
        }
        outputs(
            &mut domain,
            Event::PlanBrief {
                section: SECTION,
                source: BriefSource::Change { task: CHANGE, head: BriefCommit(head), base },
                partner: pair.then_some(PARTNER),
            },
        );
        let mut world = Self { domain, out: Queue::uncapped(), env: env() };
        world.env.limits.brief_bytes = BUDGET;
        if pair {
            world.gather(PARTNER, budget);
            let reason = world.take(PARTNER);
            assert_eq!(reason.as_ref(), b"Gate remarks: Fix the line before landing.\n");
        }
        world.gather(SECTION, budget);
        world
    }

    fn gather(&mut self, section: Token, bytes: u32) {
        step(
            &mut self.domain,
            &self.env,
            Event::GatherPlanned {
                task: 9,
                section,
                parts: 1,
                bytes,
                ci_budget: 4096,
                deadline: self.env.now.saturating_add(Duration::from_secs(30)),
            },
            &mut self.out,
        );
    }

    fn read(&mut self) -> (Token, Read) {
        let Some(Request::BriefClient { event: skein_forge_client::Event::Read { owner, repository, read } }) =
            self.out.pop()
        else {
            panic!("one forge read: {:?}", self.out);
        };
        assert_eq!(repository, REPO);
        assert!(self.out.is_empty());
        (owner, read)
    }

    fn answer(&mut self, owner: Token, result: Result<Answer, Error>) {
        assert!(brief::brief_answer(&mut self.domain, owner, result, LIMITS.client.rows, self.env.now, &mut self.out));
    }

    fn branch(&mut self, branch: &[u8], tip: Commit) {
        let (owner, read) = self.read();
        assert_eq!(read, Read::Branch { branch: branch.into() });
        self.answer(owner, Ok(Answer::Commit(tip)));
    }

    fn compare(&mut self, before: Commit, after: Commit, behind: u64, base: Option<Commit>, changed: u64) {
        let (owner, read) = self.read();
        assert_eq!(read, Read::Compare { before, after });
        let files: Box<[Box<[u8]>]> = if changed == 0 { Box::new([]) } else { Box::from([PATH.into()]) };
        self.answer(owner, Ok(Answer::Compare { before, after, ahead: 1, behind, files, changed, base }));
    }

    fn file(&mut self, at: Commit, contents: Option<&[u8]>) {
        let (owner, read) = self.read();
        let Read::File { head, path, max_bytes } = read else { panic!("file read, got {read:?}") };
        assert_eq!(head, at);
        assert_eq!(path.as_ref(), PATH);
        assert!(max_bytes <= CLIENT.answer_bytes);
        let answer = match contents {
            Some(contents) => {
                assert!(contents.len() <= usize::try_from(max_bytes).unwrap());
                Ok(Answer::File { head, path, bytes: contents.into(), truncated: false })
            }
            None => Err(Error::Missing),
        };
        self.answer(owner, answer);
    }

    fn take(&mut self, section: Token) -> Box<[u8]> {
        let Some(Request::BriefSized { section: name, size: Ok(size) }) = self.out.pop() else {
            panic!("one sized section: {:?}", self.out);
        };
        assert_eq!(section, name);
        assert!(self.out.is_empty());
        let bytes = self.domain.take_brief(section).expect("section owns its words");
        assert_eq!(bytes.len(), usize::try_from(size).unwrap());
        bytes
    }
}

fn identity(branch: &[u8], base: Commit, head: Commit) -> Box<[u8]> {
    skein_lib::bytes::concat(&[
        b"Branch: ",
        branch,
        b"\nBase: ",
        &commit_text(&base),
        b"\nHead: ",
        &commit_text(&head),
        b"\nTitle: ",
        TITLE,
        b"\nReport:\n",
    ])
}

#[test]
fn a_direct_review_reads_both_file_sides_at_the_commits_it_names() {
    let (domain, row) = fixture(gating(), REPORT);
    let mut world = World::start(domain, row, HEAD, Some(BriefCommit(BASE)), BUDGET, false);
    world.branch(BRANCH, HEAD);
    world.compare(BASE, HEAD, 0, None, 1);
    world.file(BASE, Some(b"old\n"));
    world.file(HEAD, Some(b"new\n"));
    assert_eq!(
        world.take(SECTION),
        skein_lib::bytes::concat(&[
            &identity(BRANCH, BASE, HEAD),
            REPORT,
            b"\nFiles and diff:\nFile: letter.txt\nBefore:\nold\n\nAfter:\nnew\n\nAgainst base:\nletter.txt\n",
        ]),
    );
}

#[test]
fn a_direct_gate_repair_reads_the_merge_base_and_keeps_its_gate_remarks() {
    let (domain, mut row) = fixture(change::State::Repairing { requested: true, why: change::Repair::Gate(1) }, REPORT);
    row.gate_remarks =
        Box::new([GateRemark { number: 1, head: HEAD, words: b"Fix the line before landing.".as_slice().into() }]);
    let mut world = World::start(domain, row, HEAD, None, BUDGET, true);
    world.branch(BRANCH, HEAD);
    world.branch(b"main", TIP);
    world.compare(TIP, HEAD, 2, Some(BASE), 1);
    world.compare(BASE, HEAD, 0, Some(BASE), 1);
    world.file(BASE, None);
    world.file(HEAD, Some(b"added"));
    assert_eq!(
        world.take(SECTION),
        skein_lib::bytes::concat(&[
            &identity(BRANCH, BASE, HEAD),
            REPORT,
            b"\nFiles and diff:\nFile: letter.txt\nBefore:\n\nAfter:\nadded\nAgainst base:\nletter.txt\n",
        ]),
    );
}

#[test]
fn a_direct_brief_uses_the_kept_base_before_the_comparisons_base() {
    let (domain, mut row) = fixture(gating(), REPORT);
    row.checks = Some(HeadChecks { head: HEAD, finish: FinishCheck::Passed, base: Some(BASE) });
    let mut world = World::start(domain, row, HEAD, None, BUDGET, false);
    world.branch(BRANCH, HEAD);
    world.branch(b"main", TIP);
    world.compare(TIP, HEAD, 2, Some([9; 32]), 1);
    world.compare(BASE, HEAD, 0, None, 1);
    world.file(BASE, None);
    world.file(HEAD, Some(b"added"));
    assert!(world.take(SECTION).starts_with(&identity(BRANCH, BASE, HEAD)));
}

#[test]
fn a_round_without_a_pull_reviews_its_members_prefix_against_the_train_tip() {
    let prefix = [7; 32];
    let mut landing = landing_routes::merge_landing_row(true);
    assert!(landing.landing.round.pull.is_none());
    let member = landing.landing.members.first_mut().unwrap();
    let branch = member.branch.clone();
    member.candidate = Some(prefix);
    let (mut domain, mut row) = fixture(
        change::State::Judging {
            head: HEAD,
            ready_since: env().wall,
            target: change::Judgement {
                landing: landing.landing.task,
                round: landing.landing.preparation,
                pull: 0,
                branch: branch.clone(),
                base: landing.landing.branch.clone(),
                prefix,
                rule_paths: None,
            },
            asked: Box::new([1]),
        },
        REPORT,
    );
    // The change's original pull doesn't stand in for the round's pull.
    row.direct = false;
    row.pull = Some(1);
    outputs(&mut domain, Event::Restore { record: Stored::Landing(landing) });
    assert_eq!(domain.brief_change_head(&row), Some(prefix));
    assert_eq!(domain.review_base(&row, prefix), Some(TIP));
    let mut world = World::start(domain, row, prefix, Some(BriefCommit(TIP)), BUDGET, false);
    world.branch(&branch, prefix);
    world.compare(TIP, prefix, 0, None, 0);
    assert_eq!(
        world.take(SECTION),
        skein_lib::bytes::concat(&[&identity(&branch, TIP, prefix), REPORT, b"\nFiles and diff:\nAgainst base:\n"]),
    );
}

#[test]
fn a_direct_gate_decision_pins_the_merge_base_before_offering_the_delegate() {
    use skein_forge::api::{CommitMessage, Op};
    const GATE: u64 = 9;
    let mut domain = fixtures::adopted_domain();
    let clock = fixtures::gather_clock();
    let mut row = fixtures::opening_row();
    row.pending = None;
    row.effect = change::EffectResult::None;
    row.delegate_status = change::Status::Unknown;
    row.change.last_head = Some(HEAD);
    row.change.state = change::State::Gating { head: HEAD, asked: Box::new([]) };
    row.change.gates = Box::new([change::Gate {
        number: GATE,
        kind: change::GateKind::Agent,
        blocking: true,
        freshness: change::Freshness::Exact,
        eager: true,
    }]);
    outputs(&mut domain, Event::Change { row });
    domain.changes.get_mut(&CHANGE).unwrap().direct = true;
    fixtures::settle_home_reads(&mut domain, &clock, TIP);
    step(&mut domain, &clock, fixtures::change_step(), &mut Queue::uncapped());
    let range = |id| Answer::Commits {
        commits: Box::new([CommitMessage { id, time: 0, parents: Box::new([]), message: Box::new([]) }]),
        more: false,
    };
    for answer in [Ok(Answer::Commit(HEAD)), Ok(Answer::Commit(TIP)), Ok(range(TIP)), Ok(range(HEAD))] {
        let out = fixtures::answer_next_at(&mut domain, &clock, answer);
        for request in &out {
            assert!(!matches!(request, Request::ChangeDecision { .. }));
        }
    }
    let (call, op) = fixtures::next_at(&mut domain, &clock);
    assert_eq!(op, Op::Read(Read::Compare { before: TIP, after: HEAD }));
    fixtures::answer_ordinary_at(
        &mut domain,
        &clock,
        call,
        Ok(Answer::Compare {
            before: TIP,
            after: HEAD,
            behind: 1,
            ahead: 1,
            files: Box::new([]),
            changed: 0,
            base: Some(BASE),
        }),
    );
    let (call, op) = fixtures::next_at(&mut domain, &clock);
    assert_eq!(op, Op::Read(Read::Compare { before: BASE, after: HEAD }));
    let out = fixtures::answer_ordinary_at(
        &mut domain,
        &clock,
        call,
        Ok(Answer::Compare {
            before: BASE,
            after: HEAD,
            behind: 0,
            ahead: 1,
            files: Box::new([PATH.into()]),
            changed: 1,
            base: None,
        }),
    );
    let mut offered = false;
    for request in &out {
        offered |= matches!(
            request,
            Request::ChangeDecision {
                task: CHANGE,
                decision: change::Decision::Delegate(change::Delegate::Gate { number: GATE, head: HEAD }),
                ..
            }
        );
    }
    assert!(offered, "gate was not offered: {out:?}");
    let row = domain.change(CHANGE).unwrap();
    assert_eq!(domain.review_base(row, HEAD), Some(BASE));
    let panel =
        domain.panel(CHANGE, jig_domain_people::ApplicationScope::Project(5), clock.wall, &clock.limits).unwrap();
    assert_eq!(panel.compare, Some(PanelCompare { base: BASE, files: Box::new([PATH.into()]), changed: 1 }));
}

#[test]
fn a_direct_brief_marks_a_cut_report_and_unlisted_files() {
    let (domain, row) = fixture(gating(), &[b'x'; 800]);
    let mut world = World::start(domain, row, HEAD, Some(BriefCommit(BASE)), 500, false);
    world.branch(BRANCH, HEAD);
    world.compare(BASE, HEAD, 0, None, 9);
    world.file(BASE, Some(b"old"));
    world.file(HEAD, None);
    let bytes = world.take(SECTION);
    assert!(bytes.len() <= 500);
    assert!(bytes.starts_with(&identity(BRANCH, BASE, HEAD)));
    for marker in [
        b"[report cut]\nFiles and diff:".as_slice(),
        b"Before:\nold\nAfter:\n\n[more files omitted]\nAgainst base:",
        b"[8 more files not listed: past forge.client.rows (8)",
    ] {
        assert!(skein_lib::bytes::find(&bytes, marker).is_some(), "missing {marker:?} in {bytes:?}");
    }
}

#[test]
fn a_direct_review_pauses_if_its_branch_no_longer_names_the_pinned_head() {
    let (domain, row) = fixture(gating(), REPORT);
    let mut world = World::start(domain, row, HEAD, Some(BriefCommit(BASE)), BUDGET, false);
    world.branch(BRANCH, [8; 32]);
    assert!(matches!(
        world.out.pop(),
        Some(Request::BriefReadRefused { section: SECTION, heads: Some((HEAD, _)), .. })
    ));
    assert!(matches!(
        world.out.pop(),
        Some(Request::BriefSized { section: SECTION, size: Err(BriefUnread { fate: BriefFate::Capacity, .. }) })
    ));
    assert!(world.out.is_empty());
}
