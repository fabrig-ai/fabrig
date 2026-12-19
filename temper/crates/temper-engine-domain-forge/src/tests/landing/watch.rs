//! A landing's watch document, from its proof through its turn to its end.
use super::*;
use jig_domain_people::ApplicationScope;
use temper_engine_domain_forge_change as change;

fn document(d: &Domain, task: u64) -> Document {
    d.document(task, ApplicationScope::Project(5), 1, env().wall, &LIMITS).expect("document")
}

fn view(d: &Domain) -> LandingView {
    let Document::Landing(view) = document(d, 61) else { panic!("landing document") };
    view
}

fn list(d: &Domain, ended: bool) -> LandingsView {
    let Document::Landings(view) = document(d, landings_subject(5, ended)) else { panic!("list document") };
    view
}

fn row(d: &Domain) -> LandingRow {
    d.landing(61).expect("landing").clone()
}

fn save(d: &mut Domain, row: LandingRow) {
    assert!(d.landing.remember(row).is_some());
}

#[test]
fn a_landing_watch_follows_its_proof_its_turn_and_its_end() {
    let (mut d, key, run) = clocked_gate();
    d.changes.get_mut(&fixtures::CHANGE).expect("member change").change.way = change::Way::Turn;
    let mut saved = row(&d);
    saved.landing.members[0].combined = Some(policy::Combine::Merge);
    save(&mut d, saved);
    let proving = view(&d);
    let train = proving.train.as_ref().expect("train identity");
    assert_eq!((train.repository, train.branch.as_ref()), (REPO, b"main".as_slice()));
    assert_eq!(proving.round.branch.as_ref(), b"temper/1/l61");
    assert_eq!((proving.round.pull, proving.round.combined), (Some(2), Some(policy::Combine::Merge)));
    assert_eq!(
        (proving.step, proving.task, proving.phase.clone(), proving.turn),
        (LandingStep::Proving, 61, policy::Phase::Proving, None)
    );
    let member = &proving.members[0];
    assert_eq!(
        (member.change, member.head, member.candidate),
        (fixtures::CHANGE, Some(fixtures::HEAD), Some(fixtures::HEAD))
    );
    assert!(member.base.is_some());
    assert!(matches!(member.gates[0].proof, GateProof::Dispatched { attempt: 1, .. }));
    assert_eq!(member.gates[0].key, Some(key.key));

    // The turn is the project's, and its member has its prefix judged.
    let mut saved = row(&d);
    saved.landing.phase = policy::Phase::Turn { at: env().wall };
    saved.landing.members[0].gates[0].proof = policy::Proof::Passed { key: key.key };
    save(&mut d, saved);
    let turn = view(&d);
    assert_eq!(turn.step, LandingStep::Turn);
    let judgement = turn.members[0].judgement.as_ref().expect("prefix judgement");
    assert_eq!((Some(judgement.prefix), judgement.verdict), (turn.members[0].candidate, change::Status::Passed));
    assert_eq!(list(&d, false).turn, Some(61));

    // The landing ends with its candidate landed on its receipt's run.
    let receipt = Receipt {
        report: ReceiptReport::Unset,
        base: None,
        jobs: Box::new([]),
        logs: Box::new([]),
        failures: None,
        passed: true,
        candidate: fixtures::HEAD,
        ended: env().wall,
        run: ReceiptRun { id: run.id, number: run.number, url: run.url.clone() },
    };
    d.landing.receipts.insert(key, receipt.clone()).expect("receipt room");
    let mut saved = row(&d);
    saved.landing.phase = policy::Phase::Landed;
    saved.landing.members[0].landed = Some(fixtures::HEAD);
    save(&mut d, saved);
    let ended = view(&d);
    assert_eq!(
        (ended.phase.clone(), ended.step, ended.round.combined),
        (policy::Phase::Landed, LandingStep::Landed, Some(policy::Combine::Merge))
    );
    assert_eq!(ended.members[0].landed, ended.members[0].candidate);
    assert_eq!(ended.members[0].gates[0].proof, GateProof::Passed(receipt.run));
    assert_eq!(list(&d, false).landings.len(), 0);
    assert_eq!(list(&d, false).turn, None);
    let all = list(&d, true);
    assert_eq!(all.landings.len(), 1);
    assert_eq!(all.landings[0].task, 61);
    assert_eq!(all.landings[0].train.as_ref().expect("train").branch.as_ref(), b"main");
}
