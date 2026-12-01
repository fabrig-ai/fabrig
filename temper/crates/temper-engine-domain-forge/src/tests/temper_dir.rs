//! Commit-pinned reads of the change's method (domain/forge/temper-dir.md, 4).
#![expect(clippy::disallowed_types, reason = "the fake forge's read trace")]

use super::*;
use fixtures::{BASE, CHANGE, HEAD};
use skein_forge::api::{Answer, Commit, CommitMessage, Entry, EntryKind, Error, Op, Read};
use temper_engine_domain_forge_change::{self as policy, Decision, Delegate, Effect, Repair, Status, Way};

#[path = "temper_dir/goal.rs"]
mod goal;

const MOVED: Commit = [14; 32];
const WAYS: &[u8] = b".temper/ways.toml";
const OWNER_ROLE: u32 = jig_domain_people::Role::Owner.number();

fn fixture(state: policy::State, way: Way, base: &[u8]) -> Domain {
    let mut d = fixtures::adopted_domain();
    let mut row = fixtures::opening_row();
    row.base = Box::from(base);
    row.pull = Some(1);
    row.pending = None;
    row.effect = policy::EffectResult::None;
    row.change.state = state;
    row.change.ready_since = Some(env().wall);
    row.change.way = way;
    outputs(&mut d, Event::Restore { record: Stored::Change(Box::new(row)) });
    standing::keep(&mut d, 5, 1, standing::rule());
    d
}

fn first() -> policy::State {
    policy::State::First { head: HEAD, ready_since: env().wall }
}

fn gating() -> policy::State {
    policy::State::Gating { head: HEAD, asked: Box::new([]) }
}

fn gather(d: &mut Domain, base: Commit, contains_base: Status) -> Box<[Request]> {
    gather_head(d, HEAD, base, contains_base)
}

fn gather_head(d: &mut Domain, head: Commit, base: Commit, contains_base: Status) -> Box<[Request]> {
    let row = d.change(CHANGE).expect("change");
    let branch_name = row.branch.clone();
    let source = row.source.clone().zip(row.source_head);
    let pull = skein_forge::api::Pull {
        commit: head,
        base: row.base.clone(),
        base_commit: Some(base),
        ..fixtures::open_pull()
    };
    fixtures::step_change(d);
    for _ in 0_u32..16 {
        let (call, op) = fixtures::next_call(d);
        if let Op::Read(Read::Branch { branch }) = op {
            let tip = if branch == branch_name {
                head
            } else if let Some((name, tip)) = &source
                && *name == branch
            {
                *tip
            } else {
                base
            };
            fixtures::answer(d, call, Ok(Answer::Commit(tip)));
        } else if let Op::Read(Read::Pull { .. }) = op {
            fixtures::answer(d, call, Ok(Answer::Pull(pull.clone())));
        } else if let Op::Read(Read::Checks { .. }) = op {
            fixtures::answer(d, call, Ok(fixtures::checks(skein_forge::api::Check::Passed)));
        } else if let Op::Read(Read::Commits { before, .. }) = op {
            let commits: Box<[CommitMessage]> = if before == head && contains_base == Status::Passed {
                Box::new([])
            } else {
                Box::new([CommitMessage {
                    time: 0,
                    id: if before == head { base } else { head },
                    parents: Box::new([]),
                    message: Box::new([]),
                }])
            };
            fixtures::answer(d, call, Ok(Answer::Commits { commits, more: false }));
        } else if let Op::Read(Read::Compare { before, after }) = op {
            assert!(after == base || after == head, "an independent branch observation");
            fixtures::answer(
                d,
                call,
                Ok(Answer::Compare { before, after, ahead: 1, behind: 0, changed: 0, files: Box::new([]) }),
            );
        } else {
            assert_eq!(op, Op::Read(Read::Reviews { number: 1, page: 1, skip: 0 }));
            return fixtures::answer(d, call, Ok(Answer::Reviews { reviews: Box::new([]), more: false, cut: false }));
        }
    }
    panic!("gather reaches reviews");
}

fn compare(d: &mut Domain, base: Commit, path: &[u8], whole: bool) -> Box<[Request]> {
    let (call, op) = fixtures::next_call(d);
    assert_eq!(op, Op::Read(Read::Compare { before: base, after: HEAD }));
    fixtures::answer(
        d,
        call,
        Ok(Answer::Compare {
            before: base,
            after: HEAD,
            ahead: 1,
            behind: 0,
            changed: if whole { 1 } else { 2 },
            files: Box::new([Box::from(path)]),
        }),
    )
}

