//! A finding's holder defers it through its tool and jig (temper/docs/design/domain/finding-holdings.md, 6).
use super::*;
use forge_top::findings::{FindingHeard, FindingHolding, HoldingState};
use skein_lib::Wall;
use temper_engine_domain_world::{
    starting::{HELD_MAIN_GOAL, REPORT_GOAL},
    tier_runs,
};

const CHANNEL: Token = Token::new(7);
const PROJECT: u32 = 2;
const WHY: &str = "grouping with 2/2";
const PACE: Duration = Duration::from_secs(30 * 60);
const HORIZON: Duration = Duration::from_secs(6 * 60 * 60);
const MESSAGE_FINDING: u8 = 174;
const MESSAGE_WHY: &str = "grouping with 2/162";
const GOAL_FINDING: u8 = 1;
const FIRST_GENERATION: u64 = 1; // The triager held the finding before the route.
const LANDED_PATH: &[u8] = b"fix.txt";
const LANDED_CONTENT: &[u8] = b"Correction for the routed finding";

#[test]
fn a_finding_deferred_by_message_keeps_its_reason_and_wakes_owed_when_met() {
    let (mut world, run, receipt, watched) = deferred_by_message();
    let shown = world.scripted_call(
        &run,
        64,
        engine::Tool::Finding(engine::FindingCall::Show { number: u32::from(MESSAGE_FINDING) }),
    );
    let words = temper_engine_smith::answer(&shown);
    assert!(!words.error());
    let expected = format!("deferred until task {watched} ends, because {MESSAGE_WHY}");
    let text = words.text();
    assert!(text.windows(expected.len()).any(|part| part == expected.as_bytes()), "{words:?}");
    park_offline(&mut world, &run);
    finish_watch(&mut world, watched);
    world.until(Until::Ready);
    assert_eq!(live_task(&world, run.task).phase, tasks::Phase::Active(tasks::Active::Due));
    assert_message_owed(&world, receipt);
    world.close();
}

