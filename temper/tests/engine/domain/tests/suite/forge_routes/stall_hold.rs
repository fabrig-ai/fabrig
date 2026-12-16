//! A stalled row holds its task and reaches its deciding holder
//! (temper/docs/design/domain/forge/change/repairs.md; jig/docs/design/domain/tasks/proposals.md).
use super::early_start::{active_without_producer, goal_world_with_report, make, observe_push, stop, stop_task};
use super::questions::{next_producer, row};
use super::*;
use jig_domain_core::{documents, reads};
use temper_engine_domain_forge_change::{Cause, State};
use temper_engine_domain_world::forge_routes::{ChangeOwner, change_method, host_change_owner, start_change_owner};

const CHANNEL: Token = Token::new(7);
const STEPS: u32 = 1000; // A stall's read, durable hold, escalation and worker delivery.

pub(super) fn preparing(goal: bool) -> (World, engine::Assignment, u64, engine::Assignment) {
    preparing_rows(goal, None)
}
fn ci_world(rows: Option<u32>) -> World {
    let world = World::configured_ci(true, true, true);
    if let Some(rows) = rows {
        let mut limits = world.env.limits.forge.client;
        limits.rows = rows;
        world.with_forge_client(limits)
    } else {
        world
    }
}
fn preparing_rows(goal: bool, rows: Option<u32>) -> (World, engine::Assignment, u64, engine::Assignment) {
    let (mut world, owner) = if goal {
        let world = World::configured_limits(
            true,
            true,
            true,
            STEPS,
            Gate::default(),
            None,
            goal_branch::with_goals(StoryLimits { forge_rows: rows, ..StoryLimits::default() }),
        );
        // This stall waits for main's CI rule on a task-by-task goal.
        let mut world = goal_branch::direct_method(world, b"goal");
        world.send(protocol::hello_slots(CHANNEL, 2, Box::new([])));
        let goal = goal_branch::assign_goal(&mut world, 92, goal_branch::goal_request(goal_branch::DEFAULT_WORDS));
        (world, goal)
    } else {
        let world = ci_world(rows);
        let words = world.env.limits.tasks.result_bytes;
        let mut world = change_method(world, ChangeOwner::Untracked, false, words);
        host_change_owner(&mut world);
        let owner = start_change_owner(&mut world, 92, b"Make the fix", tasks::TemplateBudget::AsAllowed { cap: None });
        (world, owner)
    };
    let engine::CallAnswer::Delegated(made) = super::change_tool::change(&mut world, &owner, 93, None, b"Small fix")
    else {
        panic!("change admitted")
    };
    let task = made[0].task;
    let producer = next_producer(&mut world, task);
    (world, owner, task, producer)
}

pub(super) fn waiting(world: &mut World, task: u64, producer: &engine::Assignment, ci: bool) {
    if ci {
        temper_engine_domain_world::kinds::produce(world, task, producer);
    } else {
        // The producer ends successfully but has pushed no head for the change to use.
        let event = world.protocol.answer(
            CHANNEL,
            producer.task,
            producer.attempt,
            5,
            tasks::End::Finished {
                result: tasks::TaskResult::Change {
                    raised: Box::new([]),
                    connector: 0,
                    kind: 2,
                    resource: forge_top::tag(forge_world::REPO.forge, forge_world::REPO.repository),
                    title: tasks::ChangeTitle::new(b"Small fix".as_slice().into()),
                    words: b"done".as_slice().into(),
                },
                cancel_delegates: false,
            },
            engine::Parts::none(),
        );
        world.send(event);
        observe_push(world, producer);
    }
    for _ in 0..STEPS {
        world.tick();
        if world.store.rows.contains_key(&Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Ended(producer.task))))
            && (!ci
                || (matches!(row(world, task).change.state, State::Checking { .. })
                    && row(world, task).change.clock.is_some()))
            && world.store.pending.is_empty()
        {
            break;
        }
    }
    if ci {
        assert!(
            matches!(row(world, task).change.state, State::Checking { .. }),
            "row={:?}; task={:?}",
            row(world, task).change,
            live_task(world, task).phase
        );
    } else {
        assert_eq!(row(world, task).change.state, State::Producing { requested: true });
        assert_eq!(row(world, task).change.last_head, None);
    }
}

fn stall(world: &mut World, task: u64) {
    world.jump(world.env.limits.forge.change_policy.stall);
    for _ in 0..STEPS {
        world.tick();
        if matches!(live_task(world, task).escalation, tasks::Escalation::Waiting { .. }) {
            break;
        }
    }
    assert_stalled(world, task);
}