fn file_read(d: &mut Domain, head: Commit, path: &[u8], result: Result<Answer, Error>) -> Box<[Request]> {
    let (call, op) = fixtures::next_call(d);
    let Op::Read(Read::File { head: read_head, path: read_path, .. }) = op else { panic!("file read, got {op:?}") };
    assert_eq!((read_head, read_path.as_ref()), (head, path));
    fixtures::answer(d, call, result)
}

fn directory(d: &mut Domain, head: Commit, path: &[u8], name: &[u8], kind: EntryKind) -> Box<[Request]> {
    file_read(
        d,
        head,
        path,
        Ok(Answer::Directory {
            head,
            path: Box::from(path),
            entries: Box::new([Entry { name: name.into(), kind }]),
            truncated: false,
        }),
    )
}

fn good_root(d: &mut Domain) {
    file_read(
        d,
        HEAD,
        b".temper",
        Ok(Answer::Directory {
            head: HEAD,
            path: b".temper".as_slice().into(),
            entries: Box::new([
                Entry { name: b"ways".as_slice().into(), kind: EntryKind::Directory },
                Entry { name: b"ways.toml".as_slice().into(), kind: EntryKind::File },
            ]),
            truncated: false,
        }),
    );
}

fn good_probe(d: &mut Domain, base: Commit) {
    good_root(d);
    file_read(d, base, b".temper", Err(Error::Missing));
}

fn good_tree(d: &mut Domain) -> Box<[Request]> {
    directory(d, HEAD, b".temper/ways", b"pair.toml", EntryKind::File);
    file_read(
        d,
        HEAD,
        WAYS,
        Ok(Answer::File {
            head: HEAD,
            path: WAYS.into(),
            bytes: b"offer = [\"pair\"]\n".as_slice().into(),
            truncated: false,
        }),
    );
    let path = b".temper/ways/pair.toml";
    file_read(
        d,
        HEAD,
        path,
        Ok(Answer::File {
            head: HEAD,
            path: path.as_slice().into(),
            bytes: temper_revision::GOOD.into(),
            truncated: false,
        }),
    )
}

fn offers(d: &mut Domain, bytes: &[u8]) -> Box<[Request]> {
    file_read(d, HEAD, WAYS, Ok(Answer::File { head: HEAD, path: WAYS.into(), bytes: bytes.into(), truncated: false }))
}

fn decided(requests: &[Request]) -> bool {
    for request in requests {
        if let Request::ChangeDecision { .. } = request {
            return true;
        }
    }
    false
}

fn decision(requests: &[Request]) -> (Decision, Option<&ChangeEvidence>) {
    for request in requests {
        if let Request::ChangeDecision { task: CHANGE, decision, evidence, .. } = request {
            return (*decision, evidence.as_ref());
        }
    }
    panic!("no decision: {requests:?}");
}

fn merged(requests: &[Request], base: Commit, expected: TemperDirCheck) {
    let (effect, evidence) = decision(requests);
    assert_eq!(effect, Decision::Effect(Effect::Merge { head: HEAD, base }));
    let evidence = evidence.expect("merge evidence");
    assert_eq!((evidence.head, evidence.base_tip, evidence.temper_dir.check), (Some(HEAD), base, expected));
}

#[test]
fn temper_dir_coverage_controls_the_reads_and_merge_evidence() {
    for (path, whole, expected) in [
        (b"src/main.rs".as_slice(), true, TemperDirCheck::Uncovered),
        (b".temper/hooks/config.toml".as_slice(), true, TemperDirCheck::Uncovered),
        (b"src/main.rs".as_slice(), false, TemperDirCheck::Passed { tree: HEAD, ci: CiEvidence::default() }),
        (WAYS, true, TemperDirCheck::Passed { tree: HEAD, ci: CiEvidence::default() }),
    ] {
        let mut d = fixture(first(), Way::Queue, b"main");
        gather(&mut d, BASE, Status::Passed);
        let done = if !whole {
            file_read(&mut d, HEAD, b".temper", Err(Error::Missing));
            directory(&mut d, BASE, b".temper", b"ways.toml", EntryKind::File);
            compare(&mut d, BASE, path, whole)
        } else if path == WAYS {
            good_probe(&mut d, BASE);
            compare(&mut d, BASE, path, whole);
            good_tree(&mut d)
        } else if path.starts_with(b".temper/") {
            directory(&mut d, HEAD, b".temper", b"hooks", EntryKind::Directory);
            file_read(&mut d, BASE, b".temper", Err(Error::Missing))
        } else {
            good_probe(&mut d, BASE);
            compare(&mut d, BASE, path, whole)
        };
        merged(&done, BASE, expected);
        assert!(d.steps.is_empty());
    }
    let mut d = fixture(first(), Way::Queue, b"goal");
    let done = gather(&mut d, BASE, Status::Passed);
    merged(&done, BASE, TemperDirCheck::Uncovered);
    assert!(d.steps.is_empty(), "another branch doesn't need a comparison");
}

