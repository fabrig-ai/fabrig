//! Unsaved-document holdings (temper/docs/design/domain/copies/holdings.md, 4–6).
use super::super::copy_holding_checks::{self as checks, Held};
use super::*;
use forge_top::settings::{AreaOwner, ProjectTriager, Value};
use forge_top::{FindingHolding, HoldingState};

const HELD: &str = "unsaved documents";
const PACE: Duration = Duration::from_secs(30 * 60);

fn holding(world: &World, task: u64) -> &FindingHolding {
    &record(world, task).expect("documents row").unsaved_holding.as_ref().expect("unsaved holding").holding
}

fn subject() -> Held {
    Held { subject: HELD.into(), record: holding }
}

fn failed_save(keep_open: bool) -> (World, engine::Assignment) {
    let (mut world, first, _) = goal_branch::running_stock_goal();
    if keep_open {
        keep_goal_open(&mut world, &first);
    }
    park_with_documents(&mut world, &first, forge_top::CopyLanding::Failed);
    (world, first)
}

fn offered(keep_open: bool) -> (World, engine::Assignment) {
    let (mut world, first) = failed_save(keep_open);
    let run = invite_next(&mut world, &first, 188);
    (world, run)
}

#[test]
fn unsaved_documents_are_reminded_at_the_owed_pace() {
    let (mut world, run) = offered(true);
    subject().reminders(&mut world, &run);
    world.close();
}

#[test]
fn unsaved_documents_wake_owed_when_their_deferral_is_met() {
    let (mut world, run) = offered(true);
    subject().defer_met(&mut world, &run, None);
    world.close();
}

#[test]
fn unsaved_documents_are_owed_again_when_their_deferral_dies() {
    let (mut world, run) = offered(true);
    subject().defer_dead(&mut world, &run);
    world.close();
}

#[test]
fn a_refused_unsaved_documents_offer_retries_the_same_generation_at_its_due() {
    const ROOM: u32 = 2;
    let (mut world, first, _) = goal_branch::running_stock_goal_with_inbox(ROOM);
    super::super::red_findings::save_finding_settings(
        &mut world,
        1,
        15,
        &Value::ProjectTriager(ProjectTriager { owner: AreaOwner::Task(first.task) }),
        190,
    );
    world.send(protocol::up(CHANNEL, host::LinkUp::Draining, engine::Parts::none()));
    for number in 1..=ROOM {
        let sequence = u8::try_from(number).expect("tiny holding bound");
        finding_act(
            &mut world,
            190 + sequence,
            engine::Application::FileFinding(forge_top::FileFinding {
                project: 1,
                kind: forge_top::FindingKind::Qa,
                severity: forge_top::Severity::Low,
                area: None,
                title: format!("Finding {number}").into_bytes().into_boxed_slice(),
                body: b"Hold it at the goal".as_slice().into(),
                proof: None,
                proof_why: None,
            }),
        );
    }
    assert_eq!(live_task(&world, first.task).connector_holdings().len(), usize::try_from(ROOM).expect("tiny bound"));
    park_with_documents(&mut world, &first, forge_top::CopyLanding::Failed);
    world.send(protocol::lost(CHANNEL));
    world.until(Until::Ready);
    world.tick_interval = Duration::ZERO;
    let blocked = holding(&world, first.task).clone();
    let due = checks::plus(blocked.since, PACE);
    assert_eq!((blocked.generation, &blocked.state, blocked.due), (1, &HoldingState::Blocked, Some(due)));
    assert!(subject().jig(&world, first.task).is_none());

    triage(&mut world, 199, 1, forge_top::Triage::Backlog);
    assert_eq!(live_task(&world, first.task).connector_holdings().len(), 1);
    checks::at(&mut world, skein_lib::Wall::from_nanos(due.as_nanos() - 1));
    assert_eq!(holding(&world, first.task), &blocked, "no retry until the pace");
    checks::at(&mut world, due);
    let delivered = holding(&world, first.task);
    assert_eq!(
        delivered,
        &FindingHolding { state: HoldingState::Delivered, due: Some(checks::plus(due, PACE)), ..blocked }
    );
    let offer = subject().jig(&world, first.task).expect("the retry has a place in jig");
    assert_eq!(offer.generation, delivered.generation);
    assert!(offer.entry.is_some());
    world.close();
}

