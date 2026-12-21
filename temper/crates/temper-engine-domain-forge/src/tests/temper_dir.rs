//! Commit-pinned reads of the change's method.
#![expect(clippy::disallowed_macros, clippy::disallowed_types, reason = "the fake forge's read trace")]

use super::walk::{Pages, Trees, blob, folder};
use super::*;
use fixtures::{BASE, CHANGE, HEAD};
use skein_forge::api::{Answer, Commit, CommitMessage, Entry, EntryKind, Error, Op, Read};
use temper_engine_domain_forge_change::{self as policy, Decision, Delegate, Effect, Repair, Status, Way};

#[path = "temper_dir/goal.rs"]
mod goal;

const MOVED: Commit = [14; 32];
const WAYS: &[u8] = b".temper/ways.toml";
const HOOK: &[u8] = b".temper/hooks/deliver";
pub(super) const FORGE_MODES: [Mode; 2] = [Mode::Fake, Mode::Connected];
const OWNER_ROLE: u32 = jig_domain_people::Role::Owner.number();
const HOME_RULE: &[u8] = b"format = 1\n[[rules]]\n\
    pattern = { segments = ['branch'], last = 'open', value = '' }\n\
    enforce = true\nci = false\nup_to_date = false\n";
pub(super) const SIGN_OFF_ON: &[u8] = b"[landing]\nsign_off = true\n";
pub(super) const SIGN_OFF_OFF: &[u8] = b"[landing]\nsign_off = false\n";

#[test]
fn a_landed_way_with_a_long_line_is_taken_into_the_home_revision() {
    use temper_revision::{GOOD, WAYS, World, file};

    let mut body = format!("line = '{}'\n", "x".repeat(300)).into_bytes();
    body.extend_from_slice(GOOD);
    let mut forge = World::new(1, vec![file(WAYS, &body)]);
    forge.restore_home();
    let tip = forge.tip();
    forge.trigger(Some(tip));
    forge.settle();

    let revision = forge.revision();
    assert_eq!((revision.number, revision.commit, revision.method), (1, Some(tip), true));
    assert!(revision.refused.is_none(), "{:?}", revision.refused);
    let [retained] = revision.files.as_ref() else { panic!("expected one retained file: {revision:?}") };
    assert_eq!(retained.path.as_ref(), WAYS);
    assert_eq!(retained.bytes.as_ref(), body);
}

fn fixture(state: policy::State, way: Way, base: &[u8]) -> Domain {
    let mut d = fixtures::adopted_domain();
    outputs(&mut d, Event::Restore { record: Stored::Change(Box::new(change_at(state, way, base))) });
    standing::keep(&mut d, 5, 1, standing::rule());
    d
}

fn change_at(state: policy::State, way: Way, base: &[u8]) -> ChangeRow {
    let mut row = fixtures::opening_row();
    row.base = Box::from(base);
    row.pull = Some(1);
    row.pending = None;
    row.effect = policy::EffectResult::None;
    row.change.state = state;
    row.change.ready_since = Some(env().wall);
    row.change.way = way;
    row
}

pub(super) fn on_forge(d: &mut Domain, mode: Mode) {
    d.configured.get_mut(&REPO.forge).expect("configured forge").mode = mode;
}

pub(super) fn turn_off_sign_off(d: &mut Domain) {
    d.landing
        .settings
        .insert(
            temper_revision::PROJECT,
            crate::settings::ProjectLanding { temper_dir_sign_off: false, ..Default::default() },
        )
        .unwrap();
}

// Model the root returning a sign-off already recorded on this head.
fn reviewed(d: &mut Domain, owner: Token, reviews: (&[Reviewer], Option<SignOff>), out: &mut Queue<Request>) {
    let environment = env();
    d.temper_dir_reviewed(&environment, owner, reviews, out);
    judge_ready(d, &environment, out);
}

fn ready_after_owner_signed(d: &mut Domain, requests: &[Request], head: Commit) -> Box<[Request]> {
    let (review, _) = owner_check(requests);
    let signed = SignOff { person: SIGNER, head, at: env().wall };
    d.changes.get_mut(&CHANGE).unwrap().owner_signed = Some(signed);
    let mut out = Queue::uncapped();
    reviewed(d, review, (&[], Some(signed)), &mut out);
    collected(out)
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
                Ok(Answer::Compare { base: None, before, after, ahead: 1, behind: 0, changed: 0, files: Box::new([]) }),
            );
        } else {
            assert_eq!(op, Op::Read(Read::Reviews { number: 1, page: 1, skip: 0 }));
            return fixtures::answer(d, call, Ok(Answer::Reviews { reviews: Box::new([]), more: false, cut: false }));
        }
    }
    panic!("gather reaches reviews");
}

fn walk_change(d: &mut Domain, base: Commit, path: &[u8], whole: bool) -> Box<[Request]> {
    let mut trees = Trees::new();
    trees.put(base, Box::new([]));
    let root = nest(&mut trees, path, 1);
    trees.put(HEAD, Box::new([root]));
    tree_reads(d, base, &trees, whole).0
}

pub(super) fn nest(trees: &mut Trees, path: &[u8], id: u8) -> skein_forge::api::TreeEntry {
    if let Some(i) = skein_lib::bytes::find(path, b"/") {
        let (name, tail) = (&path[..i], &path[i.saturating_add(1)..]);
        let child = nest(trees, tail, id);
        folder(name, trees.intern(Box::new([child])))
    } else {
        blob(path, id, 0o100_644)
    }
}