#[test]
fn a_partial_comparison_waits_for_the_owner_with_temper_at_either_tip() {
    for present in [HEAD, BASE] {
        let mut d = fixture(first(), Way::Queue, b"main");
        let requests = partial_comparison(&mut d, present);
        let mut review = None;
        for request in &requests {
            if let Request::Reviewed { task: CHANGE, temper_dir: Some(owner), evidence } = request {
                review = Some((*owner, evidence));
            }
            assert!(!matches!(request, Request::Call { op: Op::Read(Read::File { .. }), .. }));
        }
        let (owner, evidence) = review.expect("known presence and an incomplete comparison require mapped reviews");
        assert_eq!(evidence.temper_dir, TemperDirEvidence { check: TemperDirCheck::Uncovered, sign_off: true });
        let mut out = Queue::uncapped();
        d.temper_dir_reviewed(&env(), owner, &[], &mut out);
        let requests = collected(out);
        assert!(matches!(decision(&requests).0, Decision::Wait { .. }));
        assert!(d.temper_dir_owner_short(d.change(CHANGE).expect("fixture change")));
    }
}

fn partial_comparison(d: &mut Domain, present: Commit) -> Box<[Request]> {
    let mut signers = skein_lib::Set::with_capacity(1);
    signers.insert((temper_revision::PROJECT, REPO.forge)).expect("test project has an owner");
    d.take_temper_dir_owner_signers(signers);
    gather(d, BASE, Status::Passed);
    for tip in [HEAD, BASE] {
        if tip == present {
            directory(d, tip, b".temper", b"hooks", EntryKind::Directory);
        } else {
            file_read(d, tip, b".temper", Err(Error::Missing));
        }
    }
    compare(d, BASE, b"src/main.rs", false)
}

fn owner_short(d: &mut Domain, requests: &[Request]) -> Box<[Request]> {
    let (owner, _) = owner_check(requests);
    let mut out = Queue::uncapped();
    d.temper_dir_reviewed(&env(), owner, &[], &mut out);
    waits::flush(d, &env(), &mut out);
    collected(out)
}

fn owner_sign_off(step: u32, since: Wall, things: &[WaitThing]) -> WaitReport {
    let mut wait =
        step_wait(step, since, ReportedBound::Figure(jig_domain_core_vocabulary::waits::AtBound::Overdue), things);
    wait.kind = WaitKind::SignOff;
    wait
}

fn owner_things() -> [WaitThing; 2] {
    use temper_client_protocol_wire::waits::{THING_OWNER_SIGN_OFF, THING_ROLE};
    [
        wait_thing(THING_OWNER_SIGN_OFF, u64::from(temper_revision::PROJECT)),
        wait_thing(THING_ROLE, u64::from(OWNER_ROLE)),
    ]
}

#[test]
fn turn_owner_sign_off_reports_the_gating_origin_without_holding() {
    use temper_client_protocol_wire::waits::CHANGE_GATING;
    let mut d = fixture(gating(), Way::Turn, b"main");
    assert!(d.project_landing(
        temper_revision::PROJECT,
        Way::Turn,
        Box::new([]),
        temper_engine_domain_forge_landing::Project::DEFAULT,
        AfterLanding {
            wait: policy::Wait::Cleared,
            verdict: temper_engine_domain_forge_tiers::Settings {
                retries: 2,
                suspects: temper_engine_domain_forge_tiers::Suspects::Bisect,
            },
            bound: Duration::from_secs(7200),
        },
    ));
    let row = d.changes.get_mut(&CHANGE).expect("change at gating");
    row.change.ready_since = None;
    let since = row.change.since;
    let compared = partial_comparison(&mut d, BASE);
    let reported = owner_short(&mut d, &compared);
    let expected = owner_sign_off(CHANGE_GATING, since, &owner_things());
    assert_eq!(wait_report(&reported, CHANGE), Some([expected].as_slice()));

    let mut clock = env();
    let overdue = fixtures::advance(&mut d, &mut clock, LIMITS.waits.sign_off.saturating_add(Duration::from_secs(1)));
    let row = d.change(CHANGE).expect("waiting change");
    assert_eq!((&row.change.state, row.change.ready_since, row.change.since), (&gating(), None, since));
    for request in &collected(overdue) {
        assert!(!matches!(request, Request::ChangeDecision { decision: Decision::Hold(_), .. }));
    }
}

