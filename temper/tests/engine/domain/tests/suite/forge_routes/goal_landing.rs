//! A goal lands its held branch into main whole, leaving it held by the goal; the helpers the other stories
//! of the world drive a goal's changes and its landing with are here.
use super::goal_branch::{branch_tip, change, forge_hold, resource, writer};
use super::*;

const STEPS: u32 = 1000; // The forge world's bound for a full landing and hold release.

/// A goal made from a base with a project-owned plan uses the held-branch landing.
pub(super) fn project_plan(world: &mut World) {
    fake::advance(&mut world.fake, &world.fake_env, b"org/repo", b"main", b".goal/project.md", b"shared plan", 1)
        .expect("main holds a project plan before the goal branches");
}

pub(super) fn running_project_goal() -> (World, engine::Assignment, Box<[u8]>) {
    let mut world = super::goal_branch::adopted_world();
    project_plan(&mut world);
    super::goal_branch::running_goal_in(world)
}

pub(super) fn mine(world: &mut World, run: &engine::Assignment, call: u64, input: &[u8]) -> Option<engine::CallAnswer> {
    world.until(Until::Ready);
    let before = world.answers.len();
    let input = smith_domain_run::HostInput::attested(input.into()).expect("bounded change input");
    let temper_engine_smith::Decoded::Call(decoded) = temper_engine_smith::call(
        smith_domain_run::CallName {
            activation: run.attempt,
            completion: u32::try_from(call).expect("call"),
            position: 1,
        },
        b"change",
        &input,
    )
    .expect("change decodes") else {
        panic!("change call")
    };
    let event = world.protocol.call(Token::new(7), run.task, run.attempt, call, decoded);
    world.send(event);
    world.until(Until::Ready);
    world.answers.get(before).cloned()
}

pub(super) fn row(world: &World, task: u64) -> forge_top::ChangeRow {
    world.store.change(task).expect("durable change")
}

pub(super) fn assert_goal_holds(world: &World, goal: u64, branch: &[u8]) {
    assert_eq!(forge_hold(world, branch).expect("goal branch hold").task, goal);
    assert!(live_task(world, goal).holdings.contains(&tasks::Holding::Write {
        resource: resource(branch),
        kind: 1,
        idle_bound: None
    }));
}

pub(super) fn await_landed(world: &mut World, change: u64) {
    let mut reviewed = None;
    for _ in 0..STEPS {
        world.tick();
        approve_landing_review(world, change, &mut reviewed);
        if ended(world, change).is_some() {
            break;
        }
    }
    assert!(ended(world, change).is_some(), "change ended: {:?}", row(world, change));
    assert!(matches!(row(world, change).change.state, temper_engine_domain_forge_change::State::Landed { .. }));
}

fn approve_landing_review(world: &mut World, change: u64, reviewed: &mut Option<u64>) {
    if let Some((task, temper_engine_domain_forge_change::Delegate::Gate { .. })) =
        world.store.change_hot(change).and_then(|row| row.delegate.clone())
        && *reviewed != Some(task)
        && let Some(run) = world.assigned.iter().find(|run| run.task == task).cloned()
    {
        *reviewed = Some(task);
        reviews::finish_review(
            world,
            &run,
            tasks::TaskResult::Verdict {
                raised: Box::new([]),
                code: 1,
                fields: Box::new([]),
                words: b"approved".as_slice().into(),
            },
        );
    }
}

