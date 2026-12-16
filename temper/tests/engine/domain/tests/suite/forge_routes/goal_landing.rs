//! A goal lands its held branch without handing it to the change
//! (temper/docs/design/domain/agent/tools-change.md, 1; temper/docs/design/domain/forge/change/README.md, 1 and temper/docs/design/domain/forge/branches.md).
//! Its delegates' moves become its landing's new head, and its close releases the branch
//! (temper/docs/design/domain/forge/change/drift.md, 1; temper/docs/design/domain/after-landing.md, 6).
use super::goal_branch::{branch_tip, change, forge_hold, resource, running_goal, writer};
use super::*;

const STEPS: u32 = 1000; // The forge world's bound for a full landing and hold release.
const LANDING_CALL: u64 = 95;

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

fn settle_scope_question(
    world: &mut World,
    goal: &engine::Assignment,
    child: u64,
    producer: &engine::Assignment,
    call: u64,
    words: &[u8],
    release: bool,
) {
    world.producer_question(producer, call, words);
    world.until(Until::Ready);
    if release {
        for _ in 0..STEPS {
            world.tick();
            if matches!(live_task(world, child).phase, tasks::Phase::Held { .. }) && world.store.pending.is_empty() {
                break;
            }
        }
        assert!(matches!(live_task(world, child).phase, tasks::Phase::Held { .. }));
        let revision = live_task(world, child).revisions.hold;
        assert!(matches!(
            world.scripted_call(goal, call + 1, engine::Tool::Release { target: child, revision, again: None }),
            engine::CallAnswer::Revised { .. }
        ));
    }
    for _ in 0..STEPS {
        world.tick();
        if world
            .store
            .change_hot(child)
            .expect("durable change")
            .questions
            .open
            .first()
            .is_some_and(|q| q.stands == temper_engine_domain_forge_change::Stands::Asked)
        {
            break;
        }
    }
    let question = questions::replies(world, goal.task, child)
        .into_iter()
        .find(|word| word.kind == tasks::MessageKind::Question && word.words.as_ref() == words)
        .expect("scope question reaches goal")
        .number;
    world.goal_answer(goal, call + 2, child, question, b"Yes, keep this scope.");
    questions::wait_answer(world, producer.task, child);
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
fn a_whole_goals_words_only_child_lands_into_its_goal_branch() {
    let (mut world, goal, branch) = goal_branch::running_stock_goal_after(|world| {
        project_plan(world);
    });
    let main = branch_tip(&mut world, b"main");
    // Reconstructed brief: the retained walk has no verbatim tool transcript.
    let answer = mine(&mut world, &goal, LANDING_CALL,
        br#"{"words":"Commit the source draft and product document to the goal branch. Land the whole goal after its checks."}"#);
    let Some(engine::CallAnswer::Delegated(made)) = answer else { panic!("child change admitted: {answer:?}") };
    let child = made[0].task;
    world.until(Until::Ready);
    assert_eq!(row(&world, child).base, branch, "words-only child stays on the whole goal's branch");
    let producer = questions::next_producer(&mut world, child);
    settle_scope_question(&mut world, &goal, child, &producer, 110, b"May I commit the source draft?", false);
    settle_scope_question(&mut world, &goal, child, &producer, 120, b"May I commit the product document?", true);
    let change_branch = row(&world, child).branch.clone();
    push_goal_child(&mut world, &producer, &branch, b"draft.md", b"");
    let draft = branch_tip(&mut world, &change_branch);
    let head = world.worker_commit(draft, b"product.md", b"design");
    world.run_push(&producer, &change_branch, head, 1);
    status(&mut world, head, raw::Check::Passed);
    finish_goal_change(&mut world, child, &producer);
    let number = row(&world, child).pull.expect("child pull");
    let raw::Answer::Pull(pull) = world.external(1, raw::Op::Read(raw::Read::Pull { number })) else {
        panic!("child pull")
    };
    assert_eq!(pull.base, branch);
    assert_ne!(branch_tip(&mut world, &branch), main);
    assert_eq!(branch_tip(&mut world, b"main"), main);
    assert!(ended(&world, goal.task).is_none(), "the goal remains live after its child lands");
    let head = branch_tip(&mut world, &branch);
    let landing = super::goal_closer::start_landing(&mut world, &goal);
    status(&mut world, head, raw::Check::Passed);
    await_landed(&mut world, landing);
    let raw::Answer::Pull(pull) = world
        .external(1, raw::Op::Read(raw::Read::Pull { number: row(&world, landing).pull.expect("whole goal pull") }))
    else {
        panic!("whole goal pull")
    };
    assert_eq!(pull.base.as_ref(), b"main");
    assert_eq!(pull.head, branch);
    assert!(pull.merged.is_some());
    assert_ne!(branch_tip(&mut world, b"main"), main);
    finish_goal(&mut world, &goal);
    world.close();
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

fn refused(world: &mut World, run: &engine::Assignment, call: u64, input: &[u8], words: &[u8]) {
    world.until(Until::Ready);
    let made = live_task(world, run.task).made;
    let tasks: Vec<_> = world
        .store
        .rows
        .keys()
        .filter(|key| {
            matches!(
                key,
                Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Live(_) | tasks::Key::Ended(_)))
                    | Key::Forge(forge_top::Key::ChangeHot(_))
            )
        })
        .cloned()
        .collect();
    let errors = world.call_errors.len();
    assert_eq!(mine(world, run, call, input), None);
    assert_eq!(world.call_errors.len(), errors + 1);
    assert_eq!(world.call_errors[errors].text.as_ref(), words);
    assert_eq!(live_task(world, run.task).made, made, "a refused call builds no delegate");
    assert_eq!(
        world
            .store
            .rows
            .keys()
            .filter(|key| matches!(
                key,
                Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Live(_) | tasks::Key::Ended(_)))
                    | Key::Forge(forge_top::Key::ChangeHot(_))
            ))
            .cloned()
            .collect::<Vec<_>>(),
        tasks
    );
}