pub(super) fn assert_stalled(world: &World, task: u64) {
    assert!(
        matches!(
            row(world, task).change.state,
            State::Held { hold: temper_engine_domain_forge_change::Hold { cause: Cause::Stalled, .. }, .. }
        ),
        "{:?}",
        row(world, task).change
    );
    assert!(
        matches!(live_task(world, task).phase, tasks::Phase::Held { why: tasks::Hold::Stalled, .. }),
        "held row must hold its task: {:?}",
        live_task(world, task).phase
    );
}

fn goal_entry(world: &World, task: u64, goal: u64) -> u64 {
    let tasks::Escalation::Waiting { holder, entry, revision, .. } = live_task(world, task).escalation else {
        panic!("stall escalates")
    };
    assert_eq!(holder, tasks::EscalationHolder::Task(goal));
    assert_eq!(revision, live_task(world, task).revisions.hold);
    entry
}

fn heard_live(world: &mut World, goal: &engine::Assignment, entry: u64) {
    for _ in 0..STEPS {
        if world.delivered_messages.get(&(goal.task, goal.attempt)).is_some_and(|words| words.contains(&entry)) {
            break;
        }
        world.tick();
    }
    assert!(
        world.delivered_messages.get(&(goal.task, goal.attempt)).is_some_and(|words| words.contains(&entry)),
        "running goal hears the escalation"
    );
}

fn person_inbox(world: &mut World, task: u64) {
    let tasks::Escalation::Waiting { holder: tasks::EscalationHolder::Person(_), revision, .. } =
        live_task(world, task).escalation
    else {
        panic!("stall reaches a person: {:?}", live_task(world, task).escalation)
    };
    let answer = world.party_read(reads::Read::Inbox {
        group: reads::Group::Escalations,
        filter: reads::Filter { project: Some(1), goal: None },
        from: None,
    });
    let reads::Answer::Page(page) = answer else { panic!("person's escalation inbox: {answer:?}") };
    assert!(
        page.rows.iter().any(|row| matches!(row, reads::PageRow::Inbox(entry)
        if matches!(&entry.task, documents::TaskLink::Live(chip) if chip.number == task)
        && entry.object == documents::InboxObject::Escalation { revision })),
        "inbox: {page:?}"
    );
}

fn close(mut world: World, owner: &engine::Assignment) {
    world.signed_in = None;
    world.sign_in();
    stop(&mut world, owner);
}

fn ordinary_task(world: &mut World, goal: &engine::Assignment) -> engine::Assignment {
    let mut delegate = temper_engine_domain_world::fixtures::report_delegate(b"Prerequisite report", Box::new([]));
    let core = jig_domain_core::test_access::core(world.root.test_engine());
    let work = core.work(goal.task).expect("goal recipes");
    let recipe = work.named(b"report").expect("prerequisite report recipe");
    delegate.recipe = Some(recipe.name.clone());
    delegate.charter = recipe.charter_ref(&work.name);
    delegate.contract = recipe.template.contract.clone();
    delegate.flags = recipe.template.flags;
    delegate.label = recipe.template.label;
    delegate.tracked = recipe.template.tracked;
    delegate.wake = recipe.template.wake;
    delegate.authority = live_task(world, goal.task).authority.clone();
    delegate.authority.delegation = tasks::Delegation { tasks: 0, depth: 0, kinds: Box::new([]) };
    delegate.authority.budget.spend = 10;
    let answer = world.scripted_call(goal, 190, engine::Tool::Delegate { batch: Box::new([delegate]) });
    let engine::CallAnswer::Delegated(made) = answer else { panic!("report admitted: {answer:?}") };
    let task = made[0].task;
    for _ in 0..STEPS {
        if let Some(run) = world.assigned.iter().find(|run| run.task == task) {
            return run.clone();
        }
        world.tick();
    }
    panic!("report assigned")
}

fn finish_dependency(world: &mut World, run: &engine::Assignment, failed: bool) {
    let result = if failed {
        tasks::TaskResult::Failure { reason: b"prerequisite failed".as_slice().into() }
    } else {
        tasks::TaskResult::Report { raised: Box::new([]), words: b"prerequisite done".as_slice().into() }
    };
    let event = world.protocol.answer(
        CHANNEL,
        run.task,
        run.attempt,
        5,
        tasks::End::Finished { result, cancel_delegates: false },
        engine::Parts::none(),
    );
    world.send(event);
    for _ in 0..STEPS {
        world.tick();
        if world.store.rows.contains_key(&Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Ended(run.task)))) {
            return;
        }
    }
    panic!("dependency ended")
}