fn tree_reads(d: &mut Domain, base: Commit, trees: &Trees, whole: bool) -> (Box<[Request]>, Vec<Read>) {
    let mut trace = Vec::new();
    for _ in 0_u32..16 {
        let (call, op) = fixtures::next_call(d);
        let Op::Read(read) = op else { panic!("tree read, got {op:?}") };
        if let Read::Compare { before, after } = read {
            assert_eq!((before, after), (base, HEAD));
            fixtures::answer(d, call, Err(Error::Forbidden));
            continue;
        }
        let result = if whole {
            Ok(trees.answer(&read, Pages::Whole))
        } else {
            assert_eq!(read, Read::Tree { object: base, page: 1 });
            Err(Error::TooLarge(skein_forge::api::Excess::unnamed()))
        };
        trace.push(read);
        let requests = fixtures::answer(d, call, result);
        if !fixtures::walking_paths(d) {
            return (requests, trace);
        }
    }
    panic!("fixture walk did not finish");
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

fn base_fixture(state: policy::State, way: Way) -> Domain {
    let mut d = domain();
    outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
    outputs(&mut d, Event::Restore { record: Stored::Change(Box::new(change_at(state, way, MAIN))) });
    outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    outputs(&mut d, Event::CatchUp);
    fixtures::connect(&mut d);
    d
}

fn revision_read(d: &mut Domain, commit: Commit, name: &[u8], answer: Answer) -> Box<[Request]> {
    // Let the same connector drain any wakes due before a home read.
    for _ in 0_u32..8 {
        for request in &ready(d) {
            if let Request::Call { call, op, repository } = request {
                assert_eq!(*repository, REPO);
                if let Op::Read(Read::Branch { branch }) = op {
                    assert_eq!((branch.as_ref(), name), (MAIN, b".temper".as_slice()));
                    fixtures::answer(d, *call, Ok(Answer::Commit(commit)));
                } else {
                    assert!(
                        matches!(op, Op::Read(Read::File { head, path, .. }) if *head == commit && path.as_ref() == name),
                        "{op:?}"
                    );
                    return fixtures::answer(d, *call, Ok(answer));
                }
            }
        }
    }
    panic!("a revision read for {name:?}");
}

pub(super) fn take_landing_file(d: &mut Domain, commit: Commit, landing: &[u8]) -> Box<[Request]> {
    let body = skein_lib::bytes::concat(&[HOME_RULE, landing]);
    take_landing_document(d, commit, &body)
}

pub(super) fn take_landing_document(d: &mut Domain, commit: Commit, body: &[u8]) -> Box<[Request]> {
    use temper_protocol_temper_dir::LANDING_TOML;

    if !d.temper_revisions.has_pending_read() {
        crate::temper_revision::landed(d, &env(), REPO, MAIN, Some(commit));
    }
    let root = b".temper";
    revision_read(
        d,
        commit,
        root,
        Answer::Directory {
            head: commit,
            path: root.as_slice().into(),
            entries: Box::new([Entry { name: b"landing.toml".as_slice().into(), kind: EntryKind::File }]),
            truncated: false,
        },
    );
    let requests = revision_read(
        d,
        commit,
        LANDING_TOML,
        Answer::File { head: commit, path: LANDING_TOML.into(), bytes: body.into(), truncated: false },
    );
    assert!(matches!(d.temper_revision(temper_revision::PROJECT), Some(row) if row.commit == Some(commit)));
    requests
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
        if let Request::OwnerApproval { task: CHANGE, until, .. } = request {
            return (Decision::Wait { until: Some(*until) }, None);
        }
        if let Request::ChangeDecision { task: CHANGE, decision, evidence, .. } = request {
            return (decision.clone(), evidence.as_ref());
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
        (b"src/main.rs".as_slice(), false, TemperDirCheck::Passed { tree: HEAD, ci: CiEvidence::default() }),
        (WAYS, true, TemperDirCheck::Passed { tree: HEAD, ci: CiEvidence::default() }),
    ] {
        let mut d = fixture(first(), Way::Queue, b"main");
        gather(&mut d, BASE, Status::Passed);
        let done = if !whole {
            file_read(&mut d, HEAD, b".temper", Err(Error::Missing));
            directory(&mut d, BASE, b".temper", b"ways.toml", EntryKind::File);
            let requests = walk_change(&mut d, BASE, path, whole);
            ready_after_owner_signed(&mut d, &requests, HEAD)
        } else if path == WAYS {
            good_probe(&mut d, BASE);
            walk_change(&mut d, BASE, path, whole);
            let requests = good_tree(&mut d);
            ready_after_owner_signed(&mut d, &requests, HEAD)
        } else {
            good_probe(&mut d, BASE);
            walk_change(&mut d, BASE, path, whole)
        };
        merged(&done, BASE, expected);
        assert!(d.steps.is_empty());
    }
    // A source edit is uncovered even if both endpoints have unchanged hooks.
    for hooks in [false, true] {
        let mut d = fixture(first(), Way::Queue, b"main");
        gather(&mut d, BASE, Status::Passed);
        let done = if hooks {
            for tip in [HEAD, BASE] {
                directory(&mut d, tip, b".temper", b"hooks", EntryKind::Directory);
            }
            let mut trees = Trees::new();
            let temper = nest(&mut trees, HOOK, 1);
            let source = nest(&mut trees, b"src/main.rs", 2);
            trees.put(BASE, Box::new([temper.clone()]));
            trees.put(HEAD, Box::new([temper, source]));
            tree_reads(&mut d, BASE, &trees, true).0
        } else {
            file_read(&mut d, HEAD, b".temper", Err(Error::Missing));
            file_read(&mut d, BASE, b".temper", Err(Error::Missing))
        };
        merged(&done, BASE, TemperDirCheck::Uncovered);
        assert!(d.steps.is_empty());
    }
    let mut d = fixture(first(), Way::Queue, b"goal");
    let done = gather(&mut d, BASE, Status::Passed);
    merged(&done, BASE, TemperDirCheck::Uncovered);
    assert!(d.steps.is_empty(), "another branch doesn't need a walk");
}

#[test]
fn an_incomplete_walk_waits_for_the_owner_with_temper_at_either_tip() {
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
        let (owner, evidence) = review.expect("known presence and an incomplete walk require mapped reviews");
        assert_eq!(evidence.temper_dir, TemperDirEvidence { check: TemperDirCheck::Uncovered, sign_off: true });
        let mut out = Queue::uncapped();
        reviewed(&mut d, owner, (&[], None), &mut out);
        let requests = collected(out);
        assert!(matches!(decision(&requests).0, Decision::Wait { .. }));
        assert_owner_wait(&requests, b"more than temper could read through, so it may touch .temper/");
        assert!(d.temper_dir_owner_short(d.change(CHANGE).expect("fixture change")));
    }
}

fn partial_comparison(d: &mut Domain, present: Commit) -> Box<[Request]> {
    gather(d, BASE, Status::Passed);
    for tip in [HEAD, BASE] {
        if tip == present {
            directory(d, tip, b".temper", b"hooks", EntryKind::Directory);
        } else {
            file_read(d, tip, b".temper", Err(Error::Missing));
        }
    }
    walk_change(d, BASE, b"src/main.rs", false)
}