const OUTSIDE_GOAL: &[u8] = b"landing: the recipe decides where this change lands; omit landing or name that branch";

#[test]
fn a_whole_goals_explicit_base_child_is_refused_before_delegation() {
    let (mut world, goal, _) = running_goal();
    refused(&mut world, &goal, LANDING_CALL, br#"{"words":"Bypass goal isolation","landing":"main"}"#, OUTSIDE_GOAL);
    refused(
        &mut world,
        &goal,
        LANDING_CALL + 1,
        br#"{"changes":[{"words":"Valid child"},{"words":"Bypass goal isolation","landing":"main"}]}"#,
        OUTSIDE_GOAL,
    );
    world.close();
}

fn parallel_goal(nested: bool) -> (World, engine::Assignment, Box<[u8]>) {
    let world = World::configured_limits(
        true,
        true,
        true,
        STEPS,
        Gate::default(),
        None,
        goal_branch::with_goals(StoryLimits {
            slots: Some(3),
            delegation_depth: nested.then_some(5),
            tasks_batch: Some(2),
            authority_batch: Some(2),
            ..StoryLimits::default()
        }),
    );
    let mut world = if nested { goal_branch::nested_method(world) } else { goal_branch::method(world) };
    world.send(protocol::hello_slots(Token::new(7), 3, Box::new([])));
    let goal = goal_branch::assign_goal(&mut world, 92, goal_branch::goal_request(goal_branch::DEFAULT_WORDS));
    let branch = format!("temper/{}/g{}", goal.task, goal.task).into_bytes().into_boxed_slice();
    (world, goal, branch)
}

#[test]
fn a_whole_goals_batched_omissions_stay_on_its_goal_branch() {
    let (mut world, goal, branch) = parallel_goal(false);
    let answer =
        mine(&mut world, &goal, LANDING_CALL, br#"{"changes":[{"words":"First child"},{"words":"Second child"}]}"#);
    let Some(engine::CallAnswer::Delegated(made)) = answer else { panic!("batch admitted: {answer:?}") };
    assert_eq!(made.len(), 2);
    world.until(Until::Ready);
    let mut producers = Vec::new();
    for child in &made {
        producers.push(questions::next_producer(&mut world, child.task));
    }
    for (child, producer) in made.iter().zip(&producers) {
        assert!(
            live_task(&world, child.task)
                .spec
                .parameters
                .contains(&tasks::Parameter::Bytes { name: 2, value: branch.clone() })
        );
        // Each child adds a distinct path that a Git tree can represent.
        let file = format!("child-{}.md", child.task);
        push_goal_child(&mut world, producer, &branch, file.as_bytes(), b"");
        finish_goal_change(&mut world, child.task, producer);
    }
    assert_eq!(world.merges, TWO_CHANGE_MERGES);
    finish_goal(&mut world, &goal);
    assert_eq!(world.merges, GOAL_MERGES);
    world.close();
}

#[test]
fn a_held_subtrees_change_lands_into_its_branch_and_refuses_the_base() {
    let (mut world, goal, branch) = parallel_goal(true);
    let assigned = world.assigned.len();
    let answer = world.scripted_call(
        &goal,
        LANDING_CALL,
        engine::Tool::Goal {
            work: engine::RoleWork::default(),
            words: b"Coordinate a child".as_slice().into(),
            recipe: Some(b"child".as_slice().into()),
            advisor: false,
            agree: false,
        },
    );
    assert!(matches!(answer, engine::CallAnswer::Delegated(_)), "subtree coordinator admitted: {answer:?}");
    let coordinator = reviews::next_assignment(&mut world, assigned);
    let child_branch = format!("temper/{}/g{}", goal.task, coordinator.task).into_bytes().into_boxed_slice();
    assert_ne!(child_branch, branch);
    assert_goal_holds(&world, coordinator.task, &child_branch);
    refused(
        &mut world,
        &coordinator,
        LANDING_CALL + 1,
        br#"{"words":"Bypass from subtree","landing":"main"}"#,
        OUTSIDE_GOAL,
    );
    let answer = mine(&mut world, &coordinator, LANDING_CALL + 2, br#"{"words":"A child from the subtree"}"#);
    let Some(engine::CallAnswer::Delegated(made)) = answer else { panic!("subtree child admitted: {answer:?}") };
    assert!(
        live_task(&world, made[0].task)
            .spec
            .parameters
            .contains(&tasks::Parameter::Bytes { name: 2, value: child_branch.clone() })
    );
    let child = made[0].task;
    let producer = questions::next_producer(&mut world, child);
    push_goal_child(&mut world, &producer, &child_branch, b"subtree", b"");
    finish_goal_change(&mut world, child, &producer);
    let tip = branch_tip(&mut world, &child_branch);
    let landing = super::goal_closer::start_landing(&mut world, &coordinator);
    assert_eq!(row(&world, landing).base, branch);
    status(&mut world, tip, raw::Check::Passed);
    await_landed(&mut world, landing);
    super::goal_closer::wait_ended(&mut world, coordinator.task);
    assert!(ended(&world, coordinator.task).is_some());
    finish_goal(&mut world, &goal);
    world.close();
}

const PLAN_MERGES: u32 = 1; // The plan change into g, before L merges.
const TWO_CHANGE_MERGES: u32 = 2; // The plan and implementation changes into g.
const GOAL_MERGES: u32 = 3; // Those two changes, then L's whole goal branch into main.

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

fn checking_landing() -> (World, engine::Assignment, Box<[u8]>, u64, u64) {
    let (mut world, goal, branch) = running_project_goal();
    let head = land_into_goal(&mut world, &goal, &branch, LANDING_CALL + 1, b"plan");
    status(&mut world, head, raw::Check::Pending);
    let landing = super::goal_closer::start_landing(&mut world, &goal);
    wait_checking(&mut world, landing, head);
    let goal = super::goal_closer::wake_goal(&mut world, goal.task, 104);
    (world, goal, branch, landing, head)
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

#[test]
fn a_closers_landing_checks_its_updates_head_and_lands_with_or_without_a_close_out() {
    use temper_engine_domain_forge_change::State;
    for close_out in [false, true] {
        let (mut world, goal, branch, closer, landing) = super::goal_closer::updating_landing(close_out);
        let State::Updating { from, .. } = row(&world, landing).change.state else { panic!("updating") };
        world.forge_reads = Some(Vec::new());
        for _ in 0..STEPS {
            world.tick();
            assert_not_held(&world, landing);
            if matches!(row(&world, landing).change.state, State::Checking { .. }) {
                break;
            }
        }
        let head = branch_tip(&mut world, &branch);
        assert_ne!(translate::commit(head), from);
        assert_eq!(row(&world, landing).change.state, State::Checking { head: translate::commit(head) });
        assert_eq!(row(&world, landing).change.clean.as_ref(), &[from]);
        assert_eq!(row(&world, landing).change.updates, 1);
        assert_goal_holds(&world, goal.task, &branch);
        let mut read_ci = false;
        for _ in 0..STEPS {
            world.tick();
            assert_not_held(&world, landing);
            read_ci = world.forge_reads.as_ref().expect("reads recorded").iter().any(|(_, read)| {
                matches!(read, skein_forge::api::Read::Checks { commit } if *commit == translate::commit(head))
                || matches!(read, skein_forge::api::Read::Pull { number, ci: true } if row(&world, landing).pull == Some(*number))
            });
            if read_ci {
                break;
            }
        }
        assert!(read_ci, "the updated head is checked afresh");
        assert_landing_at(&mut world, landing, head);
        super::goal_closer::wait_ended(&mut world, closer);
        world.close();
    }
}

#[test]
fn a_push_from_outside_during_a_closers_landing_update_holds_with_both_heads() {
    use temper_engine_domain_forge_change::{Cause, State};
    let (mut world, goal, branch, _, landing) = super::goal_closer::updating_landing(false);
    let expected = row(&world, landing).change.last_head.expect("own head");
    world.hold_write_answers = Some(HoldWrite::All);
    let head =
        fake::advance(&mut world.fake, &world.fake_env, b"org/repo", &branch, b"outside", b"another identity", 2)
            .expect("outside push");
    world.send(engine::Event::Forge(Box::new(forge_top::Event::Hint {
        hint: skein_forge::api::Hint {
            repository: forge_world::REPO,
            change: skein_forge::api::Change::BranchMoved {
                branch: branch.clone(),
                head: translate::commit(head),
                actor: 2,
            },
            key: None,
        },
    })));
    for _ in 0..STEPS {
        world.tick();
        if matches!(live_task(&world, landing).phase, tasks::Phase::Held { .. }) {
            break;
        }
    }
    assert!(matches!(
        row(&world, landing).change.state,
        State::Held { hold: temper_engine_domain_forge_change::Hold { cause: Cause::BranchMoved, .. }, .. }
    ));
    let tasks::Phase::Held { source: Some(source), why: tasks::Hold::Drift, .. } = &live_task(&world, landing).phase
    else {
        panic!("drift's task account: {:?}", live_task(&world, landing).phase)
    };
    let tasks::HoldSource::Account { words, .. } = source.as_ref() else { panic!("drift account") };
    let before = forge_top::commit_text(&expected);
    let after = forge_top::commit_text(&translate::commit(head));
    let prefix = format!(
        "its branch moved: expected {}, found {}; temper's last write on it: open pull of ",
        core::str::from_utf8(&before[..12]).unwrap(),
        core::str::from_utf8(&after[..12]).unwrap()
    );
    let revision = live_task(&world, landing).revisions.hold;
    let tail = format!(
        "; resolve this reason, then task release {landing} --hold {revision}; or task cancel {landing} REASON"
    );
    let account = words.strip_suffix(tail.as_bytes()).expect("current hold's recovery tail");
    assert!(account.starts_with(prefix.as_bytes()) && account.ends_with(b", confirmed"), "{words:?}");
    world.hold_write_answers = None;
    world.events.extend(world.held_write_answers.drain(..));
    world.signed_in = None;
    world.sign_in();
    cancel_task(&mut world, goal.task);
    world.close();
}

#[test]
fn a_change_into_the_goal_branch_while_its_landing_is_checked_is_its_new_head() {
    let (mut world, goal, branch, landing, old) = checking_landing();
    let head = land_into_goal(&mut world, &goal, &branch, LANDING_CALL + 2, b"implementation");
    assert_ne!(head, old);
    status(&mut world, head, raw::Check::Pending);
    let mut read_ci = false;
    for _ in 0..STEPS {
        world.tick();
        assert_not_held(&world, landing);
        read_ci |= world.pending.values().any(|op| {
            matches!(op,
            skein_forge::api::Op::Read(skein_forge::api::Read::Checks { commit })
                if *commit == translate::commit(head))
                || matches!(op, skein_forge::api::Op::Read(skein_forge::api::Read::Pull { number, ci: true })
                    if row(&world, landing).pull == Some(*number))
        });
        if read_ci && row(&world, landing).change.last_head == Some(translate::commit(head)) {
            break;
        }
    }
    assert!(read_ci, "CI is read at the goal branch's new head");
    assert_eq!(row(&world, landing).change.last_head, Some(translate::commit(head)));
    assert_eq!(world.merges, TWO_CHANGE_MERGES, "the goal landing waits for CI at its new head");
    assert_landing_at(&mut world, landing, head);
    assert_eq!(world.merges, GOAL_MERGES);
    assert_goal_holds(&world, goal.task, &branch);
    finish_goal(&mut world, &goal);
    // The slow CI observations can outlive the small profile's sign-in.
    world.signed_in = None;
    world.sign_in();
    world.close();
}

#[test]
fn a_move_of_the_goal_branch_by_another_identity_holds_its_landing_for_drift() {
    use temper_engine_domain_forge_change::{Cause, State};
    let (mut world, goal, branch, landing, old) = checking_landing();
    let head = fake::advance(&mut world.fake, &world.fake_env, b"org/repo", &branch, b"outside", b"pushed", 2)
        .expect("another identity moves the goal branch");
    status(&mut world, head, raw::Check::Pending);
    world.send(engine::Event::Forge(Box::new(forge_top::Event::Hint {
        hint: skein_forge::api::Hint {
            repository: forge_world::REPO,
            change: skein_forge::api::Change::BranchMoved {
                branch: branch.clone(),
                head: translate::commit(head),
                actor: 2,
            },
            key: None,
        },
    })));
    for _ in 0..STEPS {
        world.tick();
        if matches!(
            row(&world, landing).change.state,
            State::Held { hold: temper_engine_domain_forge_change::Hold { cause: Cause::BranchMoved, .. }, .. }
        ) && matches!(live_task(&world, landing).phase, tasks::Phase::Held { .. })
            && forge_hold(&world, &branch).is_some_and(|hold| hold.drift.is_some())
        {
            break;
        }
    }
    assert!(matches!(
        row(&world, landing).change.state,
        State::Held { hold: temper_engine_domain_forge_change::Hold { cause: Cause::BranchMoved, .. }, .. }
    ));
    assert!(matches!(live_task(&world, landing).phase, tasks::Phase::Held { .. }));
    let hold = forge_hold(&world, &branch).expect("the goal retains its branch");
    assert_eq!(hold.task, goal.task);
    assert_eq!(
        hold.drift.as_ref().expect("the hold names the outside move").change,
        forge_top::DriftChange::Branch { expected: translate::commit(old), observed: Some(translate::commit(head)) }
    );
    assert_eq!(row(&world, landing).drift, Some(Cause::BranchMoved));
    assert_eq!(world.merges, PLAN_MERGES, "only the plan landed; the goal landing merges nothing");
    let number = row(&world, landing).pull.expect("goal landing pull");
    assert!(!world.writes.iter().any(|write| matches!(write,
        skein_forge::api::Write::Merge { number: pull, .. } if *pull == number)));
    assert_eq!(branch_tip(&mut world, &branch), head, "the outside move is kept");
    // The slow branch observation can outlive the small profile's sign-in.
    world.signed_in = None;
    world.sign_in();
    cancel_task(&mut world, goal.task);
    assert_eq!(world.merges, PLAN_MERGES);
    world.close();
}

fn branch_deleted(world: &World, branch: &[u8]) -> bool {
    world.writes.iter().any(|write| {
        matches!(write,
        skein_forge::api::Write::DeleteBranch { branch: deleted } if deleted.as_ref() == branch)
    })
}

#[test]
fn a_goal_closing_after_its_landing_deletes_its_branch() {
    let (mut world, goal, branch, landing, head) = checking_landing();
    assert_landing_at(&mut world, landing, head);
    assert!(matches!(
        ended(&world, landing).expect("landing result given").phase,
        tasks::Phase::Ended(tasks::Ending::Done(tasks::TaskResult::Change { .. }))
    ));
    let closer = live_task(&world, goal.task).closer.expect("the landing's requester");
    assert!(
        world.store.rows.values().any(|record| matches!(record,
        Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Activity(activity))) if activity.task == closer
        && matches!(&activity.line, tasks::Line::Heard(message) if message.from == tasks::Party::Task(landing)
            && matches!(message.kind, tasks::MessageKind::Result(tasks::ResultKind::Change { .. }))))),
        "the closer hears its landing's result"
    );
    assert_goal_holds(&world, goal.task, &branch);
    assert!(!branch_deleted(&world, &branch), "L leaves g to G's release");
    finish_goal(&mut world, &goal);
    assert!(branch_deleted(&world, &branch), "G's release deletes the branch it landed");
    assert!(forge_hold(&world, &branch).is_none());
    let raw::Answer::Cloned { branches, .. } = world.external(1, raw::Op::Git(raw::Git::Clone)) else {
        panic!("repository branches")
    };
    assert!(!branches.iter().any(|found| found.branch == branch), "g is absent from the forge");
    world.close();
}

#[test]
fn a_goal_closing_after_cancelling_its_landing_keeps_its_branch() {
    let (mut world, goal, branch, landing, head) = checking_landing();
    cancel_task(&mut world, landing);
    assert_eq!(row(&world, landing).change.state, temper_engine_domain_forge_change::State::Ended);
    assert_eq!(world.merges, PLAN_MERGES, "L was cancelled before its merge");
    assert_goal_holds(&world, goal.task, &branch);
    assert!(!branch_deleted(&world, &branch), "L's cancel deletes no goal branch");
    // Cancelling an attempt alone leaves the closer responsible for landing.
    // End the goal without landing by cancelling the work, including its closer.
    cancel_task_with_key(&mut world, goal.task, 97);
    assert!(forge_hold(&world, &branch).is_none(), "G releases its hold");
    assert!(!branch_deleted(&world, &branch), "G keeps its unlanded branch");
    assert_eq!(branch_tip(&mut world, &branch), head);
    assert_eq!(world.merges, PLAN_MERGES);
    world.close();
}

#[test]
fn a_goal_branch_read_sent_before_a_merge_into_it_does_not_hold_its_landing() {
    let (mut world, goal, branch, landing, old) = checking_landing();
    let (change, producer) = producing_into_goal(&mut world, &goal, &branch, LANDING_CALL + 2, b"implementation");
    let read = super::goal_branch::start_slow_keep_read(&mut world, &branch);
    assert_eq!(row(&world, landing).change.last_head, Some(translate::commit(old)));
    finish_goal_change(&mut world, change, &producer);
    let head = branch_tip(&mut world, &branch);
    assert_ne!(head, old);
    assert!(world.pending.contains_key(&read), "the change lands while g's old read is still unanswered");
    status(&mut world, head, raw::Check::Pending);
    let mut stale_answered = false;
    for _ in 0..STEPS {
        world.tick();
        assert_not_held(&world, landing);
        stale_answered |= world.events.iter().any(|event| {
            matches!(event,
            engine::Event::Forge(event) if matches!(event.as_ref(),
                forge_top::Event::Client(skein_forge_client::Event::Answered {
                    call, result: Ok(skein_forge::api::Answer::Commit(tip)), ..
                }) if *call == read && *tip == translate::commit(old)))
        });
        if stale_answered && row(&world, landing).change.last_head == Some(translate::commit(head)) {
            break;
        }
    }
    assert!(stale_answered, "the delayed read answers A after B has landed into g");
    assert_eq!(row(&world, landing).change.last_head, Some(translate::commit(head)));
    assert_landing_at(&mut world, landing, head);
    assert_eq!(world.merges, GOAL_MERGES);
    finish_goal(&mut world, &goal);
    world.close();
}