fn not_held(world: &World, task: u64) {
    assert!(!matches!(row(world, task).change.state, State::Held { .. }));
    assert!(matches!(live_task(world, task).phase, tasks::Phase::Active(_)), "{:?}", live_task(world, task).phase);
    assert!(matches!(live_task(world, task).escalation, tasks::Escalation::Unheld { .. }));
}

pub(super) fn jump(world: &mut World, duration: Duration) {
    world.jump(duration);
    world.tick();
    world.until(Until::Ready);
}

#[test]
fn a_change_after_a_live_agent_waits_without_a_stall_then_stalls_after_its_producer_ends() {
    let (mut world, goal, _, _) = goal_world_with_report();
    let dependency = ordinary_task(&mut world, &goal);
    let task = make(&mut world, &goal, b"Wait for the report", &[dependency.task]);
    let bound = world.env.limits.forge.change_policy.stall;
    jump(&mut world, bound.saturating_add(Duration::from_secs(1)));
    not_held(&world, task);
    active_without_producer(&world, task);
    assert_eq!(live_task(&world, task).waiting_on.as_ref(), &[dependency.task]);
    finish_dependency(&mut world, &dependency, false);
    let producer = next_producer(&mut world, task);
    waiting(&mut world, task, &producer, false);
    jump(&mut world, Duration::from_secs(10));
    not_held(&world, task);
    stall(&mut world, task);
    close(world, &goal);
}

#[test]
fn a_producer_with_no_head_counts_its_stall_from_its_last_dependencys_end() {
    let (mut world, goal, _, _) = goal_world_with_report();
    let task = make(&mut world, &goal, b"Wait for the report", &[]);
    let producer = next_producer(&mut world, task);
    waiting(&mut world, task, &producer, false);
    let dependency = ordinary_task(&mut world, &goal);
    let mut amendment = temper_engine_domain_world::fixtures::task_amendment(None, None, b"Wait for the report");
    amendment.dependencies = Some(Box::new([dependency.task]));
    let revision = live_task(&world, task).revisions.spec;
    let answer = world.scripted_call(
        &goal,
        191,
        engine::Tool::Amend { target: task, revision, amendment, keep_parameters: false },
    );
    assert!(matches!(answer, engine::CallAnswer::Amended { .. }), "{answer:?}");
    let bound = world.env.limits.forge.change_policy.stall;
    jump(&mut world, bound.saturating_add(bound));
    not_held(&world, task);
    assert_eq!(row(&world, task).change.state, State::Producing { requested: true });
    finish_dependency(&mut world, &dependency, false);
    let Some(Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Ended(ended)))) =
        world.store.rows.get(&Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Ended(dependency.task))))
    else {
        panic!("ended dependency")
    };
    let ended = ended.ended_at.expect("end time");
    // Met must not step producing with the clock from before this end.
    world.until(Until::Ready);
    not_held(&world, task);
    let short = ended.as_nanos() + bound.as_nanos() - Duration::from_secs(1).as_nanos();
    while world.env.wall.as_nanos() < short {
        world.tick();
    }
    not_held(&world, task);
    let past = ended.as_nanos() + bound.as_nanos() + Duration::from_secs(1).as_nanos();
    while world.env.wall.as_nanos() < past {
        world.tick();
    }
    assert_stalled(&world, task);
    close(world, &goal);
}

fn held_after_live_task() -> (World, engine::Assignment, u64, engine::Assignment) {
    let (mut world, goal, _, _) = goal_world_with_report();
    let dependency = ordinary_task(&mut world, &goal);
    let task = make(&mut world, &goal, b"Wait for the report", &[dependency.task]);
    for _ in 0..STEPS {
        world.tick();
        if world.store.pending.is_empty() && world.pending.is_empty() {
            break;
        }
    }
    active_without_producer(&world, task);
    let mut held = row(&world, task).clone();
    held.change.state = State::Held {
        hold: temper_engine_domain_forge_change::Hold::new(Cause::Stalled, skein_lib::Wall::EPOCH),
        was: Box::new(State::Producing { requested: false }),
    };
    world
        .store
        .seed(Box::new([Record::Forge { row: Box::new(forge_top::Stored::Change(Box::new(held))) }]), Box::new([]));
    world.restart_same();
    for _ in 0..STEPS {
        world.tick();
        if world.root.ready() && matches!(live_task(&world, task).escalation, tasks::Escalation::Waiting { .. }) {
            break;
        }
    }
    assert_stalled(&world, task);
    world.until(Until::Ready);
    (world, goal, task, dependency)
}