#[test]
fn queue_owner_sign_off_reports_readiness() {
    use temper_client_protocol_wire::waits::CHANGE_QUEUED;
    const READY: Wall = Wall::from_nanos(95_000_000_000);
    let mut d = fixture(first(), Way::Queue, b"main");
    let row = d.changes.get_mut(&CHANGE).expect("first change");
    row.change.state = policy::State::First { head: HEAD, ready_since: READY };
    row.change.ready_since = Some(READY);
    let compared = partial_comparison(&mut d, HEAD);
    let reported = owner_short(&mut d, &compared);
    let expected = owner_sign_off(CHANGE_QUEUED, READY, &owner_things());
    assert_eq!(wait_report(&reported, CHANGE), Some([expected].as_slice()));
}

#[test]
fn a_rule_and_owner_sign_off_share_four_things() {
    use temper_client_protocol_wire::waits::{CHANGE_QUEUED, THING_ROLE, THING_RULE};
    const RULE: u32 = 1;
    const ROLES: [u32; 3] = [3, 4, 5]; // More distinct roles than fit alongside both sign-offs and the owner.
    let mut d = fixture(first(), Way::Queue, b"main");
    let mut rule = standing::rule();
    rule.approvals =
        ROLES.map(|role| crate::settings::RuleApproval { role, people: 1, freshness: JudgeFreshness::Exact }).into();
    standing::keep(&mut d, temper_revision::PROJECT, RULE, rule);
    let compared = partial_comparison(&mut d, HEAD);
    d.keep_review_facts(
        env().wall,
        CHANGE,
        ReviewFacts {
            head: Some(HEAD),
            size: None,
            reviews_complete: true,
            reviewers: Box::new([]),
            unmapped: Box::new([]),
        },
    );
    let reported = owner_short(&mut d, &compared);
    let [sign_off, owner] = owner_things();
    let expected = owner_sign_off(
        CHANGE_QUEUED,
        env().wall,
        &[wait_thing(THING_RULE, u64::from(RULE)), sign_off, wait_thing(THING_ROLE, u64::from(ROLES[0])), owner],
    );
    assert_eq!(wait_report(&reported, CHANGE), Some([expected].as_slice()));
}

#[test]
fn temper_dir_waits_to_read_until_the_queue_update_and_invalidates_a_moved_base() {
    let mut d = fixture(first(), Way::Queue, b"main");
    gather(&mut d, BASE, Status::Failed);
    good_probe(&mut d, BASE);
    let compared = compare(&mut d, BASE, WAYS, true);
    let (effect, evidence) = decision(&compared);
    assert_eq!(effect, Decision::Effect(Effect::Update { head: HEAD, base: BASE }));
    assert_eq!(evidence.expect("update evidence").temper_dir.check, TemperDirCheck::Pending);
    assert!(d.steps.is_empty(), "the probe reads no method file before updating");

    let mut d = fixture(gating(), Way::Turn, b"main");
    gather(&mut d, BASE, Status::Passed);
    good_probe(&mut d, BASE);
    compare(&mut d, BASE, WAYS, true);
    assert_eq!(decision(&good_tree(&mut d)).0, Decision::Ready);
    let row = d.changes.get_mut(&CHANGE).expect("ready change");
    row.change.state = first();
    row.change.way = Way::Queue;
    gather(&mut d, MOVED, Status::Passed);
    good_probe(&mut d, MOVED);
    compare(&mut d, MOVED, WAYS, true);
    // The head stayed the same; a pass at the old base cannot authorize this merge.
    let approved = good_tree(&mut d);
    merged(&approved, MOVED, TemperDirCheck::Passed { tree: HEAD, ci: CiEvidence::default() });
}