#[test]
fn a_finding_deferred_by_message_returns_to_owed_when_its_watch_is_removed() {
    let (mut world, run, receipt, _) = deferred_by_message();
    let holding = live_task(&world, run.task)
        .connector_holdings()
        .iter()
        .find(|holding| holding.subject.as_ref() == b"finding 2/174")
        .expect("jig keeps the finding");
    let subscription = holding.state.deferral.as_ref().and_then(|defer| defer.condition).expect("watch condition");
    let input = format!(r#"{{"subscription":{subscription}}}"#);
    let (error, words) = super::question_deferrals::host_write(&mut world, &run, b"unsubscribe", input, 2);
    assert!(!error, "{}", String::from_utf8_lossy(&words));
    assert!(
        live_task(&world, run.task)
            .connector_holdings()
            .iter()
            .any(|holding| holding.subject.as_ref() == b"finding 2/174" && holding.state.deferral.is_none())
    );
    assert_message_owed(&world, receipt);
    world.close();
}

fn deferred_by_message() -> (World, engine::Assignment, FindingHeard, u64) {
    let (mut world, first) = settled_baseline(red_findings::triager_after_finding(u32::from(MESSAGE_FINDING) - 1));
    park(&mut world, &first);
    file(&mut world, MESSAGE_FINDING);
    let run = offered(&mut world, &first);
    finish_turn(&mut world, &run, true);
    let number = u32::from(MESSAGE_FINDING);
    let HoldingState::Heard { attempt, at } = finding_holding(&world, number).state else {
        panic!("the fence heard the finding")
    };
    let receipt = FindingHeard { attempt, at };
    let watched = watch_delegate(&mut world, &run);
    let input = format!(
        r#"{{"form":"defer","holding":"finding 2/{number}","words":"{MESSAGE_WHY}","until":{{"task":{watched}}}}}"#
    );
    assert_reply(
        super::question_deferrals::host_write(&mut world, &run, b"message", input, 1),
        false,
        "finding 2/174 deferred",
    );
    let holding = finding_holding(&world, number);
    assert_eq!(
        holding.state,
        HoldingState::Deferred {
            until: tasks::DeferUntil::Task { task: watched },
            words: MESSAGE_WHY.as_bytes().into()
        }
    );
    assert_eq!((holding.heard, holding.due, holding.raised), (Some(receipt), None, false));
    (world, run, receipt, watched)
}

fn assert_message_owed(world: &World, receipt: FindingHeard) {
    let holding = finding_holding(world, u32::from(MESSAGE_FINDING));
    assert_eq!(holding.state, HoldingState::Heard { attempt: receipt.attempt, at: receipt.at });
    assert!(holding.heard.is_none());
    let jig = held_subject(world, holding.holder.expect("owed to the message's holder"), b"finding 2/174");
    assert_eq!(jig.generation, holding.generation);
}

#[test]
fn a_triager_waits_for_a_delegates_result_before_the_finding_wakes_owed() {
    let (mut world, first) = settled_baseline(red_findings::project_two_triager());
    let run = file_and_offer(&mut world, &first);
    let receipt = hear(&mut world, &run);
    let watched = watch_delegate(&mut world, &run);
    defer_task(&mut world, &run, watched, 1);
    assert_admitted(&world, &run, 1, tasks::DeferUntil::Task { task: watched }, Some(receipt));

    finish_turn(&mut world, &run, false);
    park_offline(&mut world, &run);
    assert_eq!(live_task(&world, run.task).phase, tasks::Phase::Active(tasks::Active::Idle));
    assert!(jig_holding(&world, run.task).state.reminder.is_none());
    world.jump(PACE);
    world.until(Until::Ready);
    assert_eq!(live_task(&world, run.task).phase, tasks::Phase::Active(tasks::Active::Idle));
    assert!(jig_holding(&world, run.task).state.reminder.is_none());

    finish_watch(&mut world, watched);
    world.until(Until::Ready);
    let jig = jig_holding(&world, run.task);
    assert_eq!(jig.generation, FIRST_GENERATION);
    assert!(jig.state.deferral.as_ref().unwrap().met.is_some(), "numbered met entry");
    assert_eq!(live_task(&world, run.task).phase, tasks::Phase::Active(tasks::Active::Due));
    assert_owed(&world, receipt);
    world.close();
}

pub(super) fn watch_delegate(world: &mut World, run: &engine::Assignment) -> u64 {
    let requester = live_task(world, run.task).root;
    let tasks::Party::Person(requester) = live_task(world, requester).requester else {
        panic!("the test tree has a person requester")
    };
    let mut delegate =
        temper_engine_domain_world::fixtures::report_delegate(b"Compare a related finding", Box::new([]));
    delegate.executor = tasks::Executor::Person(tasks::PersonAddress::Person(requester));
    delegate.contract = tasks::Contract::Report { words: tasks::REPORT_FLOOR };
    delegate.authority.tools = tasks::Tools(0);
    delegate.authority.budget.spend = 1;
    let answer = world.scripted_call(run, 60, engine::Tool::Delegate { batch: Box::new([delegate]) });
    let engine::CallAnswer::Delegated(made) = answer else { panic!("watched delegate made: {answer:?}") };
    let watched = made[0].task;
    world.until(Until::Ready);
    assert!(live_task(world, watched).ended_at.is_none());

    watched
}

pub(super) fn finish_watch(world: &mut World, task: u64) {
    world.renew_sign_in();
    let row = live_task(world, task);
    review_person(
        world,
        194,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(row.project),
            jig_domain_contract::ops::Op::AnswerPerson {
                task,
                revision: row.revisions.person,
                result: jig_domain_people::PersonResult::Report { words: b"Reviewed".as_slice().into() },
            },
        ),
    );
    world.until(Until::Ready);
}