fn deployment_released(world: &World, task: u64) -> bool {
    world.store.rows.values().any(|record| {
        matches!(record,
        Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::History(history)))
        if history.task == task && history.change == tasks::Change::Released
            && history.by == tasks::Party::Deployment { project: 1 })
    })
}

#[test]
fn a_done_dependency_releases_an_unrequested_producing_stall_and_starts_its_producer() {
    let (mut world, goal, task, dependency) = held_after_live_task();
    finish_dependency(&mut world, &dependency, false);
    let producer = next_producer(&mut world, task);
    world.until(Until::Ready);
    not_held(&world, task);
    assert!(deployment_released(&world, task), "deployment release in history");
    assert_eq!(live_task(&world, producer.task).requester, tasks::Party::Task(task));
    close(world, &goal);
}

#[test]
fn a_failed_dependency_does_not_release_a_producing_stall() {
    let (mut world, goal, task, dependency) = held_after_live_task();
    finish_dependency(&mut world, &dependency, true);
    world.until(Until::Ready);
    assert!(matches!(
        row(&world, task).change.state,
        State::Held { hold: temper_engine_domain_forge_change::Hold { cause: Cause::Stalled, .. }, .. }
    ));
    assert!(
        matches!(live_task(&world, task).phase, tasks::Phase::Held { why: tasks::Hold::Dependency(dep), .. } if dep == dependency.task)
    );
    assert!(!deployment_released(&world, task));
    assert_eq!(row(&world, task).delegate, None);
    close(world, &goal);
}

#[test]
fn a_live_producer_is_not_held_past_the_stall() {
    let (mut world, goal, task, producer) = preparing(true);
    let bound = world.env.limits.forge.change_policy.stall;
    jump(&mut world, bound.saturating_add(Duration::from_secs(1)));
    observe_push(&mut world, &producer);
    // Settle the hint's reads as well as its durable step.
    world.advance_ticks(40);
    not_held(&world, task);
    close(world, &goal);
}

fn updating_goal_landing() -> (World, engine::Assignment, u64) {
    let mut world = World::configured_limits(
        true,
        true,
        true,
        STEPS,
        Gate::default(),
        None,
        goal_branch::with_goals(StoryLimits {
            primary_pull_news: true,
            // Allow the open and its readback to settle, but reach the update's wait before its write expires.
            stall: Some(Duration::from_secs(8)),
            landing_attempts: Some(1),
            ..StoryLimits::default()
        }),
    )
    .with_landing_deployment(Box::new([engine::LandingRule {
        sets: Box::new([]),
        connector: 0,
        kind: 4,
        enforce: true,
        pattern: authority::Pattern {
            segments: Box::new([b"forge".as_slice().into()]),
            last: authority::Last::Open(Box::new([])),
        },
        ci: true,
        up_to_date: true,
        pull_request: true,
        gates: Box::new([]),
        approvals: Box::new([]),
    }]));
    world.tick_interval = Duration::from_millis(10);
    // Deliver the open webhook after the change records the pull's identity.
    world.fake_env.limits.hook_min = Duration::from_secs(1);
    world.fake_env.limits.hook_max = Duration::from_secs(1);
    let mut world = goal_branch::method(world);
    world.send(protocol::hello_slots(CHANNEL, 2, Box::new([])));
    let (mut world, goal, branch) = goal_branch::running_goal_in(world);
    super::goal_closer::add_change(&mut world, &goal, &branch, 93, b"First", b"done");
    let head = goal_branch::branch_tip(&mut world, &branch);
    super::goal_landing::status(&mut world, head, raw::Check::Passed);
    let main = fake::advance(&mut world.fake, &world.fake_env, b"org/repo", b"main", b"base", b"new main", 1)
        .expect("main advances");
    super::goal_landing::status(&mut world, main, raw::Check::Passed);
    let task = super::goal_closer::start_landing(&mut world, &goal);
    for _ in 0..STEPS {
        world.tick();
        if matches!(row(&world, task).change.state, State::Updating { .. }) {
            break;
        }
    }
    assert!(matches!(row(&world, task).change.state, State::Updating { .. }), "{:?}", row(&world, task).change.state);
    assert_eq!(world.writes.iter().filter(|write| matches!(write, skein_forge::api::Write::Update { .. })).count(), 0);
    (world, goal, task)
}