fn owner_short(d: &mut Domain, requests: &[Request]) -> Box<[Request]> {
    let (owner, _) = owner_check(requests);
    let mut out = Queue::uncapped();
    reviewed(d, owner, (&[], None), &mut out);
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
    const ROLES: [u32; 3] = [1, 2, 3]; // More distinct roles than fit alongside both sign-offs and the owner.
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
    let compared = walk_change(&mut d, BASE, WAYS, true);
    let (effect, evidence) = decision(&compared);
    assert_eq!(effect, Decision::Effect(Effect::Update { head: HEAD, base: BASE }));
    assert_eq!(evidence.expect("update evidence").temper_dir.check, TemperDirCheck::Pending);
    assert!(d.steps.is_empty(), "the probe reads no method file before updating");

    let mut d = fixture(gating(), Way::Turn, b"main");
    gather(&mut d, BASE, Status::Passed);
    good_probe(&mut d, BASE);
    walk_change(&mut d, BASE, WAYS, true);
    let requests = good_tree(&mut d);
    assert_eq!(decision(&ready_after_owner_signed(&mut d, &requests, HEAD)).0, Decision::Ready);
    let row = d.changes.get_mut(&CHANGE).expect("ready change");
    row.change.state = first();
    row.change.way = Way::Queue;
    gather(&mut d, MOVED, Status::Passed);
    good_probe(&mut d, MOVED);
    walk_change(&mut d, MOVED, WAYS, true);
    // The head stayed the same; a pass at the old base cannot authorize this merge.
    let requests = good_tree(&mut d);
    let approved = ready_after_owner_signed(&mut d, &requests, HEAD);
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
        walk_change(&mut d, BASE, CHARTER, true);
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
        assert_eq!(decision(&checked).0, Decision::Delegate(Delegate::Repair(why.clone())));
        let row = d.change(CHANGE).expect("repairing change");
        assert_eq!(row.change.repairs, 1);
        let words = change_words::repair_words(row, &why, None, &[], 4096).expect("repair spec words");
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
    const MISSING_WAY: &[u8] = b".temper/ways.toml:1: `offer` names `pair`, and `.temper/ways/pair.toml` is missing";
    let mut d = fixture(gating(), Way::Turn, b"main");
    gather(&mut d, BASE, Status::Failed);
    let pending = file_read(&mut d, HEAD, b".temper", Err(Error::Forbidden));
    assert!(matches!(decision(&pending).0, Decision::Wait { .. }));
    assert_eq!(d.change(CHANGE).expect("waiting change").change.repairs, 0);
    gather(&mut d, BASE, Status::Failed);
    good_probe(&mut d, BASE);
    walk_change(&mut d, BASE, WAYS, true);
    let requests = good_tree(&mut d);
    assert_eq!(decision(&ready_after_owner_signed(&mut d, &requests, HEAD)).0, Decision::Ready);

    for (way, state, method, diagnostic) in [
        (Way::Turn, gating(), CLEAN_OFFERS, MISSING_WAY),
        (Way::Queue, first(), CLEAN_OFFERS, MISSING_WAY),
        (Way::Queue, first(), b"format = 99\noffer = [\"pair\"]\n", b".temper/ways.toml:1: format 99"),
    ] {
        let mut d = fixture(state, way, b"main");
        gather(&mut d, BASE, Status::Passed);
        directory(&mut d, HEAD, b".temper", b"ways.toml", EntryKind::File);
        file_read(&mut d, BASE, b".temper", Err(Error::Missing));
        walk_change(&mut d, BASE, WAYS, true);
        let fault = offers(&mut d, method);
        let why = Repair::TemperDir { head: HEAD };
        assert_eq!(decision(&fault).0, Decision::Delegate(Delegate::Repair(why.clone())));
        let row = d.change(CHANGE).expect("repairing change");
        assert!(matches!(&row.change.state, policy::State::Repairing { why: stored, .. } if *stored == why));
        assert_eq!(row.change.repairs, 1);
        let stored = row.temper_dir_fault.as_deref().expect("retained fault");
        let expected =
            skein_lib::bytes::concat(&[b"temper's check of .temper/ at ", &commit_text(&HEAD), b":\n", diagnostic]);
        assert!(stored.starts_with(&expected), "{}", String::from_utf8_lossy(stored));
        let words = change_words::repair_words(row, &why, None, &[], 4096).expect("repair spec words");
        assert!(
            words.strip_prefix(stored).expect("repair carries the fault words").starts_with(b"\nRepair these faults.")
        );
    }

    let mut bounded = fixture(first(), Way::Queue, b"main");
    gather(&mut bounded, BASE, Status::Passed);
    directory(&mut bounded, HEAD, b".temper", b"ways.toml", EntryKind::File);
    file_read(&mut bounded, BASE, b".temper", Err(Error::Missing));
    walk_change(&mut bounded, BASE, WAYS, true);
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
    standing::home_beside(&mut d);
    standing::keep(&mut d, 5, 1, standing::rule());
    gather(&mut d, BASE, Status::Passed);
    directory(&mut d, HEAD, b".temper", b"charters", EntryKind::Directory);
    file_read(&mut d, BASE, b".temper", Err(Error::Missing));
    walk_change(&mut d, BASE, b".temper/charters/intro.md", true);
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

pub(super) const LONG_WAY: &[u8] = b".temper/ways/hand-it-over.toml";
pub(super) const LONG_LINE_FAULT: &[u8] = b".temper/ways/hand-it-over.toml:1: `line` is 161 bytes; at most 160";
// The way file's `line` limit and one byte past it.
const LINE_LIMIT: usize = 160;
const LONG_LINE: usize = LINE_LIMIT + 1;
const MAIN: &[u8] = b"main";
const OWN_BRANCH: &[u8] = b"temper/51";
const PAIR_WAY: &[u8] = b".temper/ways/pair.toml";
// Enough for both tips' probes, tree walk and full readings in the fixture.
const OWN_HEAD_READ_STEPS: u32 = 32;

fn way_line(length: usize, headline: &str) -> Vec<u8> {
    format!(
        "line = '{}'\nheadline = '{headline}'\nstart = 'ask'\n[tasks.ask]\nexecutor = 'person'\n",
        "x".repeat(length)
    )
    .into_bytes()
}

pub(super) fn ways_with_long_lines() -> Vec<skein_fake_forge_domain::api::File> {
    use temper_revision::{GOOD, file};
    let long = way_line(LONG_LINE, "A way");
    vec![
        file(LONG_WAY, &long),
        // A second long line ensures a repair's words omit untouched files.
        file(b".temper/ways/left-alone.toml", &long),
        file(PAIR_WAY, GOOD),
        file(WAYS, CLEAN_OFFERS),
    ]
}

pub(super) fn edited_long_way() -> Vec<u8> {
    way_line(LONG_LINE, "Hand it over")
}

fn judge_own_head(
    d: &mut Domain,
    forge: &mut temper_revision::World,
    head: Commit,
    base: Commit,
    unknown: bool,
) -> (Box<[Request]>, Vec<Commit>) {
    let mut requests = gather_head(d, head, base, Status::Passed);
    let mut files = Vec::new();
    for _ in 0..OWN_HEAD_READ_STEPS {
        if owner_review(&requests).is_some() {
            requests = ready_after_owner_signed(d, &requests, head);
        }
        if decided(&requests) {
            return (requests, files);
        }
        let (call, op) = fixtures::next_call(d);
        let Op::Read(read) = op else { panic!("judgement only reads, got {op:?}") };
        let answer = if unknown && matches!(read, Read::Tree { object, .. } if object == base) {
            Err(Error::TooLarge(skein_forge::api::Excess::unnamed()))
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
        let mut forge = own_branches(vec![temper_revision::file(PAIR_WAY, temper_revision::GOOD)]);
        let base = forge.push(MAIN, WAYS, if base_faults { BASE_FAULT } else { CLEAN_OFFERS });
        let head = forge.push(OWN_BRANCH, WAYS, HEAD_FAULT);
        Self::at_tips(way, forge, head, base)
    }

    fn editing_another_way(way: Way) -> Self {
        Self::with_long_lines(way, PAIR_WAY, &way_line(LINE_LIMIT, "Work in pairs"))
    }

    fn with_long_lines(way: Way, path: &[u8], bytes: &[u8]) -> Self {
        let mut forge = own_branches(ways_with_long_lines());
        let base = forge.branch_tip(MAIN);
        let head = forge.push(OWN_BRANCH, path, bytes);
        Self::at_tips(way, forge, head, base)
    }

    fn at_tips(way: Way, forge: temper_revision::World, head: Commit, base: Commit) -> Self {
        let state = if way == Way::Turn {
            policy::State::Gating { head, asked: Box::new([]) }
        } else {
            policy::State::First { head, ready_since: env().wall }
        };
        let mut d = fixture(state, way, MAIN);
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

fn own_branches(files: Vec<skein_fake_forge_domain::api::File>) -> temper_revision::World {
    use skein_fake_forge_domain::{api as raw, commit_count};
    let mut forge = temper_revision::World::new(33, files);
    for branch in [MAIN, OWN_BRANCH] {
        forge
            .call(raw::Op::Write(raw::Write::CreateBranch {
                branch: branch.into(),
                commit: commit_count(&forge.tip()).unwrap(),
            }))
            .unwrap();
    }
    forge
}

fn assert_long_line_merge(mut own: OwnTrees) {
    let (requests, reads) = own.judge(false);
    assert_eq!(reads, [own.head, own.base], "rejudge without rereading files");
    let (effect, evidence) = decision(&requests);
    assert_eq!(effect, Decision::Effect(Effect::Merge { head: own.head, base: own.base }));
    let evidence = evidence.expect("merge evidence");
    assert_eq!((evidence.head, evidence.base_tip), (Some(own.head), own.base));
    assert_eq!(evidence.temper_dir.check, TemperDirCheck::Passed { tree: own.head, ci: CiEvidence::default() });
    assert_eq!(own.d.change(CHANGE).unwrap().change.repairs, 0);
}

#[test]
fn queue_lands_a_way_edit_beside_untouched_long_lines() {
    assert_long_line_merge(OwnTrees::editing_another_way(Way::Queue));
}

#[test]
fn queue_lands_a_way_line_cut_to_the_limit() {
    assert_long_line_merge(OwnTrees::with_long_lines(Way::Queue, LONG_WAY, &way_line(LINE_LIMIT, "A way")));
}

fn assert_only_the_written_long_line_repairs(mut own: OwnTrees) {
    let (requests, reads) = own.judge(false);
    assert_eq!(reads, [own.head, own.base]);
    assert_eq!(decision(&requests).0, Decision::Delegate(Delegate::Repair(Repair::TemperDir { head: own.head })));
    let row = own.d.change(CHANGE).unwrap();
    assert_eq!(row.change.repairs, 1);
    assert_eq!(
        row.temper_dir_fault.as_deref().expect("repair account"),
        skein_lib::bytes::concat(&[
            b"temper's check of .temper/ at ",
            &commit_text(&own.head),
            b":\n",
            LONG_LINE_FAULT
        ])
        .as_ref()
    );
}

#[test]
fn queue_repairs_a_long_line_even_when_only_other_keys_change() {
    assert_only_the_written_long_line_repairs(OwnTrees::with_long_lines(Way::Queue, LONG_WAY, &edited_long_way()));
}

#[test]
fn a_member_with_untouched_long_lines_is_ready_to_join() {
    let mut own = OwnTrees::editing_another_way(Way::Turn);
    let (requests, reads) = own.judge(false);
    assert_eq!(reads, [own.head, own.base]);
    assert_eq!(decision(&requests).0, Decision::Ready);
    assert_eq!(own.d.change(CHANGE).unwrap().change.repairs, 0);
}

#[test]
fn before_joining_a_member_repairs_only_its_written_long_line() {
    assert_only_the_written_long_line_repairs(OwnTrees::with_long_lines(Way::Turn, LONG_WAY, &edited_long_way()));
}

#[test]
fn queue_repairs_its_own_fault_only_after_judging_the_base() {
    let mut own = OwnTrees::new(Way::Queue, false);
    let (requests, reads) = own.judge(false);
    assert_eq!(reads, [own.head, own.base]);
    let why = Repair::TemperDir { head: own.head };
    assert_eq!(decision(&requests).0, Decision::Delegate(Delegate::Repair(why.clone())));
    let row = own.d.change(CHANGE).unwrap();
    assert_eq!(row.change.repairs, 1);
    let words = change_words::repair_words(row, &why, None, &[], 4096).unwrap();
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

fn large_ci_trees(base_ci: bool, head_ci: bool, path: &[u8]) -> Trees {
    let mut trees = Trees::new();
    let hooks = trees.intern(Box::new([blob(b"finish", 1, 0o100_644)]));
    for (tip, holds) in [(BASE, base_ci), (HEAD, head_ci)] {
        let mut temper = vec![folder(b"hooks", hooks)];
        if holds {
            let id = if tip == HEAD && path == CI { 3 } else { 2 };
            temper.push(blob(b"ci.toml", id, 0o100_644));
        }
        let mut src = Vec::new();
        for n in 0_u32..547 {
            src.push(blob(format!("file{n:03}").as_bytes(), if tip == BASE { 1 } else { 2 }, 0o100_644));
        }
        let mut root = vec![
            folder(b".temper", trees.intern(temper.into_boxed_slice())),
            folder(b"src", trees.intern(src.into_boxed_slice())),
        ];
        if tip == HEAD && path == b"config/ci.toml" {
            root.push(nest(&mut trees, path, 2));
        }
        trees.put(tip, root.into_boxed_slice());
    }
    trees
}

#[test]
fn the_rule_budget_does_not_spend_temper_completeness() {
    for (reads, temper_whole) in [(6, true), (5, false)] {
        let mut d = fixture(first(), Way::Queue, b"main");
        standing::hold_way_path_rule(&mut d, b"docs/**");
        let mut trees = Trees::new();
        for (tip, mode_change) in [(BASE, 1_u8), (HEAD, 2_u8)] {
            let hooks = trees.intern(Box::new([blob(b"finish", mode_change, 0o100_644)]));
            let dot = trees.intern(Box::new([folder(b"hooks", hooks), blob(b"ci.toml", 3, 0o100_644)]));
            let docs = nest(&mut trees, b"docs/a.md", mode_change);
            trees.put(tip, Box::new([folder(b".temper", dot), docs]));
        }
        // Choose the walk's configured budget when the review page starts it.
        let mut clock = env();
        clock.limits.tree_reads = reads;
        let row = d.change(CHANGE).expect("change");
        let pull = skein_forge::api::Pull { base: row.base.clone(), ..fixtures::open_pull() };
        fixtures::step_change(&mut d);
        fixtures::answer_next(&mut d, Ok(Answer::Commit(HEAD)));
        fixtures::answer_next(&mut d, Ok(Answer::Commit(BASE)));
        fixtures::answer_next(&mut d, Ok(Answer::Pull(pull)));
        fixtures::finish_open(&mut d);
        let (call, op) = fixtures::next_at(&mut d, &clock);
        assert_eq!(op, Op::Read(Read::Reviews { number: 1, page: 1, skip: 0 }));
        fixtures::answer_at(
            &mut d,
            &clock,
            call,
            Ok(Answer::Reviews { reviews: Box::new([]), more: false, cut: false }),
        );
        for _ in 0..reads {
            let (call, op) = fixtures::next_at(&mut d, &clock);
            let Op::Read(read @ Read::Tree { .. }) = op else { panic!("tree read, got {op:?}") };
            fixtures::answer_at(&mut d, &clock, call, Ok(trees.answer(&read, Pages::Whole)));
        }
        let requests = ci_roots(&mut d, true, true);
        if temper_whole {
            let requests = ready_after_owner_signed(&mut d, &requests, HEAD);
            merged(&requests, BASE, TemperDirCheck::Uncovered);
            assert_eq!(decision(&requests).1.expect("merge evidence").touched, Touched::UNKNOWN);
        } else {
            let requests = read_ci_file(&mut d);
            assert_eq!(
                owner_check(&requests).1,
                TemperDirCheck::Passed { tree: HEAD, ci: CiEvidence { touched: true, present: true } }
            );
            assert_eq!(d.change_touched(CHANGE), Touched::UNKNOWN);
        }
    }
}

#[test]
fn an_exact_kept_merge_base_is_walked_when_the_forge_names_no_base() {
    const KEPT: Commit = [19; 32];
    for (evidence_head, behind, expected) in [(HEAD, 1, KEPT), (BASE, 1, BASE), (HEAD, 0, BASE)] {
        let mut d = fixture(first(), Way::Queue, b"main");
        standing::hold_way_path_rule(&mut d, b"docs/**");
        d.changes.get_mut(&CHANGE).unwrap().checks =
            Some(HeadChecks { head: evidence_head, finish: FinishCheck::Passed, base: Some(KEPT) });
        gather(&mut d, BASE, Status::Failed);
        let (call, op) = fixtures::next_call(&mut d);
        assert_eq!(op, Op::Read(Read::Compare { before: BASE, after: HEAD }));
        fixtures::answer(
            &mut d,
            call,
            Ok(Answer::Compare {
                base: None,
                before: BASE,
                after: HEAD,
                ahead: 1,
                behind,
                changed: 0,
                files: Box::new([]),
            }),
        );
        let (_call, op) = fixtures::next_call(&mut d);
        assert_eq!(op, Op::Read(Read::Tree { object: expected, page: 1 }));
    }
}

#[test]
fn a_failed_walk_does_not_decide_and_the_next_step_walks_again() {
    let mut d = fixture(first(), Way::Queue, b"main");
    gather(&mut d, BASE, Status::Passed);
    ci_roots(&mut d, true, true);
    let (call, op) = fixtures::next_call(&mut d);
    assert_eq!(op, Op::Read(Read::Tree { object: BASE, page: 1 }));
    let requests = fixtures::answer(&mut d, call, Err(Error::Forbidden));
    assert!(matches!(decision(&requests), (Decision::Wait { .. }, None)));
    assert_eq!(d.change_touched(CHANGE), Touched::UNKNOWN);
    assert!(d.steps.is_empty());
    gather(&mut d, BASE, Status::Passed);
    let trees = large_ci_trees(true, true, b"src/file");
    let (requests, roots) = tree_reads(&mut d, BASE, &trees, true);
    assert_eq!(roots.len(), 2);
    merged(&requests, BASE, TemperDirCheck::Uncovered);
}

#[test]
fn a_large_change_outside_temper_does_not_wait_for_an_owner() {
    let mut d = fixture(first(), Way::Queue, b"main");
    gather(&mut d, BASE, Status::Passed);
    ci_roots(&mut d, true, true);
    let trees = large_ci_trees(true, true, b"src/file");
    let (requests, reads) = tree_reads(&mut d, BASE, &trees, true);
    assert_eq!(reads, [Read::Tree { object: BASE, page: 1 }, Read::Tree { object: HEAD, page: 1 }]);
    merged(&requests, BASE, TemperDirCheck::Uncovered);
    assert!(!decision(&requests).1.expect("merge evidence").temper_dir.sign_off);
}

fn ci_roots(d: &mut Domain, base_ci: bool, head_ci: bool) -> Box<[Request]> {
    let mut requests: Box<[Request]> = Box::new([]);
    for (at, holds_ci) in [(HEAD, head_ci), (BASE, base_ci)] {
        requests = if holds_ci {
            directory(d, at, b".temper", b"ci.toml", EntryKind::File)
        } else {
            file_read(d, at, b".temper", Err(Error::Missing))
        };
    }
    requests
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
    let Some(review) = owner_review(requests) else { panic!("the check must ask for owner sign-off: {requests:?}") };
    review
}

fn owner_review(requests: &[Request]) -> Option<(Token, TemperDirCheck)> {
    for request in requests {
        if let Request::Reviewed { evidence, temper_dir: Some(owner), .. } = request {
            return Some((*owner, evidence.temper_dir.check));
        }
    }
    None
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
        standing::home_beside(&mut d);
        standing::keep(&mut d, 5, 1, standing::rule());
        turn_off_sign_off(&mut d);
        gather(&mut d, BASE, Status::Passed);
        ci_roots(&mut d, base_ci, head_ci);
        let trees = large_ci_trees(base_ci, head_ci, path);
        let mut requests = tree_reads(&mut d, BASE, &trees, whole).0;
        if head_ci {
            requests = read_ci_file(&mut d);
        }
        let expected = TemperDirCheck::Passed { tree: HEAD, ci: CiEvidence { touched: true, present: head_ci } };
        let (owner, evidence) = owner_check(&requests);
        assert_eq!(evidence, expected);
        let mut out = Queue::uncapped();
        reviewed(
            &mut d,
            owner,
            (
                &[Reviewer {
                    person: 8,
                    role: jig_domain_people::Role::Owner.number(),
                    head: HEAD,
                    verdict: skein_forge::api::Verdict::Approve,
                    at: env().wall,
                }],
                None,
            ),
            &mut out,
        );
        merged(&out.into_boxed(), BASE, expected);
    }
}

#[test]
fn ci_changes_ask_on_every_forge_with_sign_off_on_or_off() {
    for mode in FORGE_MODES {
        for enabled in [true, false] {
            for (base_ci, head_ci) in [(false, true), (true, true), (true, false)] {
                let mut d = fixture(first(), Way::Queue, b"main");
                on_forge(&mut d, mode);
                if !enabled {
                    turn_off_sign_off(&mut d);
                }
                gather(&mut d, BASE, Status::Passed);
                ci_roots(&mut d, base_ci, head_ci);
                let trees = large_ci_trees(base_ci, head_ci, CI);
                let walked = tree_reads(&mut d, BASE, &trees, true).0;
                let requests = if head_ci { read_ci_file(&mut d) } else { walked };
                let (owner, evidence) = owner_check(&requests);
                assert_eq!(
                    evidence,
                    TemperDirCheck::Passed { tree: HEAD, ci: CiEvidence { touched: true, present: head_ci } }
                );
                let mut out = Queue::uncapped();
                reviewed(&mut d, owner, (&[], None), &mut out);
                let requests = collected(out);
                assert_owner_wait(&requests, b".temper/ci.toml, which decides the project's gates and tiers");
                assert!(d.temper_dir_owner_short(d.change(CHANGE).expect("fixture change")));
            }
        }
    }
}

fn change_temper_dir(d: &mut Domain, path: &[u8]) -> Box<[Request]> {
    gather(d, BASE, Status::Passed);
    if path == WAYS {
        good_probe(d, BASE);
        walk_change(d, BASE, path, true);
        good_tree(d)
    } else {
        directory(d, HEAD, b".temper", b"hooks", EntryKind::Directory);
        let probes = file_read(d, BASE, b".temper", Err(Error::Missing));
        if decided(&probes) { probes } else { walk_change(d, BASE, path, true) }
    }
}

#[test]
fn hooks_and_method_ask_owners_on_every_forge() {
    for mode in FORGE_MODES {
        for (way, state) in [(Way::Queue, first()), (Way::Turn, gating())] {
            for (path, what) in [
                (HOOK, b".temper/: .temper/hooks/deliver".as_slice()),
                (WAYS, b"temper's method in .temper/: .temper/ways.toml"),
            ] {
                let mut d = fixture(state.clone(), way, b"main");
                on_forge(&mut d, mode);
                let requests = change_temper_dir(&mut d, path);
                let (owner, _) = owner_check(&requests);
                let mut out = Queue::uncapped();
                reviewed(&mut d, owner, (&[], None), &mut out);
                assert_owner_wait(&collected(out), what);
                assert!(d.temper_dir_owner_short(d.change(CHANGE).unwrap()));
            }
        }
    }
}

#[test]
fn hooks_and_method_land_unasked_with_sign_off_off() {
    for mode in FORGE_MODES {
        for (path, expected) in [
            (HOOK, TemperDirCheck::Uncovered),
            (WAYS, TemperDirCheck::Passed { tree: HEAD, ci: CiEvidence::default() }),
        ] {
            let mut d = fixture(first(), Way::Queue, b"main");
            on_forge(&mut d, mode);
            turn_off_sign_off(&mut d);
            let requests = change_temper_dir(&mut d, path);
            merged(&requests, BASE, expected);
            for request in &requests {
                assert!(!matches!(request, Request::OwnerApproval { .. }));
            }
        }
    }
}

#[test]
fn a_taken_landing_file_supplies_the_sign_off_for_ways_but_not_ci() {
    const WAYS_WHAT: &[u8] = b"temper's method in .temper/: .temper/ways.toml";
    const CI_WHAT: &[u8] = b".temper/ci.toml, which decides the project's gates and tiers";
    for (landing, enabled) in [(SIGN_OFF_OFF, false), (SIGN_OFF_ON, true), (b"".as_slice(), true)] {
        let mut d = base_fixture(first(), Way::Queue);
        // Make the startup snapshot disagree with the file, including its default.
        if enabled {
            turn_off_sign_off(&mut d);
        }
        take_landing_file(&mut d, MOVED, landing);
        let way = change_temper_dir(&mut d, WAYS);
        if enabled {
            assert_owner_wait(&owner_short(&mut d, &way), WAYS_WHAT);
        } else {
            merged(&way, BASE, TemperDirCheck::Passed { tree: HEAD, ci: CiEvidence::default() });
            assert!(d.change(CHANGE).unwrap().owner_ask.is_none());
            assert!(owner_review(&way).is_none());
            for request in &way {
                assert!(!matches!(request, Request::OwnerApproval { .. }));
            }
        }
        let mut d = base_fixture(first(), Way::Queue);
        take_landing_file(&mut d, MOVED, landing);
        let owner = ci_owner_check(&mut d);
        let mut out = Queue::uncapped();
        reviewed(&mut d, owner, (&[], None), &mut out);
        assert_owner_wait(&collected(out), CI_WHAT);
    }
}

#[test]
fn a_kept_uncovered_probe_is_rejudged_when_the_revision_turns_sign_off_on() {
    let mut d = base_fixture(gating(), Way::Turn);
    take_landing_file(&mut d, MOVED, SIGN_OFF_OFF);
    assert_eq!(decision(&change_temper_dir(&mut d, HOOK)).0, Decision::Ready);

    take_landing_file(&mut d, [15; 32], SIGN_OFF_ON);
    assert!(!domain::temper_dir::member_checked(&d, d.change(CHANGE).unwrap()), "recheck before joining a turn");
    // Same pair: the cached tips are still good, but no longer show an uncovered change.
    gather(&mut d, BASE, Status::Passed);
    let walked = walk_change(&mut d, BASE, HOOK, true);
    let requests = owner_short(&mut d, &walked);
    assert_owner_wait(&requests, b".temper/: .temper/hooks/deliver");
}

#[test]
fn a_revision_that_turns_sign_off_off_withdraws_the_unneeded_ask() {
    let mut d = base_fixture(first(), Way::Queue);
    take_landing_file(&mut d, MOVED, SIGN_OFF_ON);
    let owner = change_temper_dir(&mut d, WAYS);
    assert_owner_wait(&owner_short(&mut d, &owner), b"temper's method in .temper/: .temper/ways.toml");
    outputs(
        &mut d,
        Event::OwnerAskLinked {
            change: CHANGE,
            ask: OwnerAsk { task: OWNERS_ASK, revision: 1, head: HEAD, since: env().wall },
        },
    );
    assert!(d.change(CHANGE).unwrap().owner_ask.is_some());

    take_landing_file(&mut d, [15; 32], SIGN_OFF_OFF);
    let requests = gather(&mut d, BASE, Status::Passed);
    withdrawn(&d, &requests, b"the sign-off in force no longer covers its change");
    good_root(&mut d);
    merged(&good_tree(&mut d), BASE, TemperDirCheck::Passed { tree: HEAD, ci: CiEvidence::default() });
}

fn assert_owner_wait(requests: &[Request], expected: &[u8]) {
    let mut found = None;
    for request in requests {
        if let Request::OwnerApproval { task: CHANGE, head: HEAD, what, .. } = request {
            assert!(found.replace(what.as_ref()).is_none(), "one owner ask");
        }
    }
    assert_eq!(found, Some(expected));
}

const OWNERS_ASK: u64 = 81;
const SIGNER: u64 = 8;

fn owner_ask_fixture() -> Domain {
    let mut d = fixture(first(), Way::Queue, b"main");
    let row = d.changes.get_mut(&CHANGE).unwrap();
    row.owner_ask = Some(OwnerAsk { task: OWNERS_ASK, revision: 1, head: HEAD, since: env().wall });
    d
}

fn end_owner_ask(d: &mut Domain, end: OwnerAskEnd) -> Box<[Request]> {
    outputs(d, Event::OwnerAskEnded { change: CHANGE, task: OWNERS_ASK, end })
}

fn signed_in_temper(d: &mut Domain) -> SignOff {
    let at = Wall::from_nanos(42);
    let signed = SignOff { person: SIGNER, head: HEAD, at };
    let requests = end_owner_ask(d, OwnerAskEnd::Approved { by: SIGNER, at });
    for request in &requests {
        if let Request::Save { record: Stored::ChangeHot(row), .. } = request
            && row.task == CHANGE
            && row.owner_signed == Some(signed)
            && row.owner_ask.is_none()
        {
            return signed;
        }
    }
    panic!("the answer saves the signer and clears the ask");
}

fn ci_owner_check(d: &mut Domain) -> Token {
    gather(d, BASE, Status::Passed);
    ci_roots(d, false, true);
    walk_change(d, BASE, CI, true);
    owner_check(&read_ci_file(d)).0
}

#[test]
fn a_temper_answer_signs_only_the_guard_at_its_own_head() {
    const WRITER: u64 = 82;
    let mut d = owner_ask_fixture();
    let signed = signed_in_temper(&mut d);
    let owner = ci_owner_check(&mut d);
    let mut out = Queue::uncapped();
    reviewed(&mut d, owner, (&[], Some(signed)), &mut out);
    let expected = TemperDirCheck::Passed { tree: HEAD, ci: CiEvidence { touched: true, present: true } };
    let requested = collected(out);
    merged(&requested, BASE, expected);
    let evidence = decision(&requested).1.unwrap();
    let judge = |d: &Domain, signer| d.judge_landing(5, 5, 0, CHANGE, HEAD, evidence, (&[], signer));
    assert_eq!(judge(&d, Some(signed)), Some(JudgeVerdict::Met));
    assert_eq!(d.landing_sign_offs(CHANGE, HEAD, evidence, (&[], Some(signed))).as_ref(), &[signed]);
    assert_eq!(judge(&d, None), Some(JudgeVerdict::Wait), "a former owner supplies no eligible sign-off");
    assert!(d.landing_sign_offs(CHANGE, HEAD, evidence, (&[], None)).is_empty());

    d.changes.get_mut(&CHANGE).unwrap().change.clean = Box::new([HEAD]);
    let moved = ChangeEvidence {
        head: Some(MOVED),
        temper_dir: TemperDirEvidence {
            check: TemperDirCheck::Passed { tree: MOVED, ci: CiEvidence { touched: true, present: true } },
            ..evidence.temper_dir
        },
        ..evidence.clone()
    };
    assert_eq!(d.judge_landing(5, 5, 0, CHANGE, MOVED, &moved, (&[], Some(signed))), Some(JudgeVerdict::Wait));

    let mut rule = standing::rule();
    rule.approvals = Box::new([crate::settings::RuleApproval {
        role: jig_domain_people::Role::Owner.number(),
        people: 1,
        freshness: JudgeFreshness::Clean,
    }]);
    standing::keep(&mut d, 5, 1, rule);
    assert_eq!(judge(&d, Some(signed)), Some(JudgeVerdict::Wait), "a rule's owner approval still needs the forge");

    // Record a delegate's push at the next head without landing the old one.
    let row = d.changes.get_mut(&CHANGE).unwrap();
    row.delegate = Some((WRITER, Delegate::Produce));
    let name = crate::tiers::name(REPO, &row.branch);
    outputs(&mut d, Event::Hold { entry: 0, task: CHANGE, resource: name.clone(), from: None });
    outputs(
        &mut d,
        Event::Claim {
            task: WRITER,
            attempt: 1,
            writes: Box::new([name.clone()]),
            designs: Box::new([]),
            holders: Box::new([CHANGE]),
        },
    );
    fixtures::admit_push(&mut d, &name, WRITER, 1, Some(HEAD), MOVED);
    outputs(&mut d, Event::Answered { task: WRITER, attempt: 1, pushed: Box::new([(name, MOVED, true)]) });
    let row = d.change(CHANGE).unwrap();
    assert_eq!(row.change.last_head, Some(MOVED));
    assert!(row.owner_signed.is_none(), "accepting a new head clears the old sign-off");
}

#[test]
fn a_forge_owner_request_wins_over_the_temper_approval() {
    let mut d = owner_ask_fixture();
    let signed = signed_in_temper(&mut d);
    let owner = ci_owner_check(&mut d);
    let requested = Reviewer {
        person: SIGNER + 1,
        role: jig_domain_people::Role::Owner.number(),
        head: HEAD,
        verdict: skein_forge::api::Verdict::RequestChanges,
        at: Wall::from_nanos(51),
    };
    let mut out = Queue::uncapped();
    reviewed(&mut d, owner, (&[requested], Some(signed)), &mut out);
    assert_eq!(decision(&collected(out)).0, Decision::Delegate(Delegate::Repair(Repair::Review { head: HEAD })));
}

#[test]
fn a_declined_owner_ask_repairs_with_the_admitted_words() {
    const NO_REASON_WORDS: &str = "Its person declared failure without a reason.";
    const LAST_WHOLE: usize = OWNER_WORDS - 1;
    let long = "界".repeat(1_500);
    for (words, expected) in
        [(long.as_bytes(), &long.as_bytes()[..LAST_WHOLE]), (NO_REASON_WORDS.as_bytes(), NO_REASON_WORDS.as_bytes())]
    {
        let mut d = owner_ask_fixture();
        end_owner_ask(&mut d, OwnerAskEnd::Declined { words: words.into() });
        let requests = gather(&mut d, BASE, Status::Passed);
        let repair = Repair::Owner { head: HEAD };
        assert_eq!(decision(&requests).0, Decision::Delegate(Delegate::Repair(repair.clone())));
        let row = d.change(CHANGE).unwrap();
        assert_eq!(row.owner_words.as_deref(), Some(expected));
        assert!(row.owner_ask.is_none());
        let brief = change_words::repair_words(row, &repair, None, &[], 8192).unwrap();
        assert!(skein_lib::bytes::find(&brief, expected).is_some());
    }
}

#[test]
fn a_declined_rule_approval_keeps_only_whole_characters_within_4096_bytes() {
    let mut d = owner_ask_fixture();
    let row = d.changes.get_mut(&CHANGE).unwrap();
    row.direct = true;
    let ask = row.owner_ask.take().unwrap();
    let key = ApprovalKey { scope: 1, rule: 2, role: 1 };
    row.direct_approvals = Some(Box::new(DirectApprovals {
        head: HEAD,
        asks: Box::new([RuleApprovalAsk { key, ask }]),
        ..DirectApprovals::default()
    }));
    let words = "界".repeat(1_500);
    end_owner_ask(&mut d, OwnerAskEnd::Declined { words: words.as_bytes().into() });
    let row = d.change(CHANGE).unwrap();
    let log = row.direct_approvals.as_ref().unwrap();
    assert!(log.asks.is_empty());
    let refused = log.decline.as_ref().unwrap();
    assert_eq!(refused.key, key);
    assert_eq!(refused.words.as_ref(), &words.as_bytes()[..OWNER_WORDS - 1]);
    assert_eq!(row.change.state, policy::State::Repairing { requested: false, why: Repair::Approval { head: HEAD } });
}

#[test]
fn a_cancelled_owner_ask_does_not_change_the_row() {
    let mut d = owner_ask_fixture();
    let before = d.change(CHANGE).unwrap().clone();
    assert!(end_owner_ask(&mut d, OwnerAskEnd::Cancelled).is_empty());
    assert_eq!(d.change(CHANGE), Some(&before));
}

#[test]
fn the_owners_ask_names_the_hooks_or_first_three_sorted_temper_paths() {
    for (entries, what) in [
        (
            Vec::new().into_boxed_slice(),
            b".temper/: .temper/hooks/deliver".as_slice(),
        ),
        (
            Box::new([blob(b"z", 4, 0o100_644), blob(b"helper", 3, 0o100_644), blob(b"detail", 2, 0o100_644), blob(b"a", 1, 0o100_644)]),
            b"temper's method in .temper/: .temper/charters/a, .temper/charters/detail, .temper/charters/helper and 1 more".as_slice(),
        ),
    ] {
        let mut d = fixture(first(), Way::Queue, b"main");
        gather(&mut d, BASE, Status::Passed);
        let mut trees = Trees::new();
        trees.put(BASE, Box::new([]));
        let method = !entries.is_empty();
        let changed = if method {
            directory(&mut d, HEAD, b".temper", b"charters", EntryKind::Directory);
            let charters = folder(b"charters", trees.intern(entries));
            folder(b".temper", trees.intern(Box::new([charters])))
        } else {
            directory(&mut d, HEAD, b".temper", b"hooks", EntryKind::Directory);
            nest(&mut trees, b".temper/hooks/deliver", 1)
        };
        file_read(&mut d, BASE, b".temper", Err(Error::Missing));
        trees.put(HEAD, Box::new([changed]));
        let mut requests = tree_reads(&mut d, BASE, &trees, true).0;
        if method {
            requests = file_read(&mut d, HEAD, b".temper/charters", Ok(Answer::Directory {
                head: HEAD, path: b".temper/charters".as_slice().into(), entries: Box::new([]), truncated: false,
            }));
        }
        let (owner, _) = owner_check(&requests);
        let mut out = Queue::uncapped();
        reviewed(&mut d, owner, (&[], None), &mut out);
        assert_owner_wait(&collected(out), what);
    }
}

#[test]
fn a_forge_approval_withdraws_the_ask_in_the_merge_decision() {
    let mut d = owner_ask_fixture();
    let owner = ci_owner_check(&mut d);
    let mut out = Queue::uncapped();
    reviewed(
        &mut d,
        owner,
        (
            &[Reviewer {
                person: SIGNER,
                role: 0,
                head: HEAD,
                verdict: skein_forge::api::Verdict::Approve,
                at: env().wall,
            }],
            None,
        ),
        &mut out,
    );
    let requests = collected(out);
    assert!(matches!(decision(&requests).0, Decision::Effect(Effect::Merge { .. })));
    withdrawn(&d, &requests, b"an owner's approval on the forge counted first");
}

fn cancellation(requests: &[Request]) -> Option<&[u8]> {
    for request in requests {
        if let Request::WithdrawOwnerAsk { change: CHANGE, task: OWNERS_ASK, reason } = request {
            return Some(reason.as_ref());
        }
    }
    None
}

fn withdrawn(d: &Domain, requests: &[Request], why: &[u8]) {
    assert!(d.change(CHANGE).unwrap().owner_ask.is_none());
    assert_eq!(cancellation(requests), Some(why));
    for request in requests {
        if let Request::Save { record: Stored::ChangeHot(row), .. } = request
            && row.task == CHANGE
            && row.owner_ask.is_none()
        {
            return;
        }
    }
    panic!("the withdrawal saves the cleared link");
}

#[test]
fn only_the_superseding_change_save_clears_the_ask() {
    for (state, head, base, why) in [
        (policy::State::Checking { head: MOVED }, MOVED, b"main".as_slice(), b"its change has a new head".as_slice()),
        (policy::State::Landed { merge: BASE, since: env().wall }, HEAD, b"main", b"its change landed"),
        (policy::State::Ended, HEAD, b"main", b"its change ended"),
        (first(), HEAD, b"other", b"its change left its landing branch"),
        (
            policy::State::Held { was: Box::new(first()), hold: policy::Hold::new(policy::Cause::Stalled, env().wall) },
            HEAD,
            b"main",
            b"",
        ),
    ] {
        let mut d = owner_ask_fixture();
        let mut row = d.change(CHANGE).unwrap().clone();
        row.change.state = state;
        row.change.last_head = Some(head);
        row.base = base.into();
        let mut out = Queue::uncapped();
        domain::save_change(&mut d, &mut out, row);
        let requests = collected(out);
        if why.is_empty() {
            assert_eq!(d.change(CHANGE).unwrap().owner_ask.unwrap().task, OWNERS_ASK);
            assert_eq!(cancellation(&requests), None);
        } else {
            withdrawn(&d, &requests, why);
        }
    }
}

#[test]
fn a_release_from_no_person_reaches_the_owner_wait_again() {
    let mut d = owner_ask_fixture();
    let owner = ci_owner_check(&mut d);
    reviewed(&mut d, owner, (&[], None), &mut Queue::uncapped());
    let requests = outputs(
        &mut d,
        Event::OwnerAskUnavailable { task: CHANGE, words: Box::from(&b"no person owns the project"[..]) },
    );
    withdrawn(&d, &requests, b"no person owns the project");
    assert!(matches!(d.change(CHANGE).unwrap().change.state, policy::State::Held { .. }));
    outputs(&mut d, Event::ReleaseChange { task: CHANGE, release: None });
    let (owner, _) = owner_check(&gather(&mut d, BASE, Status::Passed));
    let mut out = Queue::uncapped();
    reviewed(&mut d, owner, (&[], None), &mut out);
    assert_owner_wait(&collected(out), b".temper/ci.toml, which decides the project's gates and tiers");
}
