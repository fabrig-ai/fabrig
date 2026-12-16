//! A change's claims at registration and at checked admission (temper/docs/design/domain/finding-proofs.md, 3–4).
use super::*;

mod landings;
use temper_engine_domain_forge_tiers::Format;
use temper_engine_domain_world::tier_runs;
use temper_protocol_worker_wire::v1 as w;

const CHANNEL: Token = Token::new(7);
const PROJECT: u32 = 1;
const READY_TICKS: u32 = 1000;
pub(super) const TEST: &[u8] = b"suite.findings::claimed";
const REVERTED: [u8; 32] = [41; 32];

type ClaimLine<'a> = (u32, Option<&'a [u8]>);

fn fixture(junit_tier: bool, words: &[u8]) -> (World, u64, engine::Assignment) {
    fixture_with_findings(
        fixture_world(junit_tier),
        words,
        Box::new([finding(4, forge_top::FindingKind::Qa), finding(5, forge_top::FindingKind::Feedback)]),
    )
}

fn fixture_world(junit_tier: bool) -> World {
    let mut limits = StoryLimits { spec_bytes: Some(4096), ..StoryLimits::default() };
    if junit_tier {
        limits.tier = Some(tier_runs::Tier::default());
    } else {
        let mut landing = super::landing::go_live::landing(temper_landing_fixtures::Way::Queue);
        landing.repositories[0].gates[0].report = Some(temper_engine_domain_forge_landing::GateReport {
            artifact: b"report".as_slice().into(),
            format: Format::Lines,
            fuzzy: None,
            matched: None,
            rest: None,
        });
        limits.project_landing = Some((PROJECT, landing));
    }
    World::configured_limits(true, true, false, 1000, Gate::default(), None, limits)
}

fn fixture_with_findings(mut world: World, words: &[u8], findings: Box<[Record]>) -> (World, u64, engine::Assignment) {
    world.store.seed(findings, Box::new([]));
    let mut world = super::change_tool::coordinated(world);
    world.send(protocol::hello_slots(CHANNEL, 2, Box::new([])));
    let chat = super::change_tool::coordinator(&mut world, 92, 400);
    let (change, producer) = delegate(&mut world, &chat, 94, words);
    (world, change, producer)
}

fn delegate(world: &mut World, chat: &engine::Assignment, call: u64, words: &[u8]) -> (u64, engine::Assignment) {
    let answer = super::change_tool::change(world, chat, call, None, words);
    let engine::CallAnswer::Delegated(made) = answer else { panic!("change delegated: {answer:?}") };
    let change = made[0].task;
    let producer = super::goal_closer::producer_for(world, change);
    (change, producer)
}

pub(super) fn finding(number: u32, kind: forge_top::FindingKind) -> Record {
    finding_record(finding_row(number, kind))
}

pub(super) fn finding_record(finding: forge_top::Finding) -> Record {
    Record::Forge { row: Box::new(forge_top::Stored::Finding(finding)) }
}

pub(super) fn finding_row(number: u32, kind: forge_top::FindingKind) -> forge_top::Finding {
    forge_top::Finding {
        project: PROJECT,
        number,
        kind,
        severity: forge_top::Severity::Low,
        state: forge_top::FindingState::New,
        title: b"Finding to fix".as_slice().into(),
        body: Box::default(),
        filer: forge_top::Filer::Party(1),
        at: skein_lib::Wall::EPOCH,
        area: None,
        why: None,
        hander: None,
        goal: None,
        reason: None,
        signature: None,
        seen: None,
        blame: None,
        repair: None,
        cleared: None,
        escalation: None,
        holding: None,
        filed_tests: None,
        proof: None,
        claims: 0,
        claim: None,
        rate: None,
        trials: None,
        ask: None,
        proved: None,
    }
}

fn attempt(producer: &engine::Assignment) -> (Token, u64, u64) {
    (CHANNEL, producer.task, producer.attempt)
}