fn finding_act(world: &mut World, key: u8, request: engine::Application) {
    world.send(engine::Event::Party(engine::PartyInput::Application {
        scope: ApplicationScope::Project(1),
        reply_to: ReplyTo::new(Token::new(u64::from(key))),
        sign_in: world.signed_in.expect("signed-in owner"),
        key: [key; 16],
        digest: [key; 32],
        carried: None,
        request,
    }));
    world.until(Until::Ready);
}

fn triage(world: &mut World, key: u8, number: u32, act: forge_top::Triage) {
    finding_act(world, key, engine::Application::TriageFinding(forge_top::TriageFinding { project: 1, number, act }));
    assert_eq!(world.finding_triages.last(), Some(&forge_top::TriageFindingAnswer::Triaged));
}

fn assert_settled(world: &World, task: u64) {
    let holding = holding(world, task);
    assert_eq!(holding.state, HoldingState::Settled);
    assert_eq!(holding.due, None);
    assert!(subject().jig(world, task).is_none(), "jig's offer is gone");
}

#[test]
fn unsaved_documents_settle_when_a_run_end_save_lands_a_commit() {
    let (mut world, run) = offered(true);
    world.scripted_read_inbox(&run);
    assert!(matches!(holding(&world, run.task).state, HoldingState::Heard { .. }));
    let item = run.workspace.documents.as_ref().expect("writable documents");
    let version = fake::root_commit(
        &mut world.fake,
        &world.fake_env.limits,
        Box::new([raw::File { path: CONTRACTS.into(), content: CONTENT.into() }]),
    )
    .expect("documents commit");
    let commit = translate::commit(version);
    assert_eq!(ask_documents(&mut world, &run, item, &item.reference, None, commit), Some(wire::Answer::Admitted));
    assert_eq!(
        world.external_at(
            REPO,
            1,
            raw::Op::Git(raw::Git::PushRef { reference: item.reference.clone(), commit: version, expected: None })
        ),
        raw::Answer::Pushed(raw::Pushed::Pushed)
    );
    let request = wire::Ask::Documents(wire::DocumentsEnd {
        landing: wire::DocumentsLanding::Landed(wire::Commit { commit }),
        phase: Some(wire::DocumentsSavePhase::RunEnd),
    });
    assert_eq!(world.ask_worker((CHANNEL, run.task, run.attempt), &request), Some(wire::Answer::Kept));
    assert!(
        matches!(holding(&world, run.task).state, HoldingState::Heard { .. }),
        "reporting a final push is not ending the run"
    );
    park_with_documents(&mut world, &run, forge_top::CopyLanding::Landed { commit });
    let kept = record(&world, run.task).expect("kept documents");
    assert_eq!(kept.head, Some(commit));
    assert_eq!(kept.saved.as_ref().expect("kept save").outcome, forge_top::CopyLanding::Landed { commit });
    assert!(kept.ending.is_none());
    assert_settled(&world, run.task);
    world.close();
}

#[test]
fn stale_unsaved_documents_settle_at_the_first_receipt() {
    let (mut world, first, _) = goal_branch::running_stock_goal();
    keep_goal_open(&mut world, &first);
    park_with_documents(&mut world, &first, forge_top::CopyLanding::Moved);
    let run = invite_next(&mut world, &first, 188);
    assert_eq!(holding(&world, run.task).state, HoldingState::Delivered);
    assert!(subject().jig(&world, run.task).expect("jig has the offer").state.heard.is_none());
    world.scripted_read_inbox(&run);
    assert_settled(&world, run.task);
    world.close();
}

#[test]
fn ending_the_holder_settles_its_unsaved_documents() {
    let (mut world, run) = offered(false);
    assert_eq!(holding(&world, run.task).state, HoldingState::Delivered);
    assert!(subject().jig(&world, run.task).is_some());
    // End the holder without taking the offer, so no documents save can
    // settle it by receipt.
    super::super::goal_landing::finish_goal(&mut world, &run);
    assert_eq!(holding(&world, run.task).state, HoldingState::Settled);
    let ended = super::super::goal_landing::ended(&world, run.task).expect("holder has ended");
    assert!(ended.connector_holdings().iter().all(|hold| hold.subject.as_ref() != HELD.as_bytes()));
    world.close();
}
