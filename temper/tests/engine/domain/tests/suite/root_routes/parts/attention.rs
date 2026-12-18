//! Attention comes from a piece's live task tree and forge records.
use super::*;
use crate::forge_routes::{change_tool, goal_landing, reviews};
use jig_client_protocol_wire as jig;
use jig_domain_contract::{
    ops::{Act, Actor, Op},
    requests::ApplicationScope,
};
use skein_fake_forge_domain::api as raw;
use temper_engine_domain_forge_change as change;

const CHANNEL: Token = Token::new(7);
const PROJECT: u32 = 1;
const GOAL_WATCH: Token = Token::new(831);
const MILESTONE_WATCH: Token = Token::new(832);
const CHANGE_WATCH: Token = Token::new(833);
const GOAL_BUDGET: u64 = 300;
const WATCH_ROWS: u32 = 8; // Room for the fixture's four task lines.
const HOLD_TICKS: u32 = 200; // The fixture's forge observation horizon.

struct Piece {
    milestone: u64,
    goal: u64,
    change: u64,
}

impl Piece {
    fn rows(&self) -> [(Token, u32, u64); 3] {
        [
            (GOAL_WATCH, wire::GOAL_PART, self.goal),
            (MILESTONE_WATCH, wire::MILESTONE_PART, self.milestone),
            (CHANGE_WATCH, wire::CHANGE_PART, self.change),
        ]
    }
}

fn story() -> (World, Piece, engine::Assignment) {
    let mut world = milestones::world();
    let milestone = milestones::milestone(&mut world, b"Watch the phase of its change");
    let goal = milestones::goal_with_budget(&mut world, 181, milestone, false, b"Land the fix", GOAL_BUDGET);
    let before = world.assigned.len();
    let engine::CallAnswer::Delegated(made) = change_tool::change(&mut world, &goal, 93, None, b"Small fix") else {
        panic!("change delegated")
    };
    let change = made[0].task;
    let producer = reviews::next_assignment(&mut world, before);
    (world, Piece { milestone, goal: goal.task, change }, producer)
}

fn failed_producer() -> (World, Piece, engine::Assignment, w::AttentionForgeHeld, u64) {
    let (mut world, piece, producer) = story();
    let goal = world.assigned.iter().find(|run| run.task == piece.goal).expect("goal assignment").clone();
    answer(
        &mut world,
        &producer,
        5,
        tasks::End::Finished {
            result: tasks::TaskResult::Failure { reason: b"Could not make the fix".as_slice().into() },
            cancel_delegates: false,
        },
    );
    for _ in 0..HOLD_TICKS {
        let task = live_task(&world, piece.change);
        if let tasks::Escalation::Waiting { revision, holder: tasks::EscalationHolder::Task(holder), .. } =
            task.escalation
            && holder == piece.goal
        {
            assert_eq!(task.revisions.hold, revision);
            let row = world.store.change(piece.change).expect("forge change");
            let change::State::Held { hold, .. } = row.change.state else { panic!("failed forge change") };
            assert_eq!(hold.cause, change::Cause::Failed);
            let expected = w::AttentionForgeHeld { since: hold.since.as_nanos(), hold: w::Hold::Failed };
            return (world, piece, goal, expected, revision);
        }
        world.tick();
    }
    panic!("the failed change never escalated to its goal: {:?}", live_task(&world, piece.change).escalation);
}

fn repairing() -> (World, Piece, engine::Assignment, Box<[u8]>) {
    let (mut world, piece, producer) = story();
    let row = world.store.change(piece.change).expect("forge change");
    let at = world.assigned.len();
    let base = goal_branch::branch_tip(&mut world, &row.base);
    goal_landing::status(&mut world, base, raw::Check::Passed);
    let head = world.worker_commit(base, b"file", b"fix");
    world.run_push(&producer, &row.branch, head, 1);
    goal_landing::status(&mut world, head, raw::Check::Failed);
    answer(&mut world, &producer, 5, tasks::End::Finished { result: pushed(&row), cancel_delegates: false });
    let repair = reviews::next_assignment(&mut world, at);
    let branch = row.branch;
    (world, piece, repair, branch)
}

fn pushed(row: &temper_engine_domain_forge::ChangeRow) -> tasks::TaskResult {
    tasks::TaskResult::Change {
        raised: Box::new([]),
        title: tasks::ChangeTitle::new(b"Small fix".as_slice().into()),
        connector: 0,
        kind: 2,
        resource: temper_engine_domain_forge::tag(row.repository.forge, row.repository.repository),
        words: b"pushed".as_slice().into(),
    }
}

