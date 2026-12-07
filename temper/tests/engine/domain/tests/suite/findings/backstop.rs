//! Unheard finding deliveries are checked on their own clock (domain/finding-holdings.md, 8 and 11).
use super::*;
mod clock;
use crate::forge_routes::{park_after_turn, red_findings};
use jig_domain_contract::ops::{Act, Actor, MessageKind, Op};
use skein_fake_forge_domain as fake;
use skein_lib::Duration;
use temper_engine_domain_world::{
    forge_routes::World,
    tier_runs::{LANDING_TICKS, RUN_TICKS, task, tier, until},
};

const PACE: Duration = Duration::from_secs(30 * 60);
const SIGNAL: &[u8] = b"You hold ";
const RED: &[u8] = b"finding 1/1: red, high, no area: 1 test fails in slow since ";
const FLAKE: &[u8] = b"finding 1/2: flake, low, no area: 1 test flaked in slow run 2";
const WORDS: &[u8] = b"Some other work";

fn incident(clipped: bool) -> (World, engine::Assignment) {
    let room = b"What you hold, oldest first:\n".len() + RED.len() + b"0123456789ab landed\nand 1 more.\n".len();
    let brief = clipped.then_some(u32::try_from(room).expect("one line and its cut marker"));
    let (mut world, triager) = red_findings::incident_world(brief);
    let first = world.assigned.iter().find(|run| run.task == triager).expect("first triager run").clone();
    if clipped {
        world.send(engine::Event::Party(engine::PartyInput::Act {
            act: Box::new(Act::one(
                Actor::Party {
                    reply: ReplyTo::new(Token::new(98)),
                    sign_in: world.signed_in.expect("project owner"),
                    key: [98; 16],
                },
                jig_domain_contract::requests::ApplicationScope::Project(1),
                Op::Message { task: triager, kind: MessageKind::Words, words: WORDS.into() },
            )),
            carrying: None,
            models: Box::new([]),
            kinds: Box::new([]),
        }));
        until(&mut world, LANDING_TICKS, "other words wait for the next run", |world| {
            task(world, triager).inbox.iter().any(|word| word.words.as_ref() == WORDS)
        });
    }
    fake::set_workflow_flaky(
        &mut world.fake,
        &world.fake_env,
        b"org/repo",
        b"slow.yml",
        &[b"suite.flake".as_slice().into()],
    );
    fake::advance(&mut world.fake, &world.fake_env, b"org/repo", b"main", b"failures", b"suite.red\n", 1)
        .expect("an outside landing");
    until(&mut world, RUN_TICKS * 3, "the after-landing run files a red and a flake", |world| {
        let count = red_findings::findings(world).len();
        assert_ne!(count, 1, "red and flake appear in the same commit");
        tier(world).record.sequence == 2 && count == 2
    });
    let rows = red_findings::findings(&world);
    assert_eq!(
        rows.iter().map(|row| row.kind).collect::<Vec<_>>(),
        [forge::FindingKind::Red, forge::FindingKind::Flake]
    );
    assert_eq!(rows[0].at, rows[1].at);
    assert_eq!(
        rows[0].holding.as_ref().expect("red holding").since,
        rows[1].holding.as_ref().expect("flake holding").since
    );
    park_after_turn(&mut world, &first, None, 0);
    until(&mut world, LANDING_TICKS, "the next triager run", |world| {
        world.assigned.iter().any(|run| run.task == triager && run.attempt > first.attempt)
    });
    let next = world.assigned.iter().rev().find(|run| run.task == triager).expect("next triager run").clone();
    (world, next)
}

fn holdings_section(run: &engine::Assignment) -> &[u8] {
    for section in &run.sections {
        if section.kind == engine::BriefKind::Core(jig_domain_brief::Core::Holdings)
            && let engine::BriefBody::Text(words) = &section.body
        {
            return words;
        }
    }
    panic!("the triager's brief lists its holdings: {:?}", run.sections);
}

#[test]
fn a_red_and_a_flake_are_both_offered_and_heard() {
    let (mut world, run) = incident(false);
    let page: Vec<_> = run.messages.iter().filter(|word| word.kind == tasks::MessageKind::Holding).collect();
    assert_eq!(page.len(), 2);
    assert!(page[0].words.strip_prefix(SIGNAL).is_some_and(|line| line.starts_with(RED)), "{:?}", page[0]);
    assert!(page[1].words.ends_with(FLAKE));
    let text = holdings_section(&run);
    assert_holdings(text, FLAKE);
    world.scripted_read_inbox(&run);
    assert_incident_receipts(&world, &run, false);
    world.jump(PACE);
    for _ in 0..8 {
        temper_engine_domain_world::tier_runs::tick(&mut world);
    }
    assert!(!task(&world, run.task).inbox.iter().any(|word| word.words.starts_with(SIGNAL)));
}

#[test]
fn only_the_finding_outside_the_offer_is_signalled() {
    let (mut world, run) = incident(true);
    let [ordinary] = run.messages.as_ref() else { panic!("ordinary words fill the page: {:?}", run.messages) };
    assert_eq!(ordinary.words.as_ref(), WORDS);
    let text = holdings_section(&run);
    assert_holdings(text, b"and 1 more.");
    world.scripted_read_inbox(&run);
    assert_incident_receipts(&world, &run, true);
    let (_, unread) = discussed(&world);
    let due = unread.due.expect("unheard flake's due");
    let until_due = due.as_nanos() - world.env.wall.as_nanos();
    world.jump(Duration::from_nanos(until_due - world.tick_interval.as_nanos()));
    for _ in 0..8 {
        temper_engine_domain_world::tier_runs::tick(&mut world);
    }
    let signals: Vec<_> = task(&world, run.task).inbox.iter().filter(|word| word.words.starts_with(SIGNAL)).collect();
    let [signal] = signals.as_slice() else { panic!("one backstop signal due, got {signals:?}") };
    assert_eq!(signal.words.as_ref(), b"You hold 1 finding not heard yet: finding 1/2.");
    assert_eq!(signal.at, due);
}

fn assert_holdings(text: &[u8], last_line: &[u8]) {
    let lines: Vec<_> = text.split(|&byte| byte == b'\n').collect();
    let [heading, red, last, end] = lines.as_slice() else { panic!("two lines and a heading: {lines:?}") };
    assert_eq!(*heading, b"What you hold, oldest first:");
    assert!(red.starts_with(RED));
    assert_eq!(*last, last_line);
    assert_eq!(*end, b"");
}

fn discussed(world: &World) -> (forge::FindingHolding, forge::FindingHolding) {
    let rows = red_findings::findings(world);
    (rows[0].holding.clone().expect("red holding"), rows[1].holding.clone().expect("flake holding"))
}

fn assert_incident_receipts(world: &World, run: &engine::Assignment, clipped: bool) {
    let (red, flake) = discussed(world);
    let receipts = [&red, &flake];
    for held in receipts.iter().take(if clipped { 1 } else { 2 }) {
        assert!(matches!(held.state, forge::HoldingState::Heard { attempt, .. } if u64::from(attempt) == run.attempt));
        assert_eq!(held.due, None);
    }
    if clipped {
        assert_eq!(flake.state, forge::HoldingState::Delivered);
    }
}

#[test]
fn tier_verdict_red_and_flake_both_keep_runs() {
    let (world, _run) = incident(false);
    let rows = red_findings::findings(&world);
    let proofs: Vec<_> = rows.iter().map(|row| row.proof.clone()).collect();
    let runs = Some(forge::ProofChoice { proof: forge::FindingProof::Runs, why: None });
    assert_eq!(proofs, [runs.clone(), runs]);
}