/// Drive CI and the agent gate for a goal already told to finish, including updates.
pub(crate) fn wait_reviewed_goal_landing(world: &mut World, first: &engine::Assignment) -> forge_top::ChangeRow {
    let goal = first.task;
    let mut finished = first.attempt;
    let mut change = None;
    let mut reviewed = None;
    wait_finished_goal_with(world, goal, |world| {
        // A finish blocked by an added dependency can wake again when it is met.
        if let Some(run) = world.assigned.iter().find(|run| run.task == goal && run.attempt > finished).cloned() {
            finished = run.attempt;
            report_read_goal(world, &run);
        }
        if let Some(landing) = live_task(world, goal)
            .closer
            .and_then(|closer| super::goal_closer::closer_row(world, closer))
            .and_then(|row| row.closer.landing)
        {
            change = Some(landing);
            approve_landing_review(world, landing, &mut reviewed);
        }
    });
    let landed = row(world, change.expect("the goal's closer made a landing"));
    assert!(matches!(landed.change.state, temper_engine_domain_forge_change::State::Landed { .. }));
    landed
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "the story checks the same hold before and after the closer lands its branch"
)]
fn a_goals_landing_lands_its_branch_into_main_whole_leaving_it_held_by_the_goal() {
    let (mut world, goal, branch) = running_project_goal();
    let engine::CallAnswer::Delegated(made) = change(&mut world, &goal, engine::ChangeLanding::Goal) else {
        panic!("goal's first change admitted")
    };
    let first = made[0].task;
    world.until(Until::SecondAssignment);
    let producer = world.assigned[1].clone();
    let first_branch = row(&world, first).branch.clone();
    change_tool::land_change(&mut world, &producer, &first_branch);
    world.until(Until::Ready);
    assert!(matches!(row(&world, first).change.state, temper_engine_domain_forge_change::State::Landed { .. }));
    let head = branch_tip(&mut world, &branch);
    assert_ne!(head, branch_tip(&mut world, b"main"));
    assert_goal_holds(&world, goal.task, &branch);
    let assigned = world.assigned.len();
    let landing = super::goal_closer::start_landing(&mut world, &goal);
    let closer = live_task(&world, goal.task).closer.expect("linked closer");
    let closing = super::goal_closer::closer_row(&world, closer).expect("goal closer");
    assert_eq!(closing.landing_changes.as_ref(), &[landing]);
    assert_eq!(live_task(&world, landing).requester, tasks::Party::Task(closer));
    let parameters = &live_task(&world, landing).spec.parameters;
    for parameter in [
        tasks::Parameter::Resource {
            name: 1,
            connector: 0,
            resource: forge_top::tag(forge_world::REPO.forge, forge_world::REPO.repository),
        },
        tasks::Parameter::Bytes { name: 2, value: b"main".as_slice().into() },
        tasks::Parameter::Bytes { name: 3, value: branch.clone() },
    ] {
        assert!(parameters.contains(&parameter));
    }
    assert!(
        parameters
            .iter()
            .any(|parameter| matches!(parameter, tasks::Parameter::Bytes { name: forge_top::WAY_CHANGE, .. }))
    );
    assert!(live_task(&world, landing).holdings.is_empty());
    assert_goal_holds(&world, goal.task, &branch);
    assert_eq!(world.assigned.len(), assigned, "the goal landing has no producer");
    for _ in 0..STEPS {
        world.tick();
        assert_goal_holds(&world, goal.task, &branch);
        if row(&world, landing).pull.is_some() || row(&world, landing).delegate.is_some() {
            break;
        }
    }
    assert_eq!(world.assigned.len(), assigned, "the goal landing has no producer");
    let number = row(&world, landing)
        .pull
        .unwrap_or_else(|| panic!("the held branch opens immediately: {:?}", row(&world, landing)));
    let raw::Answer::Pull(pull) = world.external(1, raw::Op::Read(raw::Read::Pull { number })) else {
        panic!("landing pull")
    };
    assert_eq!(pull.head, branch);
    assert_eq!(pull.base.as_ref(), b"main");
    assert_eq!(pull.commit, head);
    let goal = super::goal_closer::wake_goal(&mut world, goal.task, 104);
    let answer = world.scripted_call(
        &goal,
        105,
        engine::Tool::SubscribeForge {
            topic: forge_top::Topic::Landings { repository: forge_world::REPO, branch: b"main".as_slice().into() },
            own_change: None,
            paths: Box::new([]),
        },
    );
    assert!(matches!(answer, engine::CallAnswer::Subscribed { .. }), "{answer:?}");
    let before = news_count(&world, goal.task);
    world.external(
        1,
        raw::Op::Write(raw::Write::Status {
            commit: head,
            context: b"build".as_slice().into(),
            state: raw::Check::Passed,
            description: Box::new([]),
            link: Box::new([]),
        }),
    );
    for _ in 0..STEPS {
        world.tick();
        assert_goal_holds(&world, goal.task, &branch);
        if world.store.rows.contains_key(&Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Ended(landing)))) {
            break;
        }
    }
    assert!(
        matches!(row(&world, landing).change.state, temper_engine_domain_forge_change::State::Landed { .. }),
        "{:?}",
        row(&world, landing)
    );
    assert!(world.writes.iter().any(|write| matches!(write, skein_forge::api::Write::Merge { number: pull, head: merged, .. } if *pull == number && *merged == translate::commit(head))));
    assert_eq!(world.merges, 2);
    assert_eq!(writer(&world, &branch), None);
    world.until(Until::Ready);
    assert_goal_holds(&world, goal.task, &branch);
    assert!(
        !world.writes.iter().any(
            |write| matches!(write, skein_forge::api::Write::DeleteBranch { branch: deleted } if *deleted == branch)
        )
    );
    assert_eq!(branch_tip(&mut world, &branch), head);
    world.send(engine::Event::Forge(Box::new(forge_top::Event::Hint {
        hint: skein_forge::api::Hint {
            repository: forge_world::REPO,
            change: skein_forge::api::Change::Branch(b"main".as_slice().into()),
            key: None,
        },
    })));
    await_new_forge_news(&mut world, goal.task, before);
    finish_goal(&mut world, &goal);
    assert!(!world.store.rows.keys().any(|key| matches!(key, Key::Forge(forge_top::Key::KeptDocuments { .. }))));
    world.close();
}

