//! A run's settings reads share party documents without recording a decision (domain/engine/executors-tools.md, 1).

use crate::settings_support as support;
use jig_core_world::fixtures;
use jig_core_world::world::World;
use jig_domain_core::engine::application;
use jig_domain_core::{self as core, documents, reads, settings};
use jig_domain_people as people;
use support::*;

fn run_read(world: &mut World, input: &[u8]) -> core::SettingsAnswer {
    world.tool_call(b"settings", input, false);
    core::SettingsAnswer::from_read(world.settings_answers.pop().expect("settings read answer").2)
        .expect("settings document")
}

#[test]
fn a_run_reads_the_inventory_a_setting_a_revision_and_a_history_page() {
    let (mut world, signed, _) = proposing_run(true);
    let item = template_edit(&world, 7);
    let proposal = proposed(&propose(&mut world, signed, 1, 1, Box::new([item])));
    let expected = inventory(&mut world, signed);
    assert_eq!(
        expected.pending.into_boxed().as_ref(),
        &[documents::SettingsProposal {
            proposer: people::Proposer::Party(OWNER),
            number: u32::try_from(proposal).expect("settings read fixture")
        }]
    );
    for (input, party_read) in [
        (br#"{"kind":"inventory"}"#.as_slice(), reads::Read::Settings),
        (
            br#"{"kind":"setting","setting":"charter","number":1,"revision":1}"#,
            reads::Read::Setting { project: None, setting: settings::Setting::Charter(1), revision: 1, proposal: None },
        ),
        (br#"{"kind":"revision","number":1}"#, reads::Read::Revision { number: 1 }),
        (br#"{"kind":"revisions"}"#, reads::Read::Revisions { before: None }),
    ] {
        let expected = read(&mut world, signed, party_read);
        let answer = run_read(&mut world, input);
        match (answer, expected) {
            (core::SettingsAnswer::Inventory(value), reads::Answer::Document(document)) => {
                assert_eq!(*document, documents::Document::Settings(Box::new(value)));
            }
            (core::SettingsAnswer::Setting(value), reads::Answer::Setting(expected)) => assert_eq!(value, *expected),
            (core::SettingsAnswer::Revision(value), reads::Answer::Revision(expected)) => assert_eq!(value, *expected),
            (core::SettingsAnswer::Revisions(value), reads::Answer::Revisions(expected)) => {
                assert_eq!(value, *expected);
            }
            other => panic!("matching party document: {other:?}"),
        }
    }
    let core::SettledAnswer::Host { error, body } = &world.host_answers.last().expect("rendered read").1.answer else {
        panic!("host text")
    };
    assert!(!error);
    assert_eq!(body.as_ref(), b"Revisions: 1 rows");
    // Engine 6 step 3 settles the dead engine/in-process claim: phase, retry, reserve and activity change durably.
    world.broken();
}

#[test]
fn a_run_reads_its_own_held_charter_by_revision() {
    let (mut world, signed, goal) = proposing_run(true);
    let original = world.domain.settings().charter(1).expect("settings read fixture").clone();
    let item = run_charter(&world, b"Revision two's complete instructions");
    changed(&change(&mut world, signed, 1, 1, Box::new([item])), 2);
    assert_eq!(fixtures::live_row(&world, goal).settings.run, Some(1));
    let newest = world.domain.settings().charter(1).expect("settings read fixture").clone();
    for (revision, charter) in [(1, original), (2, newest)] {
        let input = format!(r#"{{"kind":"setting","setting":"charter","number":1,"revision":{revision}}}"#);
        assert_eq!(
            run_read(&mut world, input.as_bytes()),
            core::SettingsAnswer::Setting(reads::SettingDocument {
                project: None,
                overlay: None,
                setting: settings::Setting::Charter(1),
                revision,
                value: Some(settings::Value::Charter(Box::new(charter))),
                application: None,
                proposed: None,
            })
        );
    }
    assert_eq!(
        run_read(&mut world, br#"{"kind":"setting","setting":"template","number":1,"revision":1}"#),
        core::SettingsAnswer::Unknown
    );
    assert_eq!(
        run_read(&mut world, br#"{"kind":"setting","setting":"charter","number":99,"revision":2}"#),
        core::SettingsAnswer::Unknown
    );
    // Engine 6 step 3 settles the dead engine/in-process claim: phase, retry, reserve and activity change durably.
    world.broken();
}

#[test]
fn a_run_without_the_settings_family_is_denied_its_read() {
    let (mut world, _, _) = proposing_run(false);
    let rows = world.store.rows.clone();
    for input in [
        br#"{"kind":"inventory"}"#.as_slice(),
        br#"{"kind":"proposal","party":1,"number":1}"#,
        br#"{"kind":"setting","setting":"rules","revision":1}"#,
        br#"{"kind":"revision","number":1}"#,
        br#"{"kind":"revisions"}"#,
    ] {
        world.tool_call(b"settings", input, false);
        assert!(matches!(world.answers.last().expect("denied read").2, core::CallPart::ToolDenied { .. }));
    }
    assert_eq!(world.settings_answers.len(), 0);
    assert_eq!(world.proposal_reads.len(), 0);
    assert_eq!(world.store.rows, rows);
    // Engine 6 step 3 settles the dead engine/in-process claim: phase, retry, reserve and activity change durably.
    world.broken();
}

#[test]
fn a_settings_read_keeps_no_record_and_is_read_again() {
    const NAME: u32 = 1;
    let (mut world, signed, _) = proposing_run(true);
    let rows = world.store.rows.clone();
    let applied = world.store.applied;
    world.tool_call_at(NAME, b"settings", br#"{"kind":"inventory"}"#, false);
    let (_, first_key, reads::Answer::Document(first)) = world.settings_answers.pop().expect("settings read fixture")
    else {
        panic!("settings inventory document");
    };
    let documents::Document::Settings(first) = *first else { panic!("inventory") };
    assert_eq!(first.newest, 1);
    assert_eq!(world.store.rows, rows);
    assert_eq!(world.store.applied, applied);
    let item = template_edit(&world, 7);
    changed(&change(&mut world, signed, 1, 1, Box::new([item])), 2);
    let rows = world.store.rows.clone();
    world.tool_call_at(NAME, b"settings", br#"{"kind":"inventory"}"#, false);
    let (_, second_key, reads::Answer::Document(second)) = world.settings_answers.pop().expect("settings read fixture")
    else {
        panic!("settings inventory document");
    };
    let documents::Document::Settings(second) = *second else { panic!("fresh inventory") };
    assert_eq!(first_key, second_key);
    assert_eq!(second.newest, 2);
    assert_eq!(world.store.rows, rows);
    assert_eq!(world.answers.len(), 0);
    // Engine 6 step 3 settles the dead engine/in-process claim: phase, retry, reserve and activity change durably.
    world.broken();
}

#[test]
fn a_forgotten_revision_read_names_the_oldest_kept() {
    let (mut world, signed, _) = settings_run(true, Some(2));
    for against in 1..=4 {
        let item = template_edit(&world, u64::from(against));
        changed(
            &change(
                &mut world,
                signed,
                u8::try_from(against).expect("settings read fixture"),
                against,
                Box::new([item]),
            ),
            against + 1,
        );
    }
    assert_eq!(
        run_read(&mut world, br#"{"kind":"revision","number":2}"#),
        core::SettingsAnswer::Revision(reads::RevisionAnswer::Forgotten { oldest: 3 })
    );
    // Revision one remains held by this goal even outside history.
    assert!(
        matches!(run_read(&mut world, br#"{"kind":"revision","number":1}"#), core::SettingsAnswer::Revision(reads::RevisionAnswer::Revision { revision, .. }) if revision.head.number == 1)
    );
    assert_eq!(
        run_read(&mut world, br#"{"kind":"revision","number":0}"#),
        core::SettingsAnswer::Revision(reads::RevisionAnswer::Unknown)
    );
    let core::SettingsAnswer::Revisions(page) = run_read(&mut world, br#"{"kind":"revisions","before":3}"#) else {
        panic!("held page")
    };
    assert_eq!(page.rows.get(0).expect("settings read fixture").head.number, 1);
    assert!(page.forgotten);
    assert_eq!(page.next, None);
    // Engine 6 step 3 settles the dead engine/in-process claim: phase, retry, reserve and activity change durably.
    world.broken();
}

#[test]
fn settings_reads_wait_when_the_shared_load_slots_are_full() {
    let (mut world, signed, _) = proposing_run(true);
    let slots = run_configuration().1.engine.load_slots;
    world.sign_in = Some(signed);
    world.client_peer = None;
    let mut parties = jig_core_world::reads::Parties::new(world.store.applied);
    parties.hold_loads = true;
    world.reads = Some(parties);
    for number in 1..=slots {
        jig_core_world::reads::ask(&mut world, u64::from(number), reads::Read::Revision { number: 1 });
    }
    world.tool_call_at(1, b"settings", br#"{"kind":"revision","number":1}"#, false);
    world.tool_call_at(2, b"settings", br#"{"kind":"proposal","task":99,"number":99}"#, false);
    assert!(world.answers.is_empty(), "neither tool call is refused for read room");
    assert!(world.settings_answers.is_empty(), "revision awaits room");
    assert!(world.proposal_reads.is_empty(), "proposal awaits room");
    jig_core_world::reads::complete(&mut world);
    assert!(matches!(world.settings_answers.as_slice(), [(_, _, reads::Answer::Revision(_))]));
    assert!(matches!(world.proposal_reads.as_slice(), [(_, _, core::ProposalRead::Unknown)]));
    assert!(world.answers.is_empty(), "no busy reply on resumption");
    world.reads = None;
    assert!(matches!(
        run_read(&mut world, br#"{"kind":"revision","number":1}"#),
        core::SettingsAnswer::Revision(reads::RevisionAnswer::Revision { .. })
    ));
    // Engine 6 step 3 settles the dead engine/in-process claim: phase, retry, reserve and activity change durably.
    world.broken();
}

fn run_proposal_read(world: &mut World, proposer: people::Proposer, number: u64) -> core::ProposalRead {
    // Reusing one name must read the current state without keeping a call record.
    const READ_NAME: u32 = 500;
    let (kind, proposer) = match proposer {
        people::Proposer::Task(task) => ("task", task),
        people::Proposer::Party(party) => ("party", party),
    };
    let input = format!(r#"{{"kind":"proposal","{kind}":{proposer},"number":{number}}}"#);
    let rows = world.store.rows.clone();
    let applied = world.store.applied;
    world.tool_call_at(READ_NAME, b"settings", input.as_bytes(), false);
    assert_eq!(world.store.rows, rows);
    assert_eq!(world.store.applied, applied);
    let answer = world.proposal_reads.pop().expect("proposal read answer").2;
    let (text, error): (&[u8], bool) = match &answer {
        core::ProposalRead::Waiting(_) => (b"Proposal waiting", false),
        core::ProposalRead::Decided(_) => (b"Proposal decided", false),
        core::ProposalRead::Unknown => (b"Unknown proposal", true),
    };
    let core::SettledAnswer::Host { body, error: rendered_error } =
        &world.host_answers.last().expect("rendered proposal").1.answer
    else {
        panic!("host answer")
    };
    assert_eq!((body.as_ref(), *rendered_error), (text, error));
    answer
}

fn assert_waiting_matches_party(world: &mut World, signed: u64, proposer: people::Proposer, proposal: u64) {
    let reads::Answer::Document(document) = read(world, signed, reads::Read::Proposal { proposer, proposal }) else {
        panic!("waiting party proposal")
    };
    let documents::Document::Proposal(mut value) = *document else { panic!("proposal document") };
    value.acts = skein_lib::List::with_capacity(0);
    assert_eq!(run_proposal_read(world, proposer, proposal), core::ProposalRead::Waiting(*value));
}

fn assert_decided_matches_party(world: &mut World, signed: u64, proposer: people::Proposer, proposal: u64) {
    let reads::Answer::Ended(value) = read(world, signed, reads::Read::Proposal { proposer, proposal }) else {
        panic!("decided party proposal")
    };
    assert_eq!(run_proposal_read(world, proposer, proposal), core::ProposalRead::Decided(*value));
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "the same story checks admission, effects and replay through the scoped acts"
)]
fn a_run_reads_a_proposal_waiting_and_decided() {
    let (mut world, signed, task) = proposing_run(true);
    let item = template_edit(&world, 7);
    let party_proposal = proposed(&propose(&mut world, signed, 1, 1, Box::new([item])));
    assert_waiting_matches_party(&mut world, signed, people::Proposer::Party(OWNER), party_proposal);
    decide(
        &mut world,
        signed,
        2,
        OWNER,
        party_proposal,
        people::ProposalDecision::Reject { reason: b"Keep current settings".as_slice().into() },
        None,
    );
    assert_decided_matches_party(&mut world, signed, people::Proposer::Party(OWNER), party_proposal);
    let item = run_charter(&world, b"Review these instructions");
    let core::CallPart::Proposed { proposal, .. } = run_propose(&mut world, 1, Box::new([item])) else {
        panic!("task proposal")
    };
    let proposer = people::Proposer::Task(task);
    assert_waiting_matches_party(&mut world, signed, proposer, proposal);
    let rejected = ask(
        &mut world,
        signed,
        102,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(people::DEPLOYMENT),
            jig_domain_contract::ops::Op::DecideProposal {
                proposer,
                proposal,
                decision: people::ProposalDecision::Reject { reason: b"Keep current settings".as_slice().into() },
                running: None,
            },
        ),
    );
    assert!(matches!(
        rejected,
        people::Reply::Outcome(people::Outcome::ProposalDecided { choice: people::ProposalChoice::Rejected, .. })
    ));
    assert_decided_matches_party(&mut world, signed, proposer, proposal);
    assert_eq!(run_proposal_read(&mut world, proposer, u64::MAX), core::ProposalRead::Unknown);
    assert_eq!(run_proposal_read(&mut world, people::Proposer::Party(OWNER), u64::MAX), core::ProposalRead::Unknown);
    // A party's ordinary proposal is outside the settings family, live and retained.
    let intent = fixtures::chat(&world, 1, b"Ordinary proposal".as_slice().into());
    let project = intent.project();
    let Some(jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(mut batch) }) =
        intent.ops.into_boxed().into_iter().next()
    else {
        panic!("chat batch")
    };
    batch[0].budget = people::Budget::Named;
    batch[0].authority.spend = 20;
    let ordinary = proposed(&ask(
        &mut world,
        signed,
        103,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(project),
            jig_domain_contract::ops::Op::Propose {
                reason: b"Review".as_slice().into(),
                as_holder: false,
                proposed: jig_domain_contract::ops::Proposed::Batch(jig_domain_contract::ops::Batch::People(batch)),
            },
        ),
    ));
    assert_eq!(run_proposal_read(&mut world, people::Proposer::Party(OWNER), ordinary), core::ProposalRead::Unknown);
    ask(
        &mut world,
        signed,
        104,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(project),
            jig_domain_contract::ops::Op::DecideProposal {
                proposer: people::Proposer::Party(OWNER),
                proposal: ordinary,
                decision: people::ProposalDecision::Reject { reason: b"Keep it".as_slice().into() },
                running: None,
            },
        ),
    );
    assert_eq!(run_proposal_read(&mut world, people::Proposer::Party(OWNER), ordinary), core::ProposalRead::Unknown);

    // A run in another project sees neither a live proposal nor its retained decision.
    let people::Reply::Outcome(people::Outcome::ProjectMade { project: other_project }) = ask(
        &mut world,
        signed,
        105,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Deployment,
            jig_domain_contract::ops::Op::MakeProject { name: "Other".into(), policy: 1, maker: None },
        ),
    ) else {
        panic!("other project")
    };
    world.send(jig_test_domain::Event::Engine(jig_domain_core::Event::Application(application::In::Period {
        project: other_project,
        period: 1,
        budget: 100,
        next: None,
    })));
    let read = fixtures::live_row(&world, task).inbox.last().map(|word| word.number);
    world.turn(1, 0, read, b"Reviewed the decisions");
    let item = run_charter(&world, b"A fresh proposal");
    let part = run_propose(&mut world, 1, Box::new([item]));
    let core::CallPart::Proposed { proposal: waiting, .. } = part else { panic!("fresh proposal: {part:?}") };
    world.park_for_message(0);
    settings_goal(&mut world, signed, other_project, 106, true);
    assert_eq!(run_proposal_read(&mut world, proposer, waiting), core::ProposalRead::Unknown);
    assert_eq!(run_proposal_read(&mut world, proposer, proposal), core::ProposalRead::Unknown);
    world.broken();
}