#[test]
fn temper_dir_landing_repairs_a_charter_with_unknown_settings() {
    const CHARTER: &[u8] = b".temper/charters/careful.md";
    for (way, state) in [(Way::Queue, first()), (Way::Turn, gating())] {
        let mut d = fixture(state, way, b"main");
        d.give_deployment_charters(DeploymentCharters {
            reviewer: None,
            offered: Box::new([CharterRoom {
                name: b"implementer".as_slice().into(),
                bytes: Some(100),
                parts: 8,
                wakes: WakeRoom::UNBOUNDED,
            }]),
            limit: 32,
        });
        gather(&mut d, BASE, Status::Passed);
        directory(&mut d, HEAD, b".temper", b"charters", EntryKind::Directory);
        directory(&mut d, BASE, b".temper", b"charters", EntryKind::Directory);
        compare(&mut d, BASE, CHARTER, true);
        directory(&mut d, HEAD, b".temper/charters", b"careful.md", EntryKind::File);
        let red = file_read(
            &mut d,
            HEAD,
            CHARTER,
            Ok(Answer::File {
                head: HEAD,
                path: CHARTER.into(),
                bytes: b"+++\nsettings = 'careful-impl'\n+++\nFollow the brief.\n".as_slice().into(),
                truncated: false,
            }),
        );
        assert!(!decided(&red));
        // The base's root listing was retained by the coverage probe.
        let checked = file_read(
            &mut d,
            BASE,
            b".temper/charters",
            Ok(Answer::Directory {
                head: BASE,
                path: b".temper/charters".as_slice().into(),
                entries: Box::new([]),
                truncated: false,
            }),
        );
        let why = Repair::TemperDir { head: HEAD };
        assert_eq!(decision(&checked).0, Decision::Delegate(Delegate::Repair(why)));
        let row = d.change(CHANGE).expect("repairing change");
        assert_eq!(row.change.repairs, 1);
        let words = change_words::repair_words(row, why, None, &[], 4096).expect("repair spec words");
        let expected = skein_lib::bytes::concat(&[
            b"temper's check of .temper/ at ",
            &commit_text(&HEAD),
            b":\n.temper/charters/careful.md:2: `settings` names `careful-impl`, which this deployment's settings don't offer\n",
        ]);
        assert!(words.starts_with(&expected), "{words:?}");
    }
}

#[test]
fn temper_dir_failures_wait_for_a_read_and_repair_only_faults_at_the_own_head() {
    let mut d = fixture(gating(), Way::Turn, b"main");
    gather(&mut d, BASE, Status::Failed);
    let pending = file_read(&mut d, HEAD, b".temper", Err(Error::Forbidden));
    assert!(matches!(decision(&pending).0, Decision::Wait { .. }));
    assert_eq!(d.change(CHANGE).expect("waiting change").change.repairs, 0);
    gather(&mut d, BASE, Status::Failed);
    good_probe(&mut d, BASE);
    compare(&mut d, BASE, WAYS, true);
    assert_eq!(decision(&good_tree(&mut d)).0, Decision::Ready);

    for (way, state) in [(Way::Turn, gating()), (Way::Queue, first())] {
        let mut d = fixture(state, way, b"main");
        gather(&mut d, BASE, Status::Passed);
        directory(&mut d, HEAD, b".temper", b"ways.toml", EntryKind::File);
        file_read(&mut d, BASE, b".temper", Err(Error::Missing));
        compare(&mut d, BASE, WAYS, true);
        let fault = offers(&mut d, b"offer = [\"pair\"]\n");
        let why = Repair::TemperDir { head: HEAD };
        assert_eq!(decision(&fault).0, Decision::Delegate(Delegate::Repair(why)));
        let row = d.change(CHANGE).expect("repairing change");
        assert_eq!(row.change.repairs, 1);
        let words = change_words::repair_words(row, why, None, &[], 4096).expect("repair spec words");
        let expected = skein_lib::bytes::concat(&[
            b"temper's check of .temper/ at ",
            &commit_text(&HEAD),
            b":\n.temper/ways.toml:1: `offer` names `pair`, and `.temper/ways/pair.toml` is missing\n",
        ]);
        assert!(words.starts_with(&expected), "{words:?}");
    }

    let mut bounded = fixture(first(), Way::Queue, b"main");
    gather(&mut bounded, BASE, Status::Passed);
    directory(&mut bounded, HEAD, b".temper", b"ways.toml", EntryKind::File);
    file_read(&mut bounded, BASE, b".temper", Err(Error::Missing));
    compare(&mut bounded, BASE, WAYS, true);
    offers(&mut bounded, b"offer = [\"pair\"]\na=0\nb=0\nc=0\nd=0\ne=0\nf=0\ng=0\nh=0\ni=0\nj=0\nk=0\nl=0\nm=0\nn=0\no=0\np=0\nq=0\nr=0\ns=0\nt=0\n");
    let reason = bounded.change(CHANGE).expect("repairing change").temper_dir_fault.as_deref().expect("fault text");
    assert!(reason.ends_with(b"\nand 5 more"));
    let mut breaks = 0_u32;
    for byte in reason {
        if *byte == b'\n' {
            breaks = breaks.saturating_add(1);
        }
    }
    assert_eq!(breaks, 17);

    let mut d = fixture(first(), Way::Queue, b"main");
    d.repositories.get_mut(&REPO).expect("adopted").home = false;
    let mut home = adopted();
    home.provider.repository = 9;
    home.name = b"method".as_slice().into();
    d.repositories.insert(home.provider, Box::new(home)).expect("home beside changed repository");
    gather(&mut d, BASE, Status::Passed);
    directory(&mut d, HEAD, b".temper", b"charters", EntryKind::Directory);
    file_read(&mut d, BASE, b".temper", Err(Error::Missing));
    compare(&mut d, BASE, b".temper/charters/intro.md", true);
    let done = file_read(
        &mut d,
        HEAD,
        b".temper/charters",
        Ok(Answer::Directory {
            head: HEAD,
            path: b".temper/charters".as_slice().into(),
            entries: Box::new([]),
            truncated: false,
        }),
    );
    assert_eq!(decision(&done).0, Decision::Delegate(Delegate::Repair(Repair::TemperDir { head: HEAD })));
    assert!(
        d.change(CHANGE)
            .expect("repairing change")
            .temper_dir_fault
            .as_ref()
            .expect("fault words")
            .ends_with(b".temper/charters: a project's ways live in its home repository, org/method")
    );
}

