//! A routed goal can hand its findings back (temper/docs/design/domain/finding-acceptance.md, 4).
use super::{Until, World, engine, escalations, forge_top as forge, news, repairs, task};
use crate::forge_routes::{goal_branch, goal_landing};
use forge::settings::{AreaOwner, ProjectTriager, Value};
use temper_engine_domain_world::starting::send_application;

const WHY: &str = "not this goal's";

fn return_call(goal: &engine::Assignment, number: u32) -> engine::Tool {
    repairs::call(goal, &format!(r#"{{"act":"return","number":{number},"why":"{WHY}"}}"#)).tool
}

fn assert_answer(answer: &engine::CallAnswer, expected: &str, error: bool) {
    let rendered = temper_engine_smith::answer(answer);
    assert_eq!((rendered.text(), rendered.error()), (expected.as_bytes(), error));
}

fn assert_returned(world: &World, number: u32, goal: u64, owner: u64, before: &forge::Finding) {
    let after = repairs::row(world, number);
    assert_eq!((after.state, after.goal), (forge::FindingState::New, None));
    assert_eq!((after.hander, after.why.as_deref()), (Some(forge::Filer::Task(goal)), Some(WHY.as_bytes())));
    assert_eq!((&after.area, after.claims, &after.claim), (&before.area, before.claims, &before.claim));
    assert_eq!(
        crate::findings::finding_read(&world.root, 1, number).expect("returned finding").row.holder,
        forge::Holder::Task(owner)
    );
    let held = after.holding.as_ref().expect("return starts a holding");
    assert_eq!(held.holder, Some(owner));
    assert_eq!(held.state, forge::findings::HoldingState::Delivered);
    assert!(held.generation > before.holding.as_ref().map_or(0, |holding| holding.generation));
    let subject = forge::findings::holding_subject(1, number);
    assert!(task(world, owner).connector_holdings().iter().any(|entry| entry.subject == subject));
    let line = format!("Handed on by task {goal}: {WHY}");
    assert!(news(world, owner).iter().any(|word| {
        word.words.starts_with(format!("Finding 1/{number} is yours:").as_bytes())
            && std::str::from_utf8(&word.words).expect("finding news is text").lines().nth(2) == Some(line.as_str())
    }));
}

#[test]
fn a_goal_returns_qa_to_its_owner_with_the_claim_and_a_new_holding() {
    let (mut world, owner) = repairs::world_with(true, false, 1);
    let goal = repair(&mut world, &owner);
    let without_area = qa_routed(&mut world, &goal, 109, "");
    let branch = goal.workspace.repositories[0].push.as_deref().expect("repair branch");
    let words =
        format!("Fix checkout\n\nFixes-finding: {without_area}\nFinding-test: {without_area} suite.findings::claimed");
    let (change, producer) =
        goal_landing::start_goal_child(&mut world, &goal, branch, 180, words.as_bytes(), b"fix", b"");
    goal_landing::finish_goal_change(&mut world, change, &producer);
    let before = repairs::row(&world, without_area).clone();
    assert!(before.claim.is_some() && before.area.is_none());
    check_qa_return(&mut world, &goal, owner.task, 181, &before);

    // The area takes precedence over the now-different triager.
    repairs::save(&mut world, 14, &escalations::areas(AreaOwner::Task(owner.task)), 107);
    repairs::save(&mut world, 15, &Value::ProjectTriager(ProjectTriager { owner: AreaOwner::Role(0) }), 108);
    let with_area = qa_routed(&mut world, &goal, 110, r#", "area":"tests""#);
    let before = repairs::row(&world, with_area).clone();
    assert_eq!(before.area.as_deref(), Some(b"tests".as_slice()));
    check_qa_return(&mut world, &goal, owner.task, 182, &before);
    world.close();
}

fn qa_routed(world: &mut World, goal: &engine::Assignment, key: u8, area: &str) -> u32 {
    let input = format!(
        r#"{{"act":"file","kind":"qa","severity":"low","title":"A test failed","body":"Try a fresh start"{area}}}"#
    );
    let file = escalations::finding_call(world, goal, u64::from(key), &input);
    let reply = escalations::reply(&file);
    assert!(matches!(reply.result, Ok(forge::FindingDone::Filed(_))), "{file:?}");
    let number = reply.number;
    send_application(
        world,
        key,
        u64::from(key),
        engine::Application::TriageFinding(forge::TriageFinding {
            project: 1,
            number,
            act: forge::Triage::Route(goal.task),
        }),
    );
    world.until(Until::Ready);
    let row = repairs::row(world, number);
    assert_eq!((row.state, row.goal), (forge::FindingState::Routed, Some(goal.task)));
    number
}

fn check_qa_return(world: &mut World, goal: &engine::Assignment, owner: u64, call: u64, before: &forge::Finding) {
    let number = before.number;
    let answer = world.scripted_call(goal, call, return_call(goal, number));
    assert_answer(&answer, &format!("Returned finding 1/{number}; it is task {owner}'s."), false);
    assert_returned(world, number, goal.task, owner, before);
    let show = escalations::finding_call(world, goal, call + 10, &format!(r#"{{"act":"show","number":{number}}}"#));
    let shown = temper_engine_smith::answer(&show);
    assert!(!shown.error());
    let why = format!("why: {WHY}");
    assert!(std::str::from_utf8(shown.text()).expect("finding show is text").lines().any(|line| line == why));
}

fn repair(world: &mut World, triager: &engine::Assignment) -> engine::Assignment {
    let call = repairs::call(triager, r#"{"act":"repair","numbers":[1],"words":"Fix the remaining failure."}"#);
    let goal = repairs::made(&world.scripted_call(triager, 170, call.tool));
    repairs::assignment(world, goal)
}

#[test]
fn return_refuses_missing_unrouted_and_another_tasks_finding() {
    let (mut world, triager) = repairs::world_with(true, false, 2);
    let goal = repair(&mut world, &triager);
    let before = [repairs::row(&world, 1).clone(), repairs::row(&world, 2).clone()];
    for (call, number, expected) in [
        (171, 90, "no finding".into()),
        (172, 2, "finding 1/2 is not routed to you: it is new".into()),
        (173, 1, format!("finding 1/1 is routed to task {}, not to you", goal.task)),
    ] {
        let answer = world.scripted_call(&triager, call, return_call(&triager, number));
        assert_answer(&answer, &expected, true);
        assert_eq!(repairs::row(&world, 1), &before[0]);
        assert_eq!(repairs::row(&world, 2), &before[1]);
    }
    world.close();
}

#[test]
fn returning_a_red_repair_releases_its_cap_without_losing_blame_or_prior_failures() {
    let (mut world, triager) = repairs::world_with(true, true, 1);
    let goal = repair(&mut world, &triager);
    let before = repairs::row(&world, 1).clone();
    assert!(before.blame.is_some());
    let mut repair = before.repair.clone().expect("the routed repair");
    assert!(repair.until.is_some() && !repair.failing.is_empty());
    let branch = goal.workspace.repositories[0].push.as_deref().expect("repair branch");
    let head = goal_branch::branch_tip(&mut world, branch);
    let answer = world.scripted_call(&goal, 180, return_call(&goal, 1));
    assert_answer(&answer, &format!("Returned finding 1/1; it is task {}'s.", triager.task), false);
    assert_returned(&world, 1, goal.task, triager.task, &before);
    repair.until = None;
    repair.judging = None;
    let returned = repairs::row(&world, 1);
    assert_eq!(returned.blame, before.blame);
    assert_eq!(returned.repair.as_ref(), Some(&repair));
    assert_eq!(goal_branch::branch_tip(&mut world, branch), head);
    world.close();
}
