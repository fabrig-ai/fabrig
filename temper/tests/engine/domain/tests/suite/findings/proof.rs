//! Filing and changing proof through the finding tool (temper/docs/design/domain/finding-proofs.md, 2 and 7).
use super::{Driver, application, area, driver, file, restart, row, settings};
use temper_engine_domain::{self as engine, Application, ApplicationAnswer, Record};
use temper_engine_domain_forge::{self as forge, FindingKind, FindingProof, FindingState, ProofChoice, settings as s};
use temper_engine_domain_world::host_tool::host_tool;

const NUMBER: u32 = 1;
const WHY: &str = "needs a person's eye";
const TRIAGE: &[u8] = br#"{"act":"proof","number":1,"proof":"person","why":"needs a person's eye"}"#;
const SHOW: &[u8] = br#"{"act":"show","number":1}"#;

fn filing(kind: &str, members: &str) -> String {
    format!(
        r#"{{"act":"file","kind":"{kind}","severity":"high","title":"Broken test","body":"Try a fresh start"{members}}}"#
    )
}

fn choice(proof: FindingProof, why: Option<&str>) -> ProofChoice {
    ProofChoice { proof, why: why.map(|words| words.as_bytes().into()) }
}

fn assert_show(driver: &mut Driver, run: &engine::Assignment, headline: &str, proof: &str) {
    let (words, error) = host_tool(driver, run, 404, b"finding", SHOW);
    let text = std::str::from_utf8(&words).expect("UTF-8 show answer");
    let mut lines = text.lines();
    assert!(!error, "{text}");
    assert!(lines.next().expect("finding headline").contains(headline), "{text}");
    assert_eq!(lines.next(), Some(proof));
}