const BASE_FAULT: &[u8] = b"offer = [\"base\"]\n";
const HEAD_FAULT: &[u8] = b"offer = [\"head\"]\n";
const CLEAN_OFFERS: &[u8] = b"offer = [\"pair\"]\n";

fn judge_own_head(
    d: &mut Domain,
    forge: &mut temper_revision::World,
    head: Commit,
    base: Commit,
    unknown: bool,
) -> (Box<[Request]>, Vec<Commit>) {
    let mut requests = gather_head(d, head, base, Status::Passed);
    let mut files = Vec::new();
    for _ in 0_u32..16 {
        if decided(&requests) {
            return (requests, files);
        }
        let (call, op) = fixtures::next_call(d);
        let Op::Read(read) = op else { panic!("judgement only reads, got {op:?}") };
        let answer = if unknown && matches!(read, Read::Compare { before, after } if before == base && after == head) {
            Ok(Answer::Compare { before: base, after: head, changed: 1, files: Box::new([]), ahead: 1, behind: 0 })
        } else {
            // Root listings are coverage probes; the offers file proves which trees were judged.
            if let Read::File { head, ref path, .. } = read
                && path.as_ref() == WAYS
            {
                files.push(head);
            }
            forge.answer_for(REPO, &read)
        };
        requests = fixtures::answer(d, call, answer);
    }
    panic!("check of the own head did not decide");
}

struct OwnTrees {
    forge: temper_revision::World,
    d: Domain,
    head: Commit,
    base: Commit,
}

impl OwnTrees {
    fn new(way: Way, base_faults: bool) -> Self {
        use skein_fake_forge_domain::{api as raw, commit_count};
        let mut forge = temper_revision::World::new(
            33,
            vec![temper_revision::file(b".temper/ways/pair.toml", temper_revision::GOOD)],
        );
        for branch in [b"main".as_slice(), b"temper/51"] {
            forge
                .call(raw::Op::Write(raw::Write::CreateBranch {
                    branch: branch.into(),
                    commit: commit_count(&forge.tip()).unwrap(),
                }))
                .unwrap();
        }
        let base = forge.push(b"main", WAYS, if base_faults { BASE_FAULT } else { CLEAN_OFFERS });
        let head = forge.push(b"temper/51", WAYS, HEAD_FAULT);
        let state = if way == Way::Turn {
            policy::State::Gating { head, asked: Box::new([]) }
        } else {
            policy::State::First { head, ready_since: env().wall }
        };
        let mut d = fixture(state, way, b"main");
        d.changes.get_mut(&CHANGE).unwrap().change.last_head = Some(head);
        Self { forge, d, head, base }
    }