pub(crate) fn status(world: &mut World, head: u64, state: raw::Check) {
    assert_eq!(
        world.external(
            1,
            raw::Op::Write(raw::Write::Status {
                commit: head,
                context: b"build".as_slice().into(),
                state,
                description: Box::new([]),
                link: Box::new([]),
            }),
        ),
        raw::Answer::Done
    );
    // Scripted CI ends deliver their commit's news; a status written as the
    // worker alone sends no fake Actions delivery and would await fallback.
    if matches!(state, raw::Check::Passed | raw::Check::Failed) {
        world.send(engine::Event::Forge(Box::new(forge_top::Event::Hint {
            hint: skein_forge::api::Hint {
                repository: forge_world::REPO,
                change: skein_forge::api::Change::Commit(translate::commit(head)),
                key: None,
            },
        })));
    }
}

pub(super) fn landing_ci_state(row: &forge_top::ChangeRow) -> Option<([u8; 32], bool)> {
    use temper_engine_domain_forge_change::State;
    match row.change.state {
        State::Checking { head } => Some((head, false)),
        State::Queued { head, .. } => Some((head, true)),
        _ => None,
    }
}

/// Publish the forge's CI and branch news for an admitted landing head.
pub(super) fn pass_landing_ci(world: &mut World, row: &forge_top::ChangeRow, head: [u8; 32]) {
    let tip = branch_tip(world, &row.branch);
    assert_eq!(translate::commit(tip), head, "the reported CI is for the branch tip");
    status(world, tip, raw::Check::Passed);
    world.send(engine::Event::Forge(Box::new(forge_top::Event::Hint {
        hint: skein_forge::api::Hint {
            repository: row.repository,
            change: skein_forge::api::Change::Branch(row.branch.clone()),
            key: None,
        },
    })));
}

pub(crate) fn ended(world: &World, task: u64) -> Option<&tasks::TaskRecord> {
    match world.store.rows.get(&Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Ended(task)))) {
        Some(Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Ended(row)))) => Some(row),
        _ => None,
    }
}

pub(super) fn producing_into_goal(
    world: &mut World,
    goal: &engine::Assignment,
    branch: &[u8],
    call: u64,
    file: &[u8],
) -> (u64, engine::Assignment) {
    producing_into_goal_with_message(world, goal, branch, call, file, b"")
}

pub(super) fn producing_into_goal_with_message(
    world: &mut World,
    goal: &engine::Assignment,
    branch: &[u8],
    call: u64,
    file: &[u8],
    message: &[u8],
) -> (u64, engine::Assignment) {
    start_goal_child(world, goal, branch, call, b"Add to the goal", file, message)
}