fn answer(world: &mut World, run: &engine::Assignment, spent: u64, end: tasks::End) {
    let event = world.protocol.answer(CHANNEL, run.task, run.attempt, spent, end, engine::Parts::none());
    world.send(event);
    world.until(Until::Ready);
}

fn for_task(world: &World, kind: u32, task: u64) -> d::TaskQuery {
    let record = live_task(world, task);
    let mut query = query(kind);
    query.requester = Some(record.requester);
    query.root = Some(record.root);
    query.label = Some(record.label);
    query
}

fn decode(line: &d::TaskLine, kind: u32) -> Option<w::Attention> {
    let mut reader = Reader::new(bytes(line));
    match kind {
        wire::GOAL_PART => w::GoalPart::decode(&w::CEILINGS, &mut reader).expect("goal part").attention,
        wire::MILESTONE_PART => w::MilestonePart::decode(&w::CEILINGS, &mut reader).expect("milestone part").attention,
        wire::CHANGE_PART => w::ChangePart::decode(&w::CEILINGS, &mut reader).expect("change part").attention,
        _ => panic!("kind with no attention"),
    }
}

pub(crate) fn read_attention(world: &mut World, kind: u32, task: u64) -> Option<w::Attention> {
    let query = for_task(world, kind, task);
    let reads::Answer::Tasks(page) = world.party_read(reads::Read::Tasks { query, live: None, ended: None }) else {
        panic!("task query")
    };
    decode(page.live.iter().find(|line| line.chip.number == task).expect("task query row"), kind)
}

pub(crate) fn watch_attention(world: &mut World, watcher: Token, kind: u32, task: u64) {
    let query = for_task(world, kind, task);
    world.send(engine::Event::Party(engine::PartyInput::Watch {
        watcher,
        sign_in: world.signed_in.expect("owner"),
        subject: d::Watched::Query { query },
        window: d::Window { rows: WATCH_ROWS, after: None },
    }));
    world.until(Until::Ready);
}

pub(crate) fn acknowledge(world: &mut World, watcher: Token) {
    world.documents.retain(|(name, _)| *name != watcher);
    world.send(engine::Event::Party(engine::PartyInput::Delivered { watcher }));
    world.until(Until::Ready);
}

fn delivered_line(world: &World, watcher: Token, task: u64) -> Option<&d::TaskLine> {
    world.documents.iter().rev().find_map(|(name, doc)| match doc {
        d::Document::Lines(lines) if *name == watcher => lines.lines.iter().find(|line| line.chip.number == task),
        _ => None,
    })
}

pub(crate) fn delivered_attention(world: &World, watcher: Token, kind: u32, task: u64) -> Option<w::Attention> {
    let line = delivered_line(world, watcher, task)
        .unwrap_or_else(|| panic!("no query delivery for {watcher:?}, task {task}"));
    decode(line, kind)
}

fn assert_reads(world: &mut World, piece: &Piece, expected: Option<&w::Attention>) {
    for (_, kind, task) in piece.rows() {
        assert_eq!(read_attention(world, kind, task).as_ref(), expected, "kind {kind}, task {task}");
    }
}

fn expect_watched(world: &mut World, watcher: Token, kind: u32, task: u64, expected: &w::Attention) {
    let mut last = None;
    for _ in 0..HOLD_TICKS {
        if world.documents.iter().any(|(name, _)| *name == watcher) {
            if let Some(line) = delivered_line(world, watcher, task)
                && matches!(line.parts.get(0), Some(d::RowPart::Made(_)))
            {
                last = decode(line, kind);
            }
            acknowledge(world, watcher);
            if last.as_ref() == Some(expected) {
                return;
            }
        } else {
            world.tick();
        }
    }
    panic!("watched kind {kind}, task {task}: expected {expected:?}; last made part had {last:?}");
}

fn ask(world: &mut World, key: u8, op: Op) {
    world.send(engine::Event::Party(engine::PartyInput::Act {
        act: Box::new(Act::one(
            Actor::Party {
                reply: ReplyTo::new(Token::new(u64::from(key))),
                sign_in: world.signed_in.expect("owner"),
                key: [key; 16],
            },
            ApplicationScope::Project(PROJECT),
            op,
        )),
        carrying: None,
        models: Box::new([]),
        kinds: Box::new([]),
    }));
    world.until(Until::Ready);
}

fn close_piece(world: &mut World, piece: &Piece) {
    ask(world, 96, Op::Cancel { task: piece.milestone, reason: b"Fixture done".as_slice().into(), grace: None });
    for run in world.assigned.clone() {
        let key = Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Live(run.task)));
        if let Some(Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(row)))) = world.store.rows.get(&key)
            && tasks::run_attempt(&row.phase) == Some(run.attempt)
        {
            answer(world, &run, 0, tasks::End::Parked);
        }
    }
    world.close();
}