#[test]
fn a_stalled_update_names_its_wait_and_reaches_its_goal() {
    let (mut world, goal, task) = updating_goal_landing();
    let State::Updating { from, base, .. } = row(&world, task).change.state else { panic!("updating") };
    world.hold_write_answers = Some(HoldWrite::Update);
    for _ in 0..STEPS {
        world.tick();
        if !world.held_write_answers.is_empty() {
            break;
        }
    }
    assert!(!world.held_write_answers.is_empty(), "the forge's update answer remains outstanding");
    stall(&mut world, task);
    goal_entry(&world, task, goal.task);
    let tasks::Phase::Held { source: Some(source), .. } = &live_task(&world, task).phase else {
        panic!("stall account")
    };
    let tasks::HoldSource::Account { words, .. } = source.as_ref() else { panic!("stall's wait") };
    let from = forge_top::commit_text(&from);
    let base = forge_top::commit_text(&base);
    assert_eq!(
        words.as_ref(),
        format!(
            "no progress at updating for 0 minutes: waiting for its update of {} with main at {}",
            core::str::from_utf8(&from[..12]).unwrap(),
            core::str::from_utf8(&base[..12]).unwrap()
        )
        .as_bytes()
    );
    world.hold_write_answers = None;
    world.events.extend(world.held_write_answers.drain(..));
    close(world, &goal);
}

#[test]
fn a_stalled_change_holds_its_task_and_wakes_its_idle_goal() {
    let (mut world, goal, task, producer) = preparing(true);
    waiting(&mut world, task, &producer, true);
    world.until(Until::Ready);
    // A goal has no CI news to read while its change waits for checks.
    let read = live_task(&world, goal.task).inbox.last().map(|word| word.number);
    world.send(protocol::turn(CHANNEL, goal.task, goal.attempt, 1, 0, read, b"Wait for CI"));
    world.until(Until::Ready);
    park_after_turn(&mut world, &goal, read, 1);
    world.until(Until::Ready);
    assert_eq!(live_task(&world, goal.task).phase, tasks::Phase::Active(tasks::Active::Idle));
    let assigned = world.assigned.len();
    stall(&mut world, task);
    let entry = goal_entry(&world, task, goal.task);
    let resumed = super::reviews::next_assignment(&mut world, assigned);
    assert_eq!(resumed.task, goal.task);
    assert!(resumed.attempt > goal.attempt);
    assert!(resumed.messages.iter().any(|word| word.number == entry), "new run hears the escalation");
    close(world, &goal);
}

#[test]
fn a_stalled_change_reaches_its_goals_live_run() {
    for ci in [true, false] {
        let (mut world, goal, task, producer) = preparing(true);
        waiting(&mut world, task, &producer, ci);
        let assigned = world.assigned.len();
        stall(&mut world, task);
        let entry = goal_entry(&world, task, goal.task);
        heard_live(&mut world, &goal, entry);
        assert_eq!(world.assigned.len(), assigned, "running goal keeps its run");
        close(world, &goal);
    }
}

#[test]
fn a_stalled_change_with_no_goal_reaches_its_persons_inbox() {
    use temper_engine_domain_world::starting;
    const WAY: &[u8] = b"headline = 'Change'\nstart = 'change'\n[tasks.change]\nexecutor = 'change'\ninto = 'base'\nproducer = 'build'\n[tasks.build]\nexecutor = { agent = 'builder' }\ncontract = 'change'\n";
    let mut world = World::configured_limits(
        true,
        true,
        true,
        STEPS,
        Gate::default(),
        None,
        goal_branch::with_goals(StoryLimits::default()),
    );
    goal_branch::method_room(&mut world);
    let mut world = starting::method_world(
        world,
        &[(b".temper/ways.toml", b"offer = ['change']\n"), (b".temper/ways/change.toml", WAY), goal_branch::BUILDER],
    );
    host_change_owner(&mut world);
    let mut call = starting::call(Some(b"change"));
    call.words = b"Small fix".as_slice().into();
    let task = starting::task(&mut world, 92, call, b"change");
    let producer = next_producer(&mut world, task);
    waiting(&mut world, task, &producer, true);
    stall(&mut world, task);
    person_inbox(&mut world, task);
    stop_task(&mut world, task);
}

#[test]
fn an_undecided_stall_passes_up_to_a_person() {
    let (mut world, goal, task, producer) = preparing(true);
    waiting(&mut world, task, &producer, true);
    stall(&mut world, task);
    goal_entry(&world, task, goal.task);
    world.jump(world.env.limits.tasks.escalation_stall);
    for _ in 0..STEPS {
        world.tick();
        if matches!(
            live_task(&world, task).escalation,
            tasks::Escalation::Waiting { holder: tasks::EscalationHolder::Person(_), .. }
        ) {
            break;
        }
    }
    assert_stalled(&world, task);
    world.signed_in = None;
    world.sign_in();
    person_inbox(&mut world, task);
    close(world, &goal);
}