/// Start the change recipe with a named first line for prepare-message stories.
pub(super) fn start_goal_child(
    world: &mut World,
    goal: &engine::Assignment,
    branch: &[u8],
    call: u64,
    words: &[u8],
    file: &[u8],
    message: &[u8],
) -> (u64, engine::Assignment) {
    let assigned = world.assigned.len();
    let answer = change_tool::change_landing(world, goal, call, None, words, Some(engine::ChangeLanding::Goal));
    let engine::CallAnswer::Delegated(made) = answer else { panic!("goal change admitted: {answer:?}") };
    let change = made[0].task;
    let producer = reviews::next_assignment(world, assigned);
    push_goal_child(world, &producer, branch, file, message);
    (change, producer)
}

pub(super) fn push_goal_child(
    world: &mut World,
    producer: &engine::Assignment,
    branch: &[u8],
    file: &[u8],
    message: &[u8],
) {
    let change_branch = producer.workspace.repositories[0].push.as_ref().expect("producer branch");
    let base = branch_tip(world, branch);
    let head = if message.is_empty() {
        world.worker_commit(base, file, b"added")
    } else {
        let mut tree = world.fake.object(base).expect("goal base").tree.clone();
        tree.insert(file.into(), b"added".as_slice().into()).expect("room for the producer's file");
        let files = tree.iter().map(|(path, content)| raw::File { path: path.clone(), content: content.clone() });
        fake::commit(&mut world.fake, &world.fake_env.limits, base, files.collect(), message)
            .expect("producer's commit fits")
            .expect("producer changed the tree")
    };
    world.run_push(producer, change_branch, head, 1);
    status(world, head, raw::Check::Passed);
}

pub(super) fn report_produced_change(world: &mut World, producer: &engine::Assignment) {
    let tasks::Contract::Change { connector, .. } = live_task(world, producer.task).contract else {
        panic!("producer's change contract")
    };
    finish_run(
        world,
        producer,
        tasks::TaskResult::Change {
            raised: Box::new([]),
            title: tasks::ChangeTitle::new(b"Add to the goal".as_slice().into()),
            connector,
            kind: 2,
            resource: forge_top::tag(forge_world::REPO.forge, forge_world::REPO.repository),
            words: b"pushed".as_slice().into(),
        },
    );
}

pub(super) fn finish_goal_change(world: &mut World, change: u64, producer: &engine::Assignment) {
    report_produced_change(world, producer);
    for _ in 0..STEPS {
        world.tick();
        if ended(world, change).is_some() {
            break;
        }
    }
    assert!(ended(world, change).is_some(), "goal change ended: {:?}", row(world, change));
    assert!(matches!(row(world, change).change.state, temper_engine_domain_forge_change::State::Landed { .. }));
}

pub(super) fn land_into_goal(
    world: &mut World,
    goal: &engine::Assignment,
    branch: &[u8],
    call: u64,
    file: &[u8],
) -> u64 {
    let (change, producer) = producing_into_goal(world, goal, branch, call, file);
    finish_goal_change(world, change, &producer);
    branch_tip(world, branch)
}

pub(super) fn wait_checking(world: &mut World, landing: u64, head: u64) {
    for _ in 0..STEPS {
        world.tick();
        if matches!(row(world, landing).change.state, temper_engine_domain_forge_change::State::Checking { .. }) {
            break;
        }
    }
    assert_eq!(
        row(world, landing).change.state,
        temper_engine_domain_forge_change::State::Checking { head: translate::commit(head) }
    );
}

fn assert_not_held(world: &World, landing: u64) {
    assert!(
        !matches!(row(world, landing).change.state, temper_engine_domain_forge_change::State::Held { .. }),
        "{:?}",
        row(world, landing)
    );
    assert_eq!(row(world, landing).drift, None);
    assert_eq!(row(world, landing).change.repairs, 0);
}

pub(super) fn assert_landing_at(world: &mut World, landing: u64, head: u64) {
    let number = row(world, landing).pull.expect("goal landing pull");
    status(world, head, raw::Check::Passed);
    for _ in 0..STEPS {
        world.tick();
        assert_not_held(world, landing);
        if ended(world, landing).is_some() {
            break;
        }
    }
    assert!(matches!(row(world, landing).change.state, temper_engine_domain_forge_change::State::Landed { .. }));
    assert!(ended(world, landing).is_some(), "the goal receives its landing's result");
    assert_eq!(row(world, landing).change.last_head, Some(translate::commit(head)));
    assert!(world.writes.iter().any(|write| matches!(write,
        skein_forge::api::Write::Merge { number: pull, head: merged, .. }
            if *pull == number && *merged == translate::commit(head))));
    let raw::Answer::Pull(pull) = world.external(1, raw::Op::Read(raw::Read::Pull { number })) else {
        panic!("goal landing pull")
    };
    assert_eq!(pull.commit, head, "the forge merged exactly the checked head");
    assert!(pull.merged.is_some());
}