fn stop(world: &mut World, task: u64) -> (w::Attention, u64) {
    ask(world, 94, Op::Stop { task, reason: b"Park the fix".as_slice().into() });
    let row = live_task(world, task);
    let category = jig::HoldCategory::Placed(jig::HoldCategoryPlaced { hold: row.placed.expect("placed hold") });
    let since = row.held_since.unwrap_or(row.phase_since).as_nanos();
    let held = w::Attention::Held(w::AttentionHeld {
        task,
        since,
        hold: category.encode(&jig::CEILINGS).expect("encode hold category"),
    });
    (held, row.revisions.hold)
}

#[test]
fn a_jig_hold_reaches_its_change_goal_and_milestone_parts() {
    let (mut world, piece, producer) = story();
    let (held, revision) = stop(&mut world, piece.change);
    assert_reads(&mut world, &piece, Some(&held));
    answer(&mut world, &producer, 0, tasks::End::Parked);
    watch_attention(&mut world, GOAL_WATCH, wire::GOAL_PART, piece.goal);
    acknowledge(&mut world, GOAL_WATCH);
    ask(&mut world, 95, Op::Release { task: piece.change, revision, again: None });
    assert_eq!(delivered_attention(&world, GOAL_WATCH, wire::GOAL_PART, piece.goal), None);
    assert_reads(&mut world, &piece, None);
    close_piece(&mut world, &piece);
}

#[test]
fn leaving_ci_repair_refreshes_all_three_parts_watches() {
    const CI_TICKS: u32 = 200; // The repair worlds' CI observation horizon.
    let (mut world, piece, repair, branch) = repairing();
    assert_reads(&mut world, &piece, Some(&w::Attention::Repairing(w::AttentionRepairing { why: w::Reason::Ci })));
    for (watcher, kind, task) in piece.rows() {
        watch_attention(&mut world, watcher, kind, task);
        acknowledge(&mut world, watcher);
    }
    let head = goal_branch::branch_tip(&mut world, &branch);
    goal_landing::status(&mut world, head, raw::Check::Passed);
    // Keep the change live after the repair: landing is not part of this test.
    world.root.hold_landings(true);
    world.advance_ticks(CI_TICKS);
    let result = pushed(&world.store.change(piece.change).expect("forge change"));
    answer(&mut world, &repair, 5, tasks::End::Finished { result, cancel_delegates: false });
    let mut cleared = [false; 3];
    for _ in 0..CI_TICKS {
        world.tick();
        for ((watcher, kind, task), cleared) in piece.rows().into_iter().zip(&mut cleared) {
            if world.documents.iter().any(|(name, _)| *name == watcher) {
                *cleared |= delivered_line(&world, watcher, task).is_some_and(|line| {
                    matches!(line.parts.get(0), Some(d::RowPart::Made(_))) && decode(line, kind).is_none()
                });
                acknowledge(&mut world, watcher);
            }
        }
        if cleared == [true; 3] {
            break;
        }
    }
    assert_eq!(
        cleared,
        [true; 3],
        "forge step {:?}",
        world.store.change(piece.change).expect("forge change").change.state,
    );
    close_piece(&mut world, &piece);
}

#[test]
fn a_held_repair_task_outranks_its_changes_repair_step() {
    let (mut world, piece, repair, _) = repairing();
    let (held, _) = stop(&mut world, repair.task);
    assert_reads(&mut world, &piece, Some(&held));
    close_piece(&mut world, &piece);
}

#[test]
fn a_repairing_change_outranks_a_red_blame_in_its_piece() {
    use temper_engine_domain_forge::{Stored, findings as f};
    let (mut world, piece, _, _) = repairing();
    let red = f::Finding {
        filed_tests: None,
        proof: None,
        claims: 0,
        claim: None,
        rate: None,
        trials: None,
        ask: None,
        proved: None,
        escalation: None,
        holding: None,
        project: PROJECT,
        number: 1,
        kind: f::FindingKind::Red,
        severity: f::Severity::High,
        area: None,
        state: f::FindingState::New,
        title: b"Prior landing failed".as_slice().into(),
        body: Box::new([]),
        filer: f::Filer::Task(piece.change),
        at: world.env.wall,
        why: None,
        hander: None,
        goal: None,
        reason: None,
        signature: None,
        seen: None,
        blame: Some(f::FindingBlame {
            strength: f::BlameStrength::Owned,
            landings: Box::new([f::BlamedLanding {
                members: Box::new([]),
                commit: [1; 32],
                goals: Box::new([f::BlamedGoal { goal: piece.goal, milestone: Some(piece.milestone), person: None }]),
            }]),
            moved: None,
        }),
        cleared: None,
        repair: None,
    };
    world.drain_cut();
    world.store.seed(Box::new([Record::Forge { row: Box::new(Stored::Finding(red)) }]), Box::new([]));
    world.restart_same();
    world.until(Until::Ready);
    world.sign_in();
    assert_reads(&mut world, &piece, Some(&w::Attention::Repairing(w::AttentionRepairing { why: w::Reason::Ci })));
    close_piece(&mut world, &piece);
}