#[test]
fn a_hold_decided_while_its_procedure_is_not_due_still_holds_its_task() {
    let (mut world, goal, task, producer) = preparing(true);
    waiting(&mut world, task, &producer, true);
    world.send(engine::Event::Party(engine::PartyInput::Act {
        act: Box::new({
            let intent = jig_domain_people::PartyIntent::one(
                jig_domain_contract::requests::ApplicationScope::Project(1),
                jig_domain_contract::ops::Op::Message {
                    task,
                    words: b"Read CI again.".as_slice().into(),
                    kind: jig_domain_contract::ops::MessageKind::Words,
                },
            );
            jig_domain_contract::ops::Act {
                by: jig_domain_contract::ops::Actor::Party {
                    reply: ReplyTo::new(Token::new(170)),
                    sign_in: world.signed_in.expect("owner"),
                    key: [170; 16],
                },
                scope: intent.scope,
                ops: intent.ops,
                compound: intent.compound,
            }
        }),
        carrying: None,
        models: Box::new([]),
        kinds: Box::new([]),
    }));
    let mut read = None;
    for _ in 0..STEPS {
        if let Some(index) = world.events.iter().position(|event| matches!(event,
            engine::Event::Forge(event) if matches!(event.as_ref(),
                forge_top::Event::Client(skein_forge_client::Event::Answered { result: Ok(skein_forge::api::Answer::Checks(_)), .. })))) {
            read = world.events.remove(index);
            break;
        }
        world.tick();
    }
    let read = read.expect("stall's checks read waits before its decision");
    let tasks::Executor::Procedure { connector, code } = live_task(&world, task).executor() else {
        panic!("change procedure")
    };
    world.send(engine::Event::Party(engine::PartyInput::ProcedureStep {
        task,
        step: live_task(&world, task).attempt + 1,
        connector,
        code,
        decision: engine::ProcedureStep::new(engine::StepEnd::Wait),
    }));
    for _ in 0..STEPS {
        if live_task(&world, task).phase == tasks::Phase::Active(tasks::Active::Idle) && world.store.pending.is_empty()
        {
            break;
        }
        world.tick();
    }
    assert_eq!(live_task(&world, task).phase, tasks::Phase::Active(tasks::Active::Idle));
    world.jump(world.env.limits.forge.change_policy.stall);
    world.send(read);
    for _ in 0..STEPS {
        world.tick();
        if matches!(live_task(&world, task).escalation, tasks::Escalation::Waiting { .. }) {
            break;
        }
    }
    assert_stalled(&world, task);
    let entry = goal_entry(&world, task, goal.task);
    heard_live(&mut world, &goal, entry);
    close(world, &goal);
}

pub(super) fn execution_reads(world: &mut World, task: u64, state: skein_forge::api::RunState) {
    use skein_forge::api::{self, RunState};
    let State::Checking { head } = row(world, task).change.state else { panic!("checking") };
    let attempt = api::JobAttempt { head, run: 7, job: 41, attempt: 2 };
    let checks = api::Read::Checks { commit: head };
    world.scripted_forge_reads.retain(|(read, _)| {
        *read != checks && *read != api::Read::Run { run: 7 } && *read != api::Read::JobState { attempt }
    });
    world.scripted_forge_reads.push((
        checks,
        Ok(api::Answer::Checks(Box::new([api::Status {
            at: world.env.now,
            context: b"build".as_slice().into(),
            check: api::Check::Pending,
            description: Box::new([]),
            url: Box::new([]),
            job: Some(attempt),
        }]))),
    ));
    world.scripted_forge_reads.push((
        api::Read::Run { run: 7 },
        Ok(api::Answer::Run(api::Run {
            id: 7,
            number: 7,
            workflow: b"ci".as_slice().into(),
            commit: head,
            event: api::Event::Other,
            actor: 1,
            state,
            conclusion: None,
            url: Box::new([]),
            created: world.env.now,
            jobs: Box::new([api::RunJob {
                id: 41,
                name: b"build".as_slice().into(),
                attempt: 2,
                state,
                conclusion: None,
                steps: 0,
                step: None,
            }]),
        })),
    ));
    world.scripted_forge_reads.push((
        api::Read::JobState { attempt },
        Ok(api::Answer::JobState {
            attempt,
            state: if state == RunState::Waiting { api::JobState::Waiting } else { api::JobState::Running },
            labels: Box::new([]),
            step: None,
            cut: false,
        }),
    ));
    let seen = if state == RunState::Waiting {
        temper_engine_domain_forge_change::Execution::Waiting
    } else {
        temper_engine_domain_forge_change::Execution::Running
    };
    for _ in 0..STEPS {
        world.tick();
        if row(world, task).change.clock.is_some_and(|clock| clock.seen == seen && clock.run == 7) {
            world.until(Until::Ready);
            return;
        }
    }
    panic!("execution reading: {:?}", row(world, task).change);
}

