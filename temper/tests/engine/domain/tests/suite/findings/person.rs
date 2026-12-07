//! Answers to integrated claims through the real application and wall alarm.
use super::{raised, *};
use forge::findings::{FindingAsk, FindingClaim, FindingProved, HOLDING_RAISE_AFTER};
use forge::{
    AnswerFinding, AnswerFindingAnswer, ClaimIntegration, Finding, FindingKind, FindingState, ProofEvidence,
    ProvedPerson,
};
use skein_lib::{Duration, Wall};

const NUMBER: u32 = 1;
const OWNER: u64 = 1;
const CLAIM: u32 = 3;
const SINCE: Wall = Wall::EPOCH;
const DUE: Wall = Wall::from_nanos(SINCE.as_nanos() + HOLDING_RAISE_AFTER);
const WHY: &[u8] = b"The reset still fails";

fn fixture() -> (Driver, engine::Assignment, u64, u64) {
    let mut bounds = limits();
    bounds.people.sign_ins = 4;
    bounds.people.sign_in_lifetime = Duration::from_secs(8 * 60 * 60);
    bounds.authority.roles = 2;
    let mut config = configuration();
    temper_engine_domain_world::forge_routes::add_reader(&mut config.core.seed_projects[0].policy.policy);
    let (mut driver, run) = configured_driver(&bounds, config, 0, 1);
    assert_eq!(
        application(
            &mut driver,
            Application::FileFinding(forge::FileFinding { kind: FindingKind::Feedback, ..file(None) })
        ),
        ApplicationAnswer::FileFinding(forge::FileFindingAnswer::Filed { number: NUMBER }),
    );
    let (member, filer) = raised::sign_in_member(&mut driver);
    (driver, run, member, filer)
}

fn integrated(driver: &Driver, asked: Option<u64>) -> Finding {
    Finding {
        state: FindingState::Claimed,
        claims: CLAIM,
        claim: Some(FindingClaim {
            number: CLAIM,
            change: 404,
            pull: Some(48),
            repository: temper_engine_forge_world::REPO,
            branch: b"main".as_slice().into(),
            commits: Box::new([[0x12; 32]]),
            test: None,
            integrated: Some(ClaimIntegration { commit: [0x12; 32], at: SINCE }),
            sources: Box::new([]),
            missed: Box::new([]),
        }),
        ask: asked.map(|party| FindingAsk {
            claim: CLAIM,
            asked: Some(party),
            since: SINCE,
            due: Some(DUE),
            raised: false,
            why: None,
        }),
        ..row(driver, NUMBER).clone()
    }
}

fn restore(driver: &mut Driver, run: &engine::Assignment, finding: Finding) {
    driver.store.seed(Box::new([Record::Forge { row: Box::new(forge::Stored::Finding(finding)) }]), Box::new([]));
    restart(driver, run);
}

fn mine(driver: &Driver, party: u64) -> forge::Findings {
    findings_document(
        &driver.root,
        1,
        party,
        forge::FindingsFilter::Triage { state: Some(FindingState::New), mine: true },
    )
}

fn at(driver: &mut Driver, wall: Wall) {
    let delta = Duration::from_nanos(wall.as_nanos() - driver.env.wall.as_nanos());
    driver.advance_to(driver.env.now.saturating_add(delta));
    driver.settle();
}

fn answer(
    driver: &mut Driver,
    sign_in: u64,
    claim: Option<u32>,
    accept: bool,
    why: Option<&[u8]>,
) -> AnswerFindingAnswer {
    let call = AnswerFinding { project: 1, number: NUMBER, claim, accept, why: why.map(Box::from) };
    let ApplicationAnswer::AnswerFinding(answer) = application_as(driver, sign_in, Application::AnswerFinding(call))
    else {
        panic!("a finding answer")
    };
    answer
}

#[test]
fn acceptance_is_raised_at_its_kept_wall_deadline_and_restores_raised() {
    let (mut driver, run, member, filer) = fixture();
    let finding = integrated(&driver, Some(filer));
    restore(&mut driver, &run, finding);
    let owner = driver.session();
    let owner_watch = Token::new(900);
    let member_watch = Token::new(901);
    watch_as(&mut driver, owner, owner_watch, Some(FindingState::New), true);
    watch_as(&mut driver, member, member_watch, Some(FindingState::New), true);
    assert_eq!(driver.root.forge().next_wall_deadline(), Some(DUE));
    assert!(raised::watched(&driver, owner_watch).rows.is_empty());
    assert!(!raised::watched(&driver, member_watch).rows[0].ask.as_ref().unwrap().raised);
    for watcher in [owner_watch, member_watch] {
        driver.send(engine::Event::Party(engine::PartyInput::Delivered { watcher }));
    }
    driver.settle();

    at(&mut driver, Wall::from_nanos(DUE.as_nanos() - 1));
    assert!(!row(&driver, NUMBER).ask.as_ref().unwrap().raised);
    at(&mut driver, DUE);
    let ask = row(&driver, NUMBER).ask.clone().unwrap();
    assert_eq!((ask.raised, ask.due, ask.asked), (true, None, Some(filer)));
    for watch in [owner_watch, member_watch] {
        assert!(raised::watched(&driver, watch).rows[0].ask.as_ref().unwrap().raised);
    }
    assert_ne!(driver.root.forge().next_wall_deadline(), Some(DUE));

    restart(&mut driver, &run);
    assert_eq!(row(&driver, NUMBER).ask.as_ref(), Some(&ask));
    assert!(mine(&driver, OWNER).rows[0].ask.as_ref().unwrap().raised);
}