#[test]
fn filing_records_and_shows_the_named_or_default_proof() {
    for (kind, members, kept, why, printed) in [
        ("qa", "", FindingProof::Test, None, "proof: test"),
        ("qa", r#", "proof":"test", "proof_why":"unneeded""#, FindingProof::Test, None, "proof: test"),
        (
            "qa",
            r#", "proof":"person", "proof_why":"needs a person's eye""#,
            FindingProof::Person,
            Some(WHY),
            "proof: person, because needs a person's eye",
        ),
        (
            "feedback",
            r#", "proof":"test", "proof_why":"can automate it""#,
            FindingProof::Test,
            Some("can automate it"),
            "proof: test, because can automate it",
        ),
    ] {
        let (mut driver, run) = driver();
        let (words, error) = host_tool(&mut driver, &run, 401, b"finding", filing(kind, members).as_bytes());
        assert!(!error, "{words:?}");
        assert_eq!(row(&driver, NUMBER).proof, Some(choice(kept, why)));
        assert_show(&mut driver, &run, &format!("{kind} high"), printed);
    }
}

#[test]
fn filing_refuses_proofs_the_kind_cannot_take() {
    for (kind, proof, expected) in [
        ("qa", "runs", "a qa finding is proved by test or person"),
        ("red", "test", "a red finding is proved by runs"),
        ("flake", "person", "a flake finding is proved by runs"),
        ("review", "runs", "a review finding is proved by test or person"),
        ("feedback", "runs", "a feedback finding is proved by person or test"),
    ] {
        let (mut driver, run) = driver();
        let input = filing(kind, &format!(r#", "proof":"{proof}""#));
        assert_refused(&mut driver, &run, 401, input.as_bytes(), expected);
    }
}

#[test]
fn filing_a_departure_requires_a_why() {
    let (mut driver, run) = driver();
    let input = filing("qa", r#", "proof":"person""#);
    assert_refused(&mut driver, &run, 401, input.as_bytes(), "a proof other than qa's default takes a why");
}

fn assert_refused(driver: &mut Driver, run: &engine::Assignment, call: u32, input: &[u8], expected: &str) {
    let (words, error) = host_tool(driver, run, call, b"finding", input);
    assert_eq!((error, words.as_ref()), (true, expected.as_bytes()));
}

fn filed(kind: FindingKind, task_owns: bool) -> (Driver, engine::Assignment) {
    let (mut driver, run) = driver();
    if task_owns {
        settings(&mut driver, Some(area(s::AreaOwner::Task(run.task))), Some(s::AreaOwner::Task(run.task)));
    }
    let request = forge::FileFinding { kind, ..file(None) };
    let _filed = application(&mut driver, Application::FileFinding(request));
    (driver, run)
}

fn restore(driver: &mut Driver, run: &engine::Assignment, finding: forge::Finding) {
    driver.store.seed(Box::new([Record::Forge { row: Box::new(forge::Stored::Finding(finding)) }]), Box::new([]));
    restart(driver, run);
}

#[test]
fn the_holder_changes_proof_without_moving_the_finding() {
    let (mut driver, run) = filed(FindingKind::Qa, true);
    let before = row(&driver, NUMBER).clone();
    let (words, error) = host_tool(&mut driver, &run, 401, b"finding", TRIAGE);
    assert_eq!((error, words.as_ref()), (false, b"Changed finding 1/1's proof.".as_slice()));
    let expected = forge::Finding { proof: Some(choice(FindingProof::Person, Some(WHY))), ..before };
    assert_eq!(row(&driver, NUMBER), &expected);
}

#[test]
fn a_task_that_does_not_hold_the_finding_cannot_change_proof() {
    let (mut driver, run) = filed(FindingKind::Qa, false);
    assert_refused(&mut driver, &run, 401, TRIAGE, "finding 1/1 is not yours: its owner is role 0");
}

#[test]
fn triage_cannot_change_a_red_to_person_proof() {
    let (mut driver, run) = filed(FindingKind::Red, true);
    assert_refused(&mut driver, &run, 401, TRIAGE, "a red finding is proved by runs");
}

#[test]
fn claimed_or_closed_findings_refuse_a_change_of_proof() {
    for (state, proved) in [
        (FindingState::Claimed, None),
        (
            FindingState::New,
            Some(forge::FindingProved {
                claim: 1,
                at: skein_lib::Wall::EPOCH,
                evidence: forge::ProofEvidence::Person(forge::ProvedPerson { party: 1 }),
            }),
        ),
    ] {
        let (mut driver, run) = filed(FindingKind::Qa, true);
        let finding = forge::Finding { state, proved, holding: None, ..row(&driver, NUMBER).clone() };
        restore(&mut driver, &run, finding);
        assert_refused(&mut driver, &run, 401, TRIAGE, "finding 1/1 is claimed: its proof is under way");
    }
}

fn claimed(kind: FindingKind) -> (Driver, engine::Assignment) {
    let (mut driver, run) = filed(kind, true);
    let finding = forge::Finding { state: FindingState::Claimed, holding: None, ..row(&driver, NUMBER).clone() };
    restore(&mut driver, &run, finding);
    (driver, run)
}

#[test]
fn a_claimed_finding_refuses_triage_that_would_move_it() {
    for input in [
        br#"{"act":"hand","number":1,"area":"tests","why":"the suite"}"#.as_slice(),
        br#"{"act":"route","number":1,"goal":90}"#,
        br#"{"act":"backlog","number":1}"#,
        br#"{"act":"repair","numbers":[1],"words":"fix the suite"}"#,
        br#"{"act":"escalate","numbers":[1],"question":"What should change?","choices":["Fix it","Leave it"],"noun":"tests","because":"decision"}"#,
    ] {
        let (mut driver, run) = claimed(FindingKind::Qa);
        let expected = if input == br#"{"act":"repair","numbers":[1],"words":"fix the suite"}"# {
            "repairs are off in project 1"
        } else {
            "finding 1/1 is claimed: its proof decides it"
        };
        assert_refused(&mut driver, &run, 401, input, expected);
    }
}

#[test]
fn drop_still_records_a_reason_on_a_claimed_finding() {
    let (mut driver, run) = claimed(FindingKind::Qa);
    let reply = host_tool(&mut driver, &run, 401, b"finding", br#"{"act":"drop","number":1,"reason":"duplicate"}"#);
    assert!(!reply.1, "{reply:?}");
    let finding = row(&driver, NUMBER);
    assert_eq!((finding.state, finding.reason.as_deref()), (FindingState::Dropped, Some(b"duplicate".as_slice())));
}

#[test]
fn blame_still_moves_attribution_on_a_claimed_red() {
    let (mut driver, run) = filed(FindingKind::Red, true);
    let finding = forge::Finding {
        state: FindingState::Claimed,
        holding: None,
        blame: Some(forge::FindingBlame {
            strength: forge::BlameStrength::Unblamed,
            landings: Box::new([]),
            moved: None,
        }),
        ..row(&driver, NUMBER).clone()
    };
    restore(&mut driver, &run, finding);
    let reply =
        host_tool(&mut driver, &run, 401, b"finding", br#"{"act":"blame","number":1,"why":"not that landing"}"#);
    assert!(!reply.1, "{reply:?}");
    let finding = row(&driver, NUMBER);
    assert_eq!(finding.state, FindingState::Claimed);
    let moved = finding.blame.as_ref().and_then(|blame| blame.moved.as_ref()).expect("move recorded");
    assert_eq!(moved.why.as_ref(), b"not that landing");
}

#[test]
fn old_records_show_the_default_of_their_kind() {
    let (mut driver, run) = filed(FindingKind::Feedback, false);
    let finding = forge::Finding { proof: None, ..row(&driver, NUMBER).clone() };
    restore(&mut driver, &run, finding);
    assert_show(&mut driver, &run, "feedback high", "proof: person");
}

#[test]
fn a_project_owner_may_choose_proof_for_another_holder() {
    let (mut driver, _holder) = filed(FindingKind::Qa, true);
    let request = Application::TriageFinding(forge::TriageFinding {
        project: 1,
        number: NUMBER,
        act: forge::Triage::Proof(forge::ProofAct { proof: FindingProof::Person, why: WHY.as_bytes().into() }),
    });
    assert_eq!(
        application(&mut driver, request),
        ApplicationAnswer::TriageFinding(forge::TriageFindingAnswer::Triaged)
    );
    assert_eq!(row(&driver, NUMBER).proof, Some(choice(FindingProof::Person, Some(WHY))));
}

fn check_flake() -> forge::Finding {
    use crate::forge_routes::red_findings::{findings, incident_world};
    use engine::wire::{Ask, Asking, CheckResults, Flake, Verdict};
    use skein_lib::Token;
    use temper_engine_domain_world::forge_routes::Until;
    use temper_engine_forge_world::REPO;

    let (mut world, triager) = incident_world(None);
    let run = world.assigned.iter().find(|run| run.task == triager).expect("scripted run");
    world.send(engine::Event::Worker(engine::WorkerInput::Ask {
        asking: Asking {
            channel: Token::new(7),
            run: Token::new(run.task),
            attempt: Token::new(run.attempt),
            number: 1,
        },
        decoded: Some(Box::new(Ask::Results(CheckResults {
            tag: forge::tag(REPO.forge, REPO.repository),
            check: 1,
            tree: b"abababababababababababababababababababab".as_slice().into(),
            base: None,
            verdict: Verdict::Passed,
            passed: Box::new([]),
            failed: Box::new([]),
            flakes: Box::new([Flake { key: b"test suite::check".as_slice().into(), log: Box::new([]) }]),
        }))),
    }));
    world.until(Until::Ready);
    let rows = findings(&world);
    let [flake] = rows.as_slice() else { panic!("a check filed a flake: {rows:?}") };
    (*flake).clone()
}

#[test]
fn a_check_flake_keeps_runs_as_its_proof() {
    let flake = check_flake();
    assert_eq!((flake.kind, flake.proof), (FindingKind::Flake, Some(choice(FindingProof::Runs, None))));
}

#[test]
fn a_check_flake_files_at_one_failed_of_one() {
    assert_eq!(check_flake().rate, Some(forge::FlakeRate { failed: 1, opportunities: 1, frozen: false }));
}