fn runner_waiting_change() -> (World, engine::Assignment, u64) {
    use super::update_first;
    let (mut world, goal, branch, main) = update_first::goal_world(true);
    let task = make(&mut world, &goal, b"Keep the turn while CI queues", &[]);
    let producer = next_producer(&mut world, task);
    let head = super::early_start::push(&mut world, &producer, main, b"change");
    observe_push(&mut world, &producer);
    update_first::finish(&mut world, &producer);
    for _ in 0..STEPS {
        world.tick();
        if matches!(row(&world, task).change.state, State::Checking { .. }) {
            break;
        }
    }
    update_first::status(&mut world, head, raw::Check::Passed);
    for _ in 0..STEPS {
        world.tick();
        if matches!(row(&world, task).change.state, State::Queued { .. }) {
            break;
        }
    }
    assert!(matches!(row(&world, task).change.state, State::Queued { .. }));
    update_first::move_base(&mut world, &branch);
    for _ in 0..STEPS {
        world.tick();
        if row(&world, task).change.updates == 1 && matches!(row(&world, task).change.state, State::Checking { .. }) {
            break;
        }
    }
    assert_eq!(row(&world, task).change.updates, 1);
    assert!(row(&world, task).change.owns_turn);
    let branch = row(&world, task).branch.clone();
    let updated = super::goal_branch::branch_tip(&mut world, &branch);
    update_first::status(&mut world, updated, raw::Check::Pending);
    execution_reads(&mut world, task, skein_forge::api::RunState::Waiting);
    (world, goal, task)
}

fn assert_runner_wait_in_document(world: &mut World, task: u64) {
    use jig_domain_core::{AtBound, Bound, WaitKind, WaitObject};
    use temper_client_protocol_wire::waits::CHANGE_CHECKING;
    let clock = row(world, task).change.clock.expect("runner reading");
    let runner_wait = world.env.limits.forge.change_policy.runner_wait;
    let at = skein_lib::Wall::from_nanos(clock.at.as_nanos() + runner_wait.as_nanos() - clock.waited.as_nanos());
    let reads::Answer::Document(document) = world.party_read(reads::Read::Task { task }) else {
        panic!("live change's document")
    };
    let documents::Document::Task(document) = *document else { panic!("task document") };
    let wait = document.waits.as_slice().iter().find(|wait| wait.kind == WaitKind::Step).expect("checking wait");
    assert!(matches!(wait.object, WaitObject::Procedure { step: CHANGE_CHECKING, .. }));
    assert_eq!(wait.bound, Bound::At { at, then: AtBound::Hold });
}

#[test]
fn queued_ci_keeps_its_turn_then_running_ci_stalls_from_its_first_reading() {
    let (mut world, goal, task) = runner_waiting_change();
    assert_runner_wait_in_document(&mut world, task);
    let bound = world.env.limits.forge.change_policy.stall;
    jump(&mut world, bound.saturating_add(Duration::from_secs(1)));
    not_held(&world, task);
    assert!(row(&world, task).change.owns_turn);
    execution_reads(&mut world, task, skein_forge::api::RunState::Running);
    not_held(&world, task);
    jump(&mut world, bound.saturating_add(Duration::from_secs(1)));
    for _ in 0..STEPS {
        world.tick();
        if matches!(live_task(&world, task).escalation, tasks::Escalation::Waiting { .. }) {
            break;
        }
    }
    assert_stalled(&world, task);
    assert!(!row(&world, task).change.owns_turn);
    let State::Held { was, .. } = row(&world, task).change.state.clone() else { panic!("held") };
    let State::Checking { head } = *was else { panic!("checking hold") };
    let head = forge_top::commit_text(&head);
    let minutes = bound.as_nanos() / 60_000_000_000;
    super::goal_closer::assert_hold_words(
        &world,
        task,
        &format!(
            "no progress at checking for {minutes} minutes: waiting for CI at {}; build: running",
            core::str::from_utf8(&head[..12]).unwrap(),
        ),
    );
    close(world, &goal);
}