pub(super) fn finish_run(world: &mut World, run: &engine::Assignment, result: tasks::TaskResult) {
    let event = world.protocol.answer(
        Token::new(7),
        run.task,
        run.attempt,
        5,
        tasks::End::Finished { result, cancel_delegates: false },
        engine::Parts::none(),
    );
    world.send(event);
}

/// Finish a scripted goal that may have heard amendments or a met dependency.
pub(crate) fn report_read_goal(world: &mut World, run: &engine::Assignment) {
    world.scripted_read_inbox(run);
    let turns = live_task(world, run.task).turn();
    let key = Key::Core(jig_domain_core::Key::Core(jig_domain_core::CoreKey::RunProof(run.task)));
    let Some(Record::Core(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::RunProof(proof)))) =
        world.store.rows.get(&key)
    else {
        panic!("the goal's run proof");
    };
    let read = proof.turn.as_ref().and_then(|turn| turn.read);
    let end = tasks::End::Finished {
        result: tasks::TaskResult::Report { raised: Box::new([]), words: b"Ready to land".as_slice().into() },
        cancel_delegates: false,
    };
    let mut event = world.protocol.answer(Token::new(7), run.task, run.attempt, 5, end, engine::Parts::none());
    let engine::Event::Worker(engine::WorkerInput::Link {
        link: engine::Link::Up { up: host::LinkUp::Answer { answer, .. }, .. },
        ..
    }) = &mut event
    else {
        panic!("worker answer")
    };
    answer.turns = turns;
    answer.read = read.map(Token::new);
    world.send(event);
}

pub(super) fn finish_goal(world: &mut World, goal: &engine::Assignment) {
    if ended(world, goal.task).is_none() {
        finish_run(world, goal, tasks::TaskResult::Report { raised: Box::new([]), words: b"Done".as_slice().into() });
    }
    wait_finished_goal(world, goal.task);
}

pub(super) fn wait_finished_goal(world: &mut World, goal: u64) {
    wait_finished_goal_with(world, goal, |_| {});
}

pub(super) fn wait_finished_goal_with(world: &mut World, goal: u64, mut drive_peers: impl FnMut(&mut World)) {
    let mut passed = None;
    for _ in 0..STEPS {
        if ended(world, goal).is_some() {
            break;
        }
        // These callers check the work or its children, not the closer's CI
        // wait. Pass the held branch's head when the closer asks for it.
        if let Some(closer) = live_task(world, goal).closer
            && let Some(landing) = super::goal_closer::closer_row(world, closer).and_then(|row| row.closer.landing)
            && let Some(row) = world.store.change(landing)
            && let Some((head, queued)) = landing_ci_state(&row)
            && passed != Some((head, queued))
        {
            pass_landing_ci(world, &row, head);
            passed = Some((head, queued));
        }
        drive_peers(world);
        world.tick();
    }
    let done = ended(world, goal).unwrap_or_else(|| {
        let task = live_task(world, goal);
        let closer = task.closer.and_then(|closer| super::goal_closer::closer_row(world, closer));
        let landing = closer.and_then(|row| row.closer.landing).and_then(|task| world.store.change(task));
        let approvals = world.root.forge().approval_waits(world.env.wall, &world.env.limits.forge);
        panic!(
            "goal {goal} did not end: {:?}; closer {closer:?}; landing {:?}; approvals {approvals:?}",
            task.phase,
            landing.map(|row| (
                ended(world, row.task).unwrap_or_else(|| live_task(world, row.task)).phase.clone(),
                row.change.state,
                row.delegate,
                row.change.gates,
                row.owner_ask
            ))
        )
    });
    assert!(matches!(done.phase, tasks::Phase::Ended(tasks::Ending::Done(_))));
    world.until(Until::Ready);
}