    fn judge(&mut self, unknown: bool) -> (Box<[Request]>, Vec<Commit>) {
        for _ in 0_u32..3 {
            let (requests, reads) = judge_own_head(&mut self.d, &mut self.forge, self.head, self.base, unknown);
            if !reads.is_empty() || decision(&requests).0 != Decision::Ready {
                return (requests, reads);
            }
            // Release rejoins the queue; only the step at the front may merge.
            assert_eq!(self.d.change(CHANGE).unwrap().change.way, Way::Queue);
        }
        panic!("released change did not reach the front of the queue");
    }

    fn mend(&mut self) {
        self.base = self.forge.push(b"main", WAYS, CLEAN_OFFERS);
        self.head = self.forge.push(b"temper/51", WAYS, CLEAN_OFFERS);
        // The updated head has been delivered by the change's writer.
        let name = crate::tiers::name(REPO, b"temper/51");
        domain::record_owned_head(&mut self.d, &env(), &name, self.head, Some(CHANGE), &mut Queue::uncapped());
        self.d.changes.get_mut(&CHANGE).unwrap().change.last_head = Some(self.head);
    }

    fn inherited(&mut self) {
        let (requests, reads) = self.judge(true);
        assert_eq!(reads, [self.head, self.base], "{requests:?}");
        assert_eq!(decision(&requests).0, Decision::Hold(policy::Cause::Failed));
        let row = self.d.change(CHANGE).unwrap();
        let policy::State::Held { hold, .. } = &row.change.state else { panic!("inherited fault should hold") };
        assert_eq!(row.change.repairs, 0);
        assert!(row.temper_dir_fault.is_none());
        assert_eq!(
            hold.words.as_ref(),
            skein_lib::bytes::concat(&[
                b"temper's check of .temper/ at ",
                &commit_text(&self.base),
                b", the tree this change lands on, found faults no change here made; mend the base, then release:\n",
                b".temper/ways.toml:1: `offer` names `base`, and `.temper/ways/base.toml` is missing",
            ])
            .as_ref()
        );
    }
}

#[test]
fn queue_repairs_its_own_fault_only_after_judging_the_base() {
    let mut own = OwnTrees::new(Way::Queue, false);
    let (requests, reads) = own.judge(false);
    assert_eq!(reads, [own.head, own.base]);
    let why = Repair::TemperDir { head: own.head };
    assert_eq!(decision(&requests).0, Decision::Delegate(Delegate::Repair(why)));
    let row = own.d.change(CHANGE).unwrap();
    assert_eq!(row.change.repairs, 1);
    let words = change_words::repair_words(row, why, None, &[], 4096).unwrap();
    assert!(words.starts_with(&skein_lib::bytes::concat(&[
        b"temper's check of .temper/ at ",
        &commit_text(&own.head),
        b":\n.temper/ways.toml:1: `offer` names `head`, and `.temper/ways/head.toml` is missing\n",
    ])));
}

#[test]
fn queue_holds_an_inherited_fault_and_rejudges_after_release() {
    let mut own = OwnTrees::new(Way::Queue, true);
    own.inherited();
    outputs(&mut own.d, Event::ReleaseChange { task: CHANGE, release: None });
    own.inherited();
    outputs(&mut own.d, Event::ReleaseChange { task: CHANGE, release: None });
    own.mend();
    let (requests, _) = own.judge(true);
    let (choice, evidence) = decision(&requests);
    assert_eq!(choice, Decision::Effect(Effect::Merge { head: own.head, base: own.base }));
    assert_eq!(
        evidence.unwrap().temper_dir.check,
        TemperDirCheck::Passed { tree: own.head, ci: CiEvidence::default() }
    );
    assert_eq!(own.d.change(CHANGE).unwrap().change.repairs, 0);
}

#[test]
fn before_a_turn_a_change_repairs_its_own_fault_but_holds_an_inherited_one() {
    let mut own = OwnTrees::new(Way::Turn, false);
    let (requests, reads) = own.judge(false);
    assert_eq!(reads, [own.head, own.base]);
    assert_eq!(decision(&requests).0, Decision::Delegate(Delegate::Repair(Repair::TemperDir { head: own.head })));
    assert_eq!(own.d.change(CHANGE).unwrap().change.repairs, 1);
    let mut inherited = OwnTrees::new(Way::Turn, true);
    inherited.inherited();
    outputs(&mut inherited.d, Event::ReleaseChange { task: CHANGE, release: None });
    inherited.inherited();
    outputs(&mut inherited.d, Event::ReleaseChange { task: CHANGE, release: None });
    inherited.mend();
    let (requests, reads) = inherited.judge(true);
    assert_eq!(reads, [inherited.head]);
    assert_eq!(decision(&requests).0, Decision::Ready);
    assert_eq!(inherited.d.change(CHANGE).unwrap().change.repairs, 0);
}