fn ask(
    world: &mut World,
    producer: &engine::Assignment,
    head: u64,
    lines: &[ClaimLine<'_>],
    reverts: Option<[u8; 32]>,
) -> Option<w::Answer> {
    let item = &producer.workspace.repositories[0];
    let branch = item.push.clone().expect("assigned push branch");
    let expected = world.fake.branch(b"org/repo", &branch).map(translate::commit);
    let mut sent = skein_lib::List::with_capacity(w::CEILINGS.admit_claims_lines);
    for &(finding, test) in lines {
        sent.push(w::ClaimLine { finding, test: test.map(Box::from) }).expect("at most 64 lines");
    }
    let mut reverted = skein_lib::List::with_capacity(w::CEILINGS.admit_claims_reverts);
    if let Some(reverted_commit) = reverts {
        reverted.push(reverted_commit).expect("one revert");
    }
    world.ask_admission(
        attempt(producer),
        w::Admit {
            merge_base: None,
            finish_hook: false,
            tag: item.tag,
            branch,
            expected,
            commit: translate::commit(head),
            claims: Some(w::AdmitClaims { lines: sent, reverts: reverted }),
            documents_parent: None,
            documents: None,
            offer: None,
            rewind: false,
        },
    )
}

fn refused(answer: Option<w::Answer>, why: &str) {
    let Some(w::Answer::Unadmitted(refusal)) = answer else { panic!("expected unadmitted: {answer:?}") };
    assert_eq!(std::str::from_utf8(&refusal.words).expect("refusal is text"), format!("the change's claims: {why}"));
}

#[test]
fn a_checked_delivery_replaces_claims_while_a_save_keeps_them() {
    let (mut world, change, producer) = fixture(true, b"Repair checkout");
    let item = &producer.workspace.repositories[0];
    let branch = item.push.as_deref().unwrap();
    let initial = world.fake.branch(b"org/repo", branch);
    let head = world.worker_commit(initial.unwrap_or(1), b"repair", b"repaired");
    assert_eq!(
        ask(&mut world, &producer, head, &[(4, None), (4, Some(TEST))], Some(REVERTED)),
        Some(w::Answer::Admitted)
    );
    let row = world.store.change(change).unwrap();
    assert_eq!(
        row.claims.as_ref(),
        [forge_top::ChangeClaim {
            finding: 4,
            test: Some(forge_top::ClaimTest { repository: forge_world::REPO, id: TEST.into() }),
        }]
    );
    assert_eq!(row.reverts.as_ref(), [REVERTED]);

    let op = if initial.is_some() {
        raw::Git::Push { branch: branch.into(), commit: head, expected: initial }
    } else {
        raw::Git::PushNew { branch: branch.into(), commit: head }
    };
    world.external(1, raw::Op::Git(op));
    assert_eq!(world.fake.branch(b"org/repo", branch), Some(head));
    let save = world.worker_commit(head, b"repair", b"saved");
    assert_eq!(world.ask_push(attempt(&producer), item.tag, branch, Some(head), save), Some(w::Answer::Admitted));
    let saved = world.store.change(change).unwrap();
    assert_eq!(saved.claims, row.claims);
    assert_eq!(saved.reverts, row.reverts);
    assert_eq!(
        world.external(1, raw::Op::Git(raw::Git::Push { branch: branch.into(), commit: save, expected: Some(head) })),
        raw::Answer::Pushed(raw::Pushed::Pushed)
    );

    let second = world.worker_commit(save, b"repair", b"replacement");
    assert_eq!(ask(&mut world, &producer, second, &[(5, None), (5, Some(TEST))], None), Some(w::Answer::Admitted));
    let row = world.store.change(change).unwrap();
    assert_eq!(row.claims.as_ref(), [forge_top::ChangeClaim { finding: 5, test: None }]);
    assert!(row.reverts.is_empty());
}

#[test]
fn admission_checks_orphans_existence_and_conflicts_in_order() {
    let (mut world, change, producer) = fixture(true, b"Repair checkout\n\nFixes-finding: 4\nFinding-test: 4 body.T");
    let head = world.worker_commit(1, b"repair", b"proposed");
    let cases: &[(&[ClaimLine<'_>], &str)] = &[
        (&[(98, None), (99, Some(TEST))], "Finding-test names finding 99, which no Fixes-finding line claims"),
        (&[(98, None), (4, Some(TEST))], "finding 1/98 does not exist"),
        (&[(4, Some(TEST))], "finding 1/4 is named with two tests: body.T and suite.findings::claimed"),
    ];
    let before = world.store.change(change).unwrap();
    for &(lines, why) in cases {
        refused(ask(&mut world, &producer, head, lines, Some(REVERTED)), why);
        let row = world.store.change(change).unwrap();
        assert_eq!(row.claims, before.claims);
        assert_eq!(row.reverts, before.reverts);
    }
}

#[test]
fn admission_counts_distinct_body_and_sent_claims_before_checking_existence() {
    let (mut world, _, producer) = fixture(true, b"Repair checkout\n\nFixes-finding: 1\nFixes-finding: 2\nFixes-finding: 3\nFixes-finding: 4\nFixes-finding: 5\nFixes-finding: 6\nFixes-finding: 7\nFixes-finding: 8");
    let head = world.worker_commit(1, b"repair", b"proposed");
    refused(
        ask(&mut world, &producer, head, &[(4, None), (9, None)], None),
        "a change claims at most 8 findings; this one claims 9: 1, 2, 3, 4, 5, 6, 7, 8, 9",
    );
}

#[test]
fn admission_requires_a_test_and_lines_reports_are_not_enumeration() {
    let (mut world, _, producer) = fixture(false, b"Repair checkout");
    let head = world.worker_commit(1, b"repair", b"proposed");
    refused(
        ask(&mut world, &producer, head, &[(4, None)], None),
        "finding 1/4 is proved by a test: name it in a line Finding-test: 4 TEST",
    );
    refused(
        ask(&mut world, &producer, head, &[(4, None), (4, Some(TEST))], None),
        "finding 1/4's test: no gate or tier of org/repo lists the tests it runs",
    );
}

#[test]
fn registration_keeps_body_claims_and_landing_logs_them_without_a_checked_ask() {
    let (mut world, change, producer) = fixture(true, b"Repair checkout\n\nFixes-finding: 5");
    let row = world.store.change(change).unwrap();
    assert_eq!(row.claims.as_ref(), [forge_top::ChangeClaim { finding: 5, test: None }]);
    let branch = producer.workspace.repositories[0].push.clone().unwrap();
    super::change_tool::land_change(&mut world, &producer, &branch);
    let Some(Record::Forge { row }) =
        world.store.rows.get(&Key::Forge(forge_top::Key::LandingLog { repository: forge_world::REPO }))
    else {
        panic!("landing log")
    };
    let forge_top::Stored::LandingLog(log) = row.as_ref() else { panic!("landing log row") };
    let member = log.landings.iter().flat_map(|landed| &landed.changes).find(|member| member.task == change).unwrap();
    assert_eq!(member.fixes.as_ref(), [5]);
}

#[test]
fn a_workers_checked_admission_refuses_a_qa_claim_missing_its_test() {
    let (mut world, change, producer) = fixture(true, b"Repair checkout");
    let item = &producer.workspace.repositories[0];
    let branch = item.push.clone().expect("assigned push branch");
    let expected = world.fake.branch(b"org/repo", &branch);
    let head = world.worker_commit(expected.unwrap_or(1), b"repair", b"repaired");
    let claims = temper_worker_checkout_world::merges::claims::proposed_claims(b"Earlier work", b"Fixes-finding: 4");
    let bytes = temper_worker_service::translate::ask(temper_worker_domain::wire::Ask::Admit {
        merge_base: None,
        finish_hook: false,
        tag: item.tag,
        branch: branch.clone(),
        expected: expected.map(translate::commit),
        commit: translate::commit(head),
        claims: Some(claims),
        documents_parent: None,
        documents: None,
        offer: None,
        rewind: false,
    });
    refused(
        world.ask_worker_bytes(attempt(&producer), bytes),
        "finding 1/4 is proved by a test: name it in a line Finding-test: 4 TEST",
    );
    assert!(world.store.change(change).expect("the change").claims.is_empty());
    assert_eq!(world.fake.branch(b"org/repo", &branch), expected);
}

pub(super) fn push_revert(world: &mut World, producer: &engine::Assignment, head: u64, reverted: [u8; 32]) {
    let source = producer.workspace.repositories[0].push.as_deref().expect("the revert branch");
    assert_eq!(ask(world, producer, head, &[], Some(reverted)), Some(w::Answer::Admitted));
    world.external(1, raw::Op::Git(raw::Git::PushNew { branch: source.into(), commit: head }));
    super::goal_landing::status(world, head, raw::Check::Passed);
}

pub(super) fn land_revert(
    world: &mut World,
    change: u64,
    producer: &engine::Assignment,
    into: &[u8],
    reverted: [u8; 32],
) {
    let base = super::goal_branch::branch_tip(world, into);
    let head = world.worker_commit(base, b"undo", b"reverted");
    push_revert(world, producer, head, reverted);
    super::goal_landing::report_produced_change(world, producer);
    tier_runs::until(world, READY_TICKS, "the revert landed", |world| {
        use temper_engine_domain_forge_change::State;
        matches!(
            world.store.change_hot(change).expect("the reverting change").change.state,
            State::Landed { .. } | State::Cleared { .. }
        )
    });
}