#[test]
fn the_asked_party_closes_the_finding_with_their_evidence() {
    let (mut driver, run, member, filer) = fixture();
    let finding = integrated(&driver, Some(filer));
    restore(&mut driver, &run, finding);
    at(&mut driver, Wall::from_nanos(10));
    let now = driver.env.wall;
    assert_eq!(answer(&mut driver, member, None, true, None), AnswerFindingAnswer::Answered);
    let kept = row(&driver, NUMBER);
    assert_eq!((kept.state, kept.closed(), &kept.ask), (FindingState::Claimed, true, &None));
    assert_eq!(
        kept.proved,
        Some(FindingProved { claim: CLAIM, at: now, evidence: ProofEvidence::Person(ProvedPerson { party: filer }) })
    );
    assert!(mine(&driver, filer).rows.is_empty());
    assert_eq!(finding_read(&driver.root, 1, NUMBER).unwrap().row.proved, kept.proved);
    assert_ne!(driver.root.forge().next_wall_deadline(), Some(DUE));
}

#[test]
fn rejection_starts_the_owners_holding_with_the_reason() {
    let (mut driver, run, member, filer) = fixture();
    let finding = integrated(&driver, Some(filer));
    restore(&mut driver, &run, finding);
    settings(&mut driver, None, Some(s::AreaOwner::Task(run.task)));
    let now = driver.env.wall;
    assert_eq!(answer(&mut driver, member, Some(CLAIM), false, Some(WHY)), AnswerFindingAnswer::Answered);
    let kept = row(&driver, NUMBER);
    assert_eq!((kept.state, &kept.claim, &kept.ask, kept.claims), (FindingState::New, &None, &None, CLAIM));
    assert_eq!((kept.goal, kept.hander, kept.why.as_deref()), (None, None, Some(WHY)));
    let holding = kept.holding.as_ref().expect("the owner's new holding");
    assert_eq!((holding.holder, holding.since, &holding.state), (Some(run.task), now, &forge::HoldingState::Delivered));
}

#[test]
fn a_refused_acceptance_answer_leaves_the_finding_unchanged() {
    let (mut driver, run, member, _) = fixture();
    let finding = integrated(&driver, Some(OWNER));
    restore(&mut driver, &run, finding);
    let owner = driver.session();
    let before = row(&driver, NUMBER).clone();
    for (caller, claim, accept, expected) in [
        (member, None, true, "finding 1/1's acceptance is party 1's"),
        (owner, Some(CLAIM - 1), true, "finding 1/1's claim changed: read it again"),
        (owner, Some(CLAIM), false, "why"),
    ] {
        assert_eq!(
            answer(&mut driver, caller, claim, accept, None),
            AnswerFindingAnswer::Refused(forge::FindingRefusal::Words(expected.as_bytes().into()))
        );
        assert_eq!(row(&driver, NUMBER), &before);
    }
    assert_eq!(answer(&mut driver, owner, None, true, None), AnswerFindingAnswer::Answered);
    let closed = row(&driver, NUMBER).clone();
    assert_eq!(
        answer(&mut driver, owner, None, true, None),
        AnswerFindingAnswer::Refused(forge::FindingRefusal::Words(
            b"finding 1/1 awaits no acceptance".as_slice().into()
        ))
    );
    assert_eq!(row(&driver, NUMBER), &closed);
}

#[test]
fn the_owners_are_asked_with_the_reason_an_automatic_proof_cannot_run() {
    let (mut driver, run, ..) = fixture();
    let mut finding = integrated(&driver, None);
    finding.kind = FindingKind::Flake;
    finding.proof = None;
    let why = b"the flake's rate is unknown";
    forge::findings::ask_owners(&mut finding, SINCE, why.as_slice().into());
    restore(&mut driver, &run, finding);
    watch(&mut driver, Some(FindingState::New), true);
    let rows = &raised::watched(&driver, Token::new(900)).rows;
    let ask = rows[0].ask.as_ref().expect("the owners' row includes its ask");
    assert_eq!((ask.claim, ask.asked, ask.why.as_deref()), (CLAIM, None, Some(why.as_slice())));
    let owner = driver.session();
    assert_eq!(answer(&mut driver, owner, Some(CLAIM), true, None), AnswerFindingAnswer::Answered);
}