#[test]
fn an_unmet_task_watch_returns_an_unheard_finding_to_the_reminder_pace() {
    let (mut world, triager) = settled_baseline(red_findings::project_two_triager());
    let watched = watch_delegate(&mut world, &triager);

    // File after the triager's assignment: its brief can't have taken this entry.
    file(&mut world, 1);
    let until = tasks::DeferUntil::Task { task: watched };
    let input = format!(r#"{{"task":{watched}}}"#);
    assert_reply(
        defer(&mut world, &triager, 1, &input, 1),
        false,
        &format!("Deferred finding 2/1 until task {watched} ends: {WHY}."),
    );
    let since = assert_admitted(&world, &triager, 1, until, None);
    finish_turn(&mut world, &triager, false);
    park_offline(&mut world, &triager);
    assert!(jig_holding(&world, triager.task).state.heard.is_none());
    assert!(jig_holding(&world, triager.task).state.reminder.is_none());

    let deadline = since.as_nanos() + HORIZON.as_nanos();
    world.advance_to(skein_lib::Time::from_nanos(deadline - Duration::from_secs(10).as_nanos()));
    world.until(Until::Ready);
    assert!(jig_holding(&world, triager.task).state.reminder.is_none());
    assert!(jig_holding(&world, triager.task).state.deferral.is_some());
    world.advance_to(skein_lib::Time::from_nanos(deadline));
    world.until(Until::Ready);
    let jig = jig_holding(&world, triager.task);
    assert!(jig.state.deferral.is_none());
    assert!(jig.state.reminder.is_some(), "the dead deferral re-enters jig's reminder pace");
    assert!(live_task(&world, watched).ended_at.is_none());
    let receipt = FindingHeard { attempt: u32::try_from(triager.attempt).unwrap(), at: since };
    let jig_heard = jig_holding(&world, triager.task).state.heard.expect("jig receipts the deferring act");
    assert_eq!((jig_heard.attempt, jig_heard.at), (receipt.attempt, receipt.at));
    assert_owed(&world, receipt);

    world.close();
}

#[test]
fn finding_deferral_refusals_leave_both_halves_unchanged() {
    let (mut world, triager) = settled_baseline(red_findings::project_two_triager_with_goal(REPORT_GOAL));
    let triager = file_and_offer(&mut world, &triager);
    hear(&mut world, &triager);
    let goal = goal(&mut world);
    file(&mut world, 2);
    route(&mut world, &triager, 2, forge_top::Triage::Backlog);
    let kept = finding_holding(&world, 1).clone();
    let sent = jig_holding(&world, triager.task).clone();
    // Only kept contracts can send a time to admission.
    let at = later(&world, Duration::from_secs(7 * 60 * 60)).as_nanos();
    let timed = format!(r#"{{"act":"defer","number":1,"until":{{"at":{at}}},"why":"{WHY}"}}"#);
    assert_reply(
        super::question_deferrals::host_write_for_contract(&mut world, &triager, b"finding", timed, 1, 28),
        true,
        "Refused: until at: a deferral waits for an answer or a task's end, never a time",
    );
    assert_reply(
        defer(&mut world, &triager, 1, r#"{"task":9999}"#, 2),
        true,
        "Refused: until task 9999: 9999 is not part of this task's work",
    );
    let input = format!(r#"{{"task":{}}}"#, goal.task);
    assert_reply(
        defer(&mut world, &goal, 1, &input, 1),
        true,
        &format!("finding 2/1 is not yours: its owner is task {}", triager.task),
    );
    assert_reply(defer(&mut world, &triager, 2, &input, 3), true, "finding 2/2 is held by no task");

    assert_eq!(finding_holding(&world, 1), &kept);
    assert_eq!(jig_holding(&world, triager.task), &sent);
    assert_eq!(live_task(&world, goal.task).connector_holdings(), []);
    assert_eq!(finding_holding(&world, 2).state, HoldingState::Settled);
    world.close();
}

#[test]
fn a_route_wakes_the_goal_without_giving_it_a_holding() {
    let (mut world, triager, goal) = routed_finding(REPORT_GOAL);
    let number = u32::from(GOAL_FINDING);
    let holding = finding_holding(&world, number);
    assert_eq!(
        (holding.holder, holding.generation, &holding.state, holding.due),
        (None, FIRST_GENERATION, &HoldingState::Settled, None)
    );
    assert_eq!(live_task(&world, triager.task).connector_holdings(), []);
    assert_eq!(live_task(&world, goal.task).connector_holdings(), []);

    park(&mut world, &goal);
    let goal = next_run(&mut world, &goal);
    assert!(goal.messages.iter().any(|message| message.words.starts_with(b"Finding 2/1 for you: Broken test\n")));
    assert!(!goal.messages.iter().any(|message| message.kind == tasks::MessageKind::Holding));
    assert!(
        goal.sections.iter().all(|section| section.kind != engine::BriefKind::Core(jig_domain_brief::Core::Holdings))
    );

    let show = world.scripted_call(&goal, 62, engine::Tool::Finding(engine::FindingCall::Show { number }));
    let list = world.scripted_call(
        &goal,
        63,
        engine::Tool::Finding(engine::FindingCall::List { state: Some(forge_top::FindingState::Routed), mine: false }),
    );
    let show = temper_engine_smith::answer(&show);
    let list = temper_engine_smith::answer(&list);
    assert!(!show.error() && !list.error());
    let show = str::from_utf8(show.text()).expect("finding show words");
    let list = str::from_utf8(list.text()).expect("finding list words");
    assert!(show.contains("2/1 routed qa"), "{show}");
    assert!(!show.contains("\nholding:"), "{show}");
    assert!(list.contains(&format!("2/1 routed qa high - task {} -: Broken test", triager.task)), "{list}");

    world.close();
}

#[test]
fn a_goal_cannot_defer_the_finding_routed_to_it() {
    let (mut world, triager, goal) = routed_finding(REPORT_GOAL);
    assert_reply(
        defer(&mut world, &goal, u32::from(GOAL_FINDING), &format!(r#"{{"task":{}}}"#, goal.task), 1),
        true,
        "finding 2/1 is held by no task",
    );
    assert_eq!(live_task(&world, triager.task).connector_holdings(), []);
    assert_eq!(live_task(&world, goal.task).connector_holdings(), []);
    world.close();
}

#[test]
fn an_unclaimed_finding_goes_back_when_its_goal_finishes() {
    let (mut world, triager, goal) = routed_finding(REPORT_GOAL);
    world.scripted_read_inbox(&goal);
    goal_landing::finish_goal(&mut world, &goal);

    assert_returned(&world, triager.task, &format!("routed after goal {}'s landing", goal.task));
    world.close();
}

#[test]
fn a_failed_goal_returns_its_finding_to_the_triager() {
    let (mut world, triager, goal) = routed_finding(REPORT_GOAL);
    world.scripted_read_inbox(&goal);
    goal_landing::finish_run(&mut world, &goal, tasks::TaskResult::Failure { reason: b"No result".as_slice().into() });
    tier_runs::until(&mut world, tier_runs::LANDING_TICKS, "goal failed", |world| {
        goal_landing::ended(world, goal.task)
            .is_some_and(|row| matches!(row.phase, tasks::Phase::Ended(tasks::Ending::Failed { .. })))
    });
    world.until(Until::Ready);

    assert_returned(&world, triager.task, &format!("task {} failed", goal.task));
    world.close();
}

fn assert_returned(world: &World, triager: u64, why: &str) {
    let row = finding_row(world, u32::from(GOAL_FINDING));
    assert_eq!(
        (row.state, row.goal, row.hander, row.why.as_deref()),
        (forge_top::FindingState::New, None, None, Some(why.as_bytes()))
    );
    let holding = row.holding.as_ref().expect("a holding starts at the owner");
    let generation = FIRST_GENERATION + 1;
    assert_eq!(
        (holding.holder, holding.generation, &holding.state),
        (Some(triager), generation, &HoldingState::Delivered)
    );
    assert_eq!(jig_holding(world, triager).generation, generation);
    let back = format!("Back: {why}");
    let news = red_findings::news(world, triager);
    assert!(
        news.iter().any(|message| message.words.split(|&byte| byte == b'\n').nth(2) == Some(back.as_bytes())),
        "{news:?}"
    );
}

fn routed_finding(files: &'static [(&'static [u8], &'static [u8])]) -> (World, engine::Assignment, engine::Assignment) {
    let (mut world, triager) = settled_baseline(red_findings::project_two_triager_with_goal(files));
    file(&mut world, GOAL_FINDING);
    let goal = goal(&mut world);
    route(&mut world, &triager, u32::from(GOAL_FINDING), forge_top::Triage::Route(goal.task));
    (world, triager, goal)
}

#[test]
fn a_goal_lands_after_a_person_releases_its_routed_finding_check() {
    let (mut world, triager, goal) = routed_finding(HELD_MAIN_GOAL);
    let branch = goal.workspace.repositories[0].push.as_deref().expect("writable goal branch");
    let head = world.run_push_edit(&goal, branch, LANDED_PATH, LANDED_CONTENT, 1);
    goal_landing::status(&mut world, head, raw::Check::Passed);
    // A real turn takes the route's news so it cannot ask for another run before the closer.
    world.scripted_read_inbox(&goal);
    let closer = goal_closer::make_closer(&mut world, &goal, 65);
    goal_closer::wait_held(&mut world, closer, goal.task);
    let revision = live_task(&world, closer).revisions.hold;
    let released = super::milestones::ask(
        &mut world,
        66,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(PROJECT),
            jig_domain_contract::ops::Op::Release { task: closer, revision, again: None },
        ),
    );
    assert!(matches!(released, jig_domain_people::Outcome::Released { .. }), "{released:?}");
    // Releasing the closer's finding check does not stand in for the landing's agent gate.
    let mut reviewed = None;
    let mut stopped = None;
    goal_landing::wait_finished_goal_with(&mut world, goal.task, |world| {
        // If a wake ran the goal again, acknowledge that attempt's stop at the closer's report.
        if let tasks::Phase::Closing(tasks::Closing { stage: tasks::Stage::Run { attempt }, .. }) =
            live_task(world, goal.task).phase
            && stopped != Some(attempt)
        {
            let terminal =
                world.protocol.answer(CHANNEL, goal.task, attempt, 0, tasks::End::Parked, engine::Parts::none());
            world.send(terminal);
            stopped = Some(attempt);
        }
        let Some(&(task, temper_engine_domain_forge_change::Delegate::Gate { head, .. })) =
            goal_closer::closer_row(world, closer)
                .and_then(|row| row.closer.landing)
                .and_then(|landing| world.store.change_hot(landing))
                .and_then(|landing| landing.delegate.as_ref())
        else {
            return;
        };
        if reviewed == Some(task) {
            return;
        }
        if let Some(run) = world.assigned.iter().find(|run| run.task == task).cloned() {
            reviews::assert_review_head(world, &run, head);
            reviews::finish_review(
                world,
                &run,
                tasks::TaskResult::Verdict { code: 1, fields: Box::new([]), words: b"Approved".as_slice().into() },
            );
            reviewed = Some(task);
        }
    });
    assert!(reviewed.is_some(), "the released landing still needs its own review");

    let main = goal_branch::branch_tip(&mut world, b"main");
    assert_eq!(
        world.fake.object(main).expect("landed tree").tree.get(LANDED_PATH).map(Box::as_ref),
        Some(LANDED_CONTENT)
    );
    assert_returned(&world, triager.task, &format!("goal {} landed without it", goal.task));
    let ended = goal_landing::ended(&world, goal.task).expect("goal ended through its closer");
    assert_eq!(ended.connector_holdings(), []);
    settle_tier(&mut world, 2);
    world.close();
}

fn settled_baseline((mut world, run): (World, engine::Assignment)) -> (World, engine::Assignment) {
    settle_tier(&mut world, 1);
    (world, run)
}

fn settle_tier(world: &mut World, sequence: u64) {
    // These cuts compare finding state, not recovery of a tier still in flight.
    tier_runs::until(world, tier_runs::RUN_TICKS, "tier judged and posted", |world| {
        let tier = tier_runs::tier(world);
        tier.record.sequence == sequence && tier.task.is_none() && tier.posting.is_none()
    });
    tiers::sign_in(world);
}

fn file(world: &mut World, number: u8) {
    let mut filing = crate::findings::file(None);
    filing.project = PROJECT;
    world.send(engine::Event::Party(engine::PartyInput::Application {
        scope: people::ApplicationScope::Project(PROJECT),
        reply_to: ReplyTo::new(Token::new(300 + u64::from(number))),
        sign_in: world.signed_in.expect("project owner"),
        key: [number; 16],
        digest: [number; 32],
        carried: None,
        request: engine::Application::FileFinding(filing),
    }));
    world.until(Until::Ready);
    finding_holding(world, u32::from(number));
}

fn file_and_offer(world: &mut World, first: &engine::Assignment) -> engine::Assignment {
    park(world, first);
    file(world, 1);
    offered(world, first)
}

fn goal(world: &mut World) -> engine::Assignment {
    use temper_engine_domain_world::starting;
    let call = starting::goal_call(
        b"goal",
        PROJECT,
        b"Investigate a finding",
        jig_test_profile::fixtures::Goal { budget: 100, deadline: None, priority: 1 },
    );
    walking::goal_from(world, 94, call)
}

fn route(world: &mut World, run: &engine::Assignment, number: u32, act: forge_top::Triage) {
    let answer = world.scripted_call(run, 61, engine::Tool::Finding(engine::FindingCall::Triage { number, act }));
    let rendered = temper_engine_smith::answer(&answer);
    assert!(!rendered.error(), "{answer:?}");
}

fn offered(world: &mut World, before: &engine::Assignment) -> engine::Assignment {
    let run = next_run(world, before);
    assert!(run.messages.iter().any(|word| word.kind == tasks::MessageKind::Holding), "{:?}", run.messages);
    run
}

fn next_run(world: &mut World, before: &engine::Assignment) -> engine::Assignment {
    let newer = |run: &engine::Assignment| run.task == before.task && run.attempt > before.attempt;
    tier_runs::until(world, tier_runs::LANDING_TICKS, "finding wakes the task", |world| {
        world.assigned.iter().any(newer)
    });
    world.assigned.iter().rev().find(|run| newer(run)).expect("the next assignment").clone()
}

fn finish_turn(world: &mut World, run: &engine::Assignment, take_entries: bool) {
    let completion = live_task(world, run.task).turn() + 1;
    let read =
        if take_entries { run.messages.last().map(|message| message.number) } else { committed_read(world, run) };
    world.send(protocol::turn(CHANNEL, run.task, run.attempt, completion, 0, read, b"Review the finding"));
    world.until(Until::Ready);
    assert_eq!(live_task(world, run.task).turn(), completion);
}

fn park(world: &mut World, run: &engine::Assignment) {
    park_after_turn(world, run, committed_read(world, run), live_task(world, run.task).turn());
    world.until(Until::Ready);
}

// Wait across wall hours without accidentally testing worker liveness.
fn park_offline(world: &mut World, run: &engine::Assignment) {
    world.send(protocol::up(CHANNEL, host::LinkUp::Draining, engine::Parts::none()));
    park(world, run);
    world.send(protocol::lost(CHANNEL));
    world.until(Until::Ready);
}

fn committed_read(world: &World, run: &engine::Assignment) -> Option<u64> {
    use jig_domain_core::{CoreKey, CoreRecord, Key as Core, Record as Row};
    let Some(Record::Core(Row::Core(CoreRecord::RunProof(proof)))) =
        world.store.rows.get(&Key::Core(Core::Core(CoreKey::RunProof(run.task))))
    else {
        panic!("run proof for the holding's holder")
    };
    proof.turn.as_ref().and_then(|turn| turn.read)
}

fn hear(world: &mut World, run: &engine::Assignment) -> FindingHeard {
    finish_turn(world, run, true);
    let heard = jig_holding(world, run.task).state.heard.expect("fence must take the offer");
    let receipt = FindingHeard { attempt: heard.attempt, at: heard.at };
    assert_owed(world, receipt);
    receipt
}

fn later(world: &World, duration: Duration) -> Wall {
    Wall::from_nanos(world.env.wall.as_nanos() + duration.as_nanos())
}

fn defer_task(world: &mut World, run: &engine::Assignment, task: u64, position: u32) {
    assert_reply(
        defer(world, run, 1, &format!(r#"{{"task":{task}}}"#), position),
        false,
        &format!("Deferred finding 2/1 until task {task} ends: {WHY}."),
    );
}

fn defer(world: &mut World, run: &engine::Assignment, number: u32, until: &str, position: u32) -> (bool, Box<[u8]>) {
    let input = format!(r#"{{"act":"defer","number":{number},"until":{until},"why":"{WHY}"}}"#);
    super::question_deferrals::host_write(world, run, b"finding", input, position)
}

fn assert_reply((error, text): (bool, Box<[u8]>), refused: bool, words: &str) {
    assert_eq!((error, text.as_ref()), (refused, words.as_bytes()));
}

fn finding_holding(world: &World, number: u32) -> &FindingHolding {
    finding_row(world, number).holding.as_ref().expect("kept finding holding")
}

fn finding_row(world: &World, number: u32) -> &forge_top::Finding {
    let Some(Record::Forge { row }) =
        world.store.rows.get(&Key::Forge(forge_top::Key::Finding { project: PROJECT, number }))
    else {
        panic!("committed finding 2/{number}");
    };
    let forge_top::Stored::Finding(row) = row.as_ref() else { panic!("finding row") };
    row
}

fn jig_holding(world: &World, task: u64) -> &tasks::ConnectorHolding {
    held_subject(world, task, b"finding 2/1")
}

fn held_subject<'a>(world: &'a World, task: u64, subject: &[u8]) -> &'a tasks::ConnectorHolding {
    let mut holdings =
        live_task(world, task).connector_holdings().iter().filter(|holding| holding.subject.as_ref() == subject);
    let holding = holdings.next().expect("jig keeps the finding for the caller");
    assert!(holdings.next().is_none(), "one holding for the finding");
    holding
}

fn assert_admitted(
    world: &World,
    run: &engine::Assignment,
    generation: u64,
    until: tasks::DeferUntil,
    heard: Option<FindingHeard>,
) -> Wall {
    let jig = jig_holding(world, run.task);
    assert_eq!((jig.connector, jig.generation), (0, generation));
    let deferral = jig.state.deferral.as_ref().expect("jig admitted the deferral");
    assert_eq!(
        (u64::from(deferral.attempt), deferral.until, deferral.words.as_ref()),
        (run.attempt, until, WHY.as_bytes())
    );
    let holding = finding_holding(world, 1);
    assert_eq!(
        (holding.holder, holding.generation, holding.heard, holding.due, holding.raised),
        (Some(run.task), generation, heard, None, false)
    );
    assert_eq!(holding.state, HoldingState::Deferred { until, words: WHY.as_bytes().into() });
    deferral.since
}

fn assert_owed(world: &World, receipt: FindingHeard) {
    let holding = finding_holding(world, 1);
    assert_eq!(holding.state, HoldingState::Heard { attempt: receipt.attempt, at: receipt.at });
    assert_eq!(holding.heard, None);
}