const CI: &[u8] = b".temper/ci.toml";
const GOOD_CI: &[u8] = b"format = 1\n";

fn ci_roots(d: &mut Domain, base_ci: bool, head_ci: bool) {
    for (at, holds_ci) in [(HEAD, head_ci), (BASE, base_ci)] {
        if holds_ci {
            directory(d, at, b".temper", b"ci.toml", EntryKind::File);
        } else {
            file_read(d, at, b".temper", Err(Error::Missing));
        }
    }
}

fn read_ci_file(d: &mut Domain) -> Box<[Request]> {
    file_read(d, HEAD, CI, Ok(Answer::File { head: HEAD, path: CI.into(), bytes: GOOD_CI.into(), truncated: false }));
    let path = b".forgejo/workflows";
    file_read(
        d,
        HEAD,
        path,
        Ok(Answer::Directory { head: HEAD, path: path.as_slice().into(), entries: Box::default(), truncated: false }),
    )
}

fn owner_check(requests: &[Request]) -> (Token, TemperDirCheck) {
    for request in requests {
        if let Request::Reviewed { evidence, temper_dir: Some(owner), .. } = request {
            return (*owner, evidence.temper_dir.check);
        }
    }
    panic!("the check must ask for owner sign-off: {requests:?}");
}

#[test]
fn methodless_ci_changes_wait_for_an_owner_even_with_sign_off_off() {
    for (base_ci, head_ci, path, whole) in [
        (false, true, CI, true),
        (true, true, CI, true),
        (true, false, CI, true),
        (true, false, b"config/ci.toml", true),
        (false, true, b"src/other", false),
        (true, false, b"src/other", false),
        (true, true, b".temper/hooks/close", false),
    ] {
        let mut d = fixture(first(), Way::Queue, b"main");
        d.repositories.get_mut(&REPO).expect("adopted").home = false;
        gather(&mut d, BASE, Status::Passed);
        ci_roots(&mut d, base_ci, head_ci);
        let mut requests = compare(&mut d, BASE, path, whole);
        if head_ci {
            requests = read_ci_file(&mut d);
        }
        let expected = TemperDirCheck::Passed { tree: HEAD, ci: CiEvidence { touched: true, present: head_ci } };
        let (owner, evidence) = owner_check(&requests);
        assert_eq!(evidence, expected);
        let mut out = Queue::uncapped();
        d.temper_dir_reviewed(
            &env(),
            owner,
            &[Reviewer {
                person: 8,
                role: jig_domain_people::Role::Owner.number(),
                head: HEAD,
                verdict: skein_forge::api::Verdict::Approve,
                at: env().wall,
            }],
            &mut out,
        );
        merged(&out.into_boxed(), BASE, expected);
    }
}

#[test]
fn the_playground_repairs_a_ci_addition_but_allows_its_removal() {
    for (base_ci, head_ci) in [(false, true), (true, false)] {
        let mut d = fixture(first(), Way::Queue, b"main");
        let mut signers = skein_lib::Map::with_capacity(1);
        signers.insert((5, REPO.forge), Signers::Playground).unwrap();
        d.give_signers(signers);
        gather(&mut d, BASE, Status::Passed);
        ci_roots(&mut d, base_ci, head_ci);
        let compared = compare(&mut d, BASE, CI, true);
        if head_ci {
            let judged = read_ci_file(&mut d);
            assert_eq!(decision(&judged).0, Decision::Delegate(Delegate::Repair(Repair::TemperDir { head: HEAD })));
            let fault = d.change(CHANGE).expect("repairing change").temper_dir_fault.as_deref().expect("fault words");
            assert!(fault.ends_with(b"\n.temper/ci.toml: the playground's forge has no accounts, so no owner can sign a change of it; its gates and tiers stay the project's settings"));
        } else {
            merged(
                &compared,
                BASE,
                TemperDirCheck::Passed { tree: HEAD, ci: CiEvidence { touched: true, present: false } },
            );
        }
    }
}