#[test]
fn queued_ci_past_runner_wait_holds_with_runner_words_and_passes_its_turn() {
    let (mut world, goal, task) = runner_waiting_change();
    let bound = world.env.limits.forge.change_policy.runner_wait;
    jump(&mut world, bound.saturating_add(Duration::from_secs(1)));
    for _ in 0..STEPS {
        world.tick();
        if matches!(live_task(&world, task).escalation, tasks::Escalation::Waiting { .. }) {
            break;
        }
    }
    assert_stalled(&world, task);
    assert!(!row(&world, task).change.owns_turn);
    let head = forge_top::commit_text(&row(&world, task).change.last_head.unwrap());
    let minutes = bound.as_nanos() / 60_000_000_000;
    super::goal_closer::assert_hold_words(
        &world,
        task,
        &format!(
            "no progress at checking for {minutes} minutes: waiting for a runner for CI at {}; build: waiting for a runner",
            core::str::from_utf8(&head[..12]).unwrap(),
        ),
    );
    close(world, &goal);
}

#[test]
fn a_ci_stall_names_each_pending_jobs_wait_only_after_the_bound() {
    use skein_forge::api::{self, JobState};
    for (story, state, linked, unread, count, checks_fail, why) in [
        (
            "no runner serves docker",
            JobState::Waiting,
            true,
            false,
            1,
            false,
            "; ci / test: waiting for a runner labelled docker",
        ),
        (
            "needs unfinished jobs",
            JobState::Blocked,
            true,
            false,
            1,
            false,
            "; ci / test: blocked by the jobs it needs",
        ),
        ("running past the stall", JobState::Running, true, false, 1, false, "; ci / test: running at step 2, test"),
        ("no job linked", JobState::Waiting, false, false, 1, false, "; ci / test: pending, no job linked"),
        ("job unread", JobState::Waiting, true, true, 1, false, "; ci / test: pending, its job unread"),
        ("checks unread", JobState::Waiting, false, false, 1, true, ""),
        (
            "ten pending",
            JobState::Waiting,
            false,
            false,
            10,
            false,
            "; ci / test: pending, no job linked; ci / test: pending, no job linked; ci / test: pending, no job linked; ci / test: pending, no job linked; ci / test: pending, no job linked; ci / test: pending, no job linked; ci / test: pending, no job linked; ci / test: pending, no job linked; and 2 more pending",
        ),
    ] {
        let (mut world, goal, task, producer) = preparing_rows(true, Some(32));
        world.forge_reads = Some(Vec::new());
        waiting(&mut world, task, &producer, true);
        assert!(
            !world.forge_reads.as_ref().unwrap().iter().any(|(_, read)| matches!(read, api::Read::JobState { .. })),
            "{story}: no periodic job read"
        );
        let State::Checking { head } = row(&world, task).change.state else { panic!("checking") };
        let attempt = api::JobAttempt { head, run: 7, job: 41, attempt: 1 };
        let check = api::Status {
            at: world.env.now,
            context: b"ci / test".as_slice().into(),
            check: api::Check::Pending,
            description: Box::new([]),
            url: Box::new([]),
            job: linked.then_some(attempt),
        };
        world.scripted_forge_reads.push((
            api::Read::Checks { commit: head },
            if checks_fail {
                Err(api::Error::Refused)
            } else {
                Ok(api::Answer::Checks(vec![check; count].into_boxed_slice()))
            },
        ));
        world.scripted_forge_reads.push((
            api::Read::JobState { attempt },
            if unread {
                Err(api::Error::MissingJob)
            } else {
                Ok(api::Answer::JobState {
                    attempt,
                    state,
                    labels: Box::new([b"docker".as_slice().into()]),
                    step: (state == JobState::Running)
                        .then(|| api::Step { number: 2, name: b"test".as_slice().into() }),
                    cut: false,
                })
            },
        ));
        stall(&mut world, task);
        let tasks::Phase::Held { source: Some(source), .. } = &live_task(&world, task).phase else { panic!("hold") };
        let tasks::HoldSource::Account { words, .. } = source.as_ref() else { panic!("account") };
        let head = forge_top::commit_text(&head);
        let minutes = world.env.limits.forge.change_policy.stall.as_nanos() / 60_000_000_000;
        assert_eq!(
            words.as_ref(),
            format!(
                "no progress at checking for {minutes} minutes: waiting for CI at {}{why}",
                core::str::from_utf8(&head[..12]).unwrap()
            )
            .as_bytes(),
            "{story}"
        );
        assert_eq!(
            world
                .forge_reads
                .as_ref()
                .unwrap()
                .iter()
                .filter(|(_, read)| matches!(read, api::Read::JobState { .. }))
                .count(),
            usize::from(linked && !checks_fail)
        );
        close(world, &goal);
    }
}