#[test]
fn a_forge_hold_stands_for_the_change_tasks_jig_hold() {
    let (mut world, piece, repair, _) = repairing();
    ask(&mut world, 94, Op::Cancel { task: repair.task, reason: b"No repair".as_slice().into(), grace: None });
    answer(&mut world, &repair, 1, tasks::End::Parked);
    world.advance_ticks(HOLD_TICKS);
    let row = world.store.change(piece.change).expect("forge change");
    let change::State::Held { hold, .. } = row.change.state else {
        panic!("expected a forge hold: {:?}", row.change.state)
    };
    assert_reads(
        &mut world,
        &piece,
        Some(&w::Attention::ForgeHeld(w::AttentionForgeHeld { since: hold.since.as_nanos(), hold: w::Hold::Failed })),
    );
    close_piece(&mut world, &piece);
}

#[test]
fn passing_a_failed_change_up_refreshes_its_three_parts() {
    let (mut world, piece, goal, payload, revision) = failed_producer();
    let repairing = w::Attention::ForgeHeldRepairing(payload.clone());
    assert_reads(&mut world, &piece, Some(&repairing));
    for (watcher, kind, task) in piece.rows() {
        watch_attention(&mut world, watcher, kind, task);
        expect_watched(&mut world, watcher, kind, task, &repairing);
    }

    let answer = world.scripted_call(
        &goal,
        95,
        engine::Tool::DecideEscalation { task: piece.change, revision, decision: engine::EscalationDecision::Pass },
    );
    assert!(
        matches!(
            answer,
            engine::CallAnswer::EscalationDecided { outcome: tasks::EscalationOutcome::Passed { .. }, .. }
        ),
        "{answer:?}"
    );
    let expected = w::Attention::ForgeHeld(payload);
    for (watcher, kind, task) in piece.rows() {
        expect_watched(&mut world, watcher, kind, task, &expected);
    }
    assert_eq!(live_task(&world, piece.change).revisions.hold, revision);
    assert_reads(&mut world, &piece, Some(&expected));
    close_piece(&mut world, &piece);
}

#[test]
fn holding_the_goal_refreshes_the_failed_changes_own_part() {
    let (mut world, piece, _goal, payload, revision) = failed_producer();
    watch_attention(&mut world, CHANGE_WATCH, wire::CHANGE_PART, piece.change);
    expect_watched(
        &mut world,
        CHANGE_WATCH,
        wire::CHANGE_PART,
        piece.change,
        &w::Attention::ForgeHeldRepairing(payload.clone()),
    );
    stop(&mut world, piece.goal);
    assert_eq!(live_task(&world, piece.change).revisions.hold, revision);
    let held = w::Attention::ForgeHeld(payload);
    expect_watched(&mut world, CHANGE_WATCH, wire::CHANGE_PART, piece.change, &held);
    assert_eq!(read_attention(&mut world, wire::CHANGE_PART, piece.change), Some(held));
    close_piece(&mut world, &piece);
}

#[test]
fn a_failed_goal_part_does_not_need_a_milestone() {
    const ENDED_AT: Wall = Wall::from_nanos(121);
    let (mut driver, run) = fixture_with(create_report);
    driver.env.wall = ENDED_AT;
    driver.answer(
        CHANNEL,
        run.task,
        run.attempt,
        1,
        tasks::End::Finished {
            result: tasks::TaskResult::Failure { reason: b"No result".as_slice().into() },
            cancel_delegates: false,
        },
        engine::Parts::none(),
    );
    driver.settle();
    let page = read(&mut driver, query(wire::GOAL_PART));
    let reads::EndedGroup::Rows { rows, .. } = &page.ended else { panic!("ended tasks") };
    let part = goal(rows.iter().find(|line| line.chip.number == run.task).expect("ended goal"));
    assert_eq!(part.attention, Some(w::Attention::Failed(w::AttentionFailed { at: Some(ENDED_AT.as_nanos()) })));
}

#[test]
fn an_ordinary_task_has_no_change_attention() {
    let (mut driver, run) = fixture();
    let page = read(&mut driver, query(wire::CHANGE_PART));
    assert_eq!(
        decode(page.live.iter().find(|line| line.chip.number == run.task).expect("task query row"), wire::CHANGE_PART),
        None
    );
}
