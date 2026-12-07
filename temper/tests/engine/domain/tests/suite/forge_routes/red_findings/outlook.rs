//! A red's outlook is live and only the holder's (temper/docs/design/domain/red-findings.md, 4).
use super::{
    judging::{FIRST, PROJECT, SECOND, TRIAGE_WORDS},
    *,
};
use forge_top::{self as forge, settings as s};
use temper_protocol_reaches::Class;

const ROUTINE: &str = "agents decide, then tell you (routine repairs)";
const NONE_LIVE: &str = "0 of 2";
const SHOW: u64 = 910; // Fresh call identifiers for successive reads in a run.
const LAST: u64 = 999;

pub(super) fn prior(attempts: u8, cancelled: bool) -> forge::FindingRepair {
    forge::FindingRepair {
        answered: false,
        goal: LAST,
        made: true,
        attempts,
        cancelled,
        failing: [b"test a", b"test b", b"test c"].map(|id| Box::from(id.as_slice())).into(),
        until: None,
        judging: None,
    }
}

fn show(world: &mut World, by: &engine::Assignment, number: u32) -> engine::CallAnswer {
    let call = SHOW + u64::from(task(world, by.task).turn());
    escalations::finding_call(world, by, call, &format!(r#"{{"act":"show","number":{number}}}"#))
}

pub(super) fn check(
    world: &mut World,
    triager: &engine::Assignment,
    number: u32,
    repair: &str,
    attempts: &str,
    live: &str,
) {
    let expected = expected(world, triager, repair, attempts, live);
    let answer = show(world, triager, number);
    let rendered = temper_engine_smith::answer(&answer);
    assert!(!rendered.error());
    let suffix = format!("\n\nreproduce\n\n{expected}");
    assert!(
        rendered.text().ends_with(suffix.as_bytes()),
        "want {suffix:?}; got {}",
        String::from_utf8_lossy(rendered.text())
    );
}

fn expected(world: &World, triager: &engine::Assignment, repair: &str, attempts: &str, live: &str) -> String {
    let numbers = task(world, triager.task).numbers;
    let left = numbers.budget - numbers.spent - numbers.spent_below - numbers.reserved;
    format!(
        "Repair: {repair}\nAttempts: {attempts}\nRepairs live: {live}\nFunds: the triager's period leaves {left}, a repair takes {}",
        left / 2
    )
}

#[test]
fn a_reds_outlook_tracks_live_goals_funds_and_repairs_off() {
    let (mut world, triager) = judging::world(TRIAGE_WORDS, None);
    check(&mut world, &triager, FIRST, ROUTINE, NONE_LIVE, NONE_LIVE);
    let first = repair(&mut world, &triager, 180, FIRST);
    let second = repair(&mut world, &triager, 181, SECOND);
    check(
        &mut world,
        &triager,
        FIRST,
        ROUTINE,
        &format!("1 of 2; task {first} is live"),
        &format!("2 of 2 (task {first}, task {second})"),
    );
    assert_eq!(super::super::decided::rows(&world).len(), 2);
    let mut landing = repairs::landing();
    landing.repairs = None;
    let file = temper_engine_domain_world::oracle::config::landing_file(&landing);
    let tip = temper_engine_domain_world::starting::put_files(
        &mut world,
        &[(temper_protocol_temper_dir::LANDING_TOML, &file)],
    );
    let head = translate::commit(tip);
    world.send(engine::Event::Forge(Box::new(forge_top::Event::Hint {
        hint: skein_forge::api::Hint {
            repository: forge_world::REPO,
            change: skein_forge::api::Change::Branch(b"main".as_slice().into()),
            key: None,
        },
    })));
    until(&mut world, LANDING_TICKS, "project two reads repairs off from its home", |world| {
        world
            .root
            .project_temper_revision(PROJECT)
            .is_some_and(|row| row.commit == Some(head) && row.landing_file() == Some(file.as_ref()))
    });
    settle_slow(&mut world, 2);
    world.drain_cut();
    world.restart_same();
    world.until(Until::Ready);
    let answer = show(&mut world, &triager, FIRST);
    assert!(
        temper_engine_smith::answer(&answer)
            .text()
            .ends_with(b"\n\nreproduce\n\nRepair: off: repairs are off in project 2")
    );
    world.close();
}

fn repair(world: &mut World, triager: &engine::Assignment, call: u64, number: u32) -> u64 {
    let input = format!(r#"{{"act":"repair","numbers":[{number}],"words":"Fix the failure"}}"#);
    repairs::made(&escalations::finding_call(world, triager, call, &input))
}

#[test]
fn a_reds_outlook_names_its_attempts_cancellation_and_last_failure() {
    let cases = [
        (
            FIRST,
            prior(2, false),
            "ask first, past its 2 attempts",
            format!("2 of 2; the last, task {LAST}, still failed 3 of its tests"),
        ),
        (
            SECOND,
            prior(1, true),
            "ask first, after task 999 was cancelled",
            format!("1 of 2; the last, task {LAST}, was cancelled"),
        ),
        (6, prior(1, false), ROUTINE, format!("1 of 2; the last, task {LAST}, still failed 3 of its tests")),
    ];
    let findings = cases
        .iter()
        .map(|(number, prior, ..)| forge::Finding { repair: Some(prior.clone()), ..repairs::finding(*number) })
        .collect();
    let (mut world, triager) = repairs::settled_project_two(TRIAGE_WORDS, findings, None);
    for (number, _, reply, attempts) in &cases {
        check(&mut world, &triager, *number, reply, attempts, NONE_LIVE);
    }
    world.close();
}

#[test]
fn escalation_outlook_follows_the_answer_and_repair_needs_no_judgement() {
    let (mut world, triager) = judging::world(TRIAGE_WORDS, None);
    judging::table(&mut world, PROJECT, Class::Ask);
    let answer = escalations::finding_call(&mut world, &triager, 180, escalations::CALL);
    let Ok(forge::FindingDone::Escalated(escalation)) = escalations::reply(&answer).result else {
        panic!("{answer:?}")
    };
    assert!(super::super::decided::rows(&world).is_empty(), "because decision writes no row");
    check(&mut world, &triager, FIRST, &format!("in escalation {escalation}"), NONE_LIVE, NONE_LIVE);
    escalations::report(&mut world, escalation, b"A repair goal", 32);
    check(&mut world, &triager, FIRST, &format!("answered in escalation {escalation}"), NONE_LIVE, NONE_LIVE);
    let input = format!(r#"{{"act":"repair","numbers":[4,5],"words":"Fix both","answered":{escalation}}}"#);
    let answer = escalations::finding_call(&mut world, &triager, 181, &input);
    let goal = repairs::made(&answer);
    assert_eq!(repairs::row(&world, FIRST).goal, Some(goal));
    assert!(super::super::decided::rows(&world).is_empty(), "answered repair on an asking table writes no row");
    world.close();
}

#[test]
fn show_omits_the_outlook_for_other_tasks_and_kinds() {
    let qa = forge::Finding { kind: forge::FindingKind::Qa, signature: None, blame: None, ..repairs::finding(SECOND) };
    let (mut world, triager) = repairs::settled_project_two(TRIAGE_WORDS, vec![repairs::finding(FIRST), qa], None);
    let goal = repair(&mut world, &triager, 180, FIRST);
    let other = repairs::assignment(&mut world, goal);
    for (reader, number) in [(&triager, SECOND), (&other, FIRST)] {
        let answer = show(&mut world, reader, number);
        let rendered = temper_engine_smith::answer(&answer);
        assert!(!rendered.error());
        assert!(rendered.text().ends_with(b"\n\nreproduce"), "no outlook: {answer:?}");
    }
    world.close();
}

#[test]
fn a_party_holder_reads_its_outlook_through_the_forge() {
    let (mut world, triager) = judging::world(TRIAGE_WORDS, None);
    repairs::save_in(&mut world, PROJECT, 14, &escalations::areas(s::AreaOwner::Task(triager.task)), 31);
    let answer = escalations::finding_call(
        &mut world,
        &triager,
        180,
        r#"{"act":"hand","number":4,"area":"owners","why":"Owners decide"}"#,
    );
    assert!(matches!(escalations::reply(&answer).result, Ok(forge::FindingDone::Handed(forge::Holder::Role(0)))));
    world.send(engine::Event::Party(engine::PartyInput::ForgeRead {
        reply: ReplyTo::new(Token::new(850)),
        sign_in: world.signed_in.expect("owner"),
        scope: people::ApplicationScope::Project(PROJECT),
        query: engine::ForgeRead::Finding { project: PROJECT, number: FIRST },
    }));
    until(&mut world, LANDING_TICKS, "party finding read", |world| !world.finding_reads.is_empty());
    let finding = world.finding_reads.last().unwrap().as_deref().expect("finding 2/4");
    assert_eq!(finding.outlook.as_ref(), expected(&world, &triager, "you decide", NONE_LIVE, NONE_LIVE).as_bytes());
    world.close();
}
