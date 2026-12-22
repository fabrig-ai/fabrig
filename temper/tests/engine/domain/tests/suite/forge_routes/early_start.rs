//! Early producers, their once rule and kept landings.
use super::goal_branch::branch_tip;
use super::*;
use jig_domain_core::test_access;
use temper_engine_domain_forge_change as change;
use temper_engine_domain_world::observed_run::ObservedRun;

const CHANNEL: Token = Token::new(7);
const STEPS: u32 = 1000; // A full change landing, including fresh reads and hold release.
const WORKER_SLOTS: u32 = 4; // The goal and three producers can run together.
const TWO_CHANGES: usize = 2;
const RESULT_BYTES: u32 = 224; // Three results, a landing subscription and 128 bytes of core news fit 1024 bytes.

fn world() -> World {
    world_with(false)
}

fn world_with(across: bool) -> World {
    world_with_inbox(across, None)
}

fn world_with_inbox(across: bool, inbox_bytes: Option<u32>) -> World {
    world_with_limits(across, inbox_bytes, None, 1, false)
}

fn world_with_limits(
    across: bool,
    inbox_bytes: Option<u32>,
    spec_bytes: Option<u32>,
    dependencies: u32,
    report: bool,
) -> World {
    // A dependent can be assigned while all its prerequisite producers are live.
    let slots = WORKER_SLOTS.max(dependencies + 2);
    let mut world = World::configured_limits(
        true,
        true,
        true,
        STEPS,
        Gate::default(),
        None,
        goal_branch::with_goals(StoryLimits {
            across,
            inbox_bytes,
            spec_bytes,
            slots: Some(slots),
            result_bytes: Some(RESULT_BYTES),
            tasks_batch: Some(dependencies.max(2)),
            authority_batch: (dependencies > 2).then_some(dependencies),
            tasks_dependencies: Some(dependencies),
            // With several prerequisites, main, g, and the producer refs coexist.
            forge_branches: (dependencies > 2).then_some(dependencies + 3),
            ..StoryLimits::default()
        }),
    );
    let segments = [b"forge".as_slice(), b"forge.example", b"org", b"repo", b"branch"].map(Box::from);
    world = world.with_landing_deployment(Box::new([
        engine::LandingRule {
            sets: Box::new([]),
            connector: 0,
            kind: 4,
            enforce: true,
            pattern: authority::Pattern {
                segments: segments.clone().into(),
                last: authority::Last::Exact(b"main".as_slice().into()),
            },
            ci: true,
            up_to_date: true,
            pull_request: true,
            gates: Box::new([]),
            approvals: Box::new([]),
        },
        engine::LandingRule {
            sets: Box::new([]),
            connector: 0,
            kind: 4,
            enforce: true,
            pattern: authority::Pattern {
                segments: segments.into(),
                last: authority::Last::Open(b"temper".as_slice().into()),
            },
            ci: false,
            up_to_date: false,
            pull_request: true,
            gates: Box::new([]),
            approvals: Box::new([]),
        },
    ]));
    let mut world = if across {
        goal_branch::repository_method(world)
    } else if report {
        goal_branch::method_with_report(world)
    } else {
        goal_branch::method(world)
    };
    world.send(protocol::hello_slots(CHANNEL, slots, Box::new([])));
    world
}

fn change_row(world: &World, task: u64) -> forge_top::ChangeRow {
    world.store.change(task).expect("durable change")
}

fn ended(world: &World, task: u64) -> bool {
    world.store.rows.contains_key(&Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Ended(task))))
}

pub(super) fn finish(world: &mut World, producer: &engine::Assignment, title: &[u8]) {
    let branch = producer.workspace.repositories[0].push.as_ref().expect("push branch");
    let head = branch_tip(world, branch);
    let event = world.protocol.answer(
        CHANNEL,
        producer.task,
        producer.attempt,
        5,
        tasks::End::Finished {
            result: tasks::TaskResult::Change {
                raised: Box::new([]),
                title: tasks::ChangeTitle::new(title.into()),
                connector: 0,
                kind: 2,
                resource: forge_top::tag(forge_world::REPO.forge, forge_world::REPO.repository),
                words: b"Done: pushed.".as_slice().into(),
            },
            cancel_delegates: false,
        },
        pushed_parts(producer, translate::commit(head)),
    );
    world.send(event);
}

pub(super) fn push(world: &mut World, producer: &engine::Assignment, base: u64, file: &[u8]) -> u64 {
    let item = &producer.workspace.repositories[0];
    let branch = item.push.as_ref().expect("producer destination");
    let head = world.worker_commit(base, file, b"added");
    world.worker_push((CHANNEL, producer.task, producer.attempt), item, branch, head, 2);
    head
}

fn pushed_parts(producer: &engine::Assignment, commit: skein_forge::api::Commit) -> engine::Parts {
    engine::Parts {
        copy: None,
        pushed: Box::new([forge_top::Pushed { tag: producer.workspace.repositories[0].tag, commit, checked: true }]),
        ..engine::Parts::none()
    }
}

fn report_push(world: &mut World, producer: &engine::Assignment, head: u64, checked: bool) {
    let mut parts = pushed_parts(producer, translate::commit(head));
    parts.pushed[0].checked = checked;
    let event = world.protocol.answer(CHANNEL, producer.task, producer.attempt, 0, tasks::End::Parked, parts);
    world.send(event);
    world.until(Until::Ready);
}

pub(super) fn report_checked_push(world: &mut World, producer: &engine::Assignment, head: u64) {
    report_push(world, producer, head, true);
}

pub(super) fn continue_producer(world: &mut World, producer: &engine::Assignment) -> ObservedRun {
    let mut key = [0; 16];
    key[..8].copy_from_slice(&producer.task.to_le_bytes());
    key[8..].copy_from_slice(&producer.attempt.to_le_bytes());
    world.send(engine::Event::Party(engine::PartyInput::Act {
        act: Box::new({
            let intent = jig_domain_people::PartyIntent::one(
                jig_domain_contract::requests::ApplicationScope::Project(1),
                jig_domain_contract::ops::Op::Message {
                    task: producer.task,
                    words: b"Continue the change".as_slice().into(),
                    kind: jig_domain_contract::ops::MessageKind::Words,
                },
            );
            jig_domain_contract::ops::Act {
                by: jig_domain_contract::ops::Actor::Party {
                    reply: ReplyTo::new(Token::new(951)),
                    sign_in: world.signed_in.expect("owner session"),
                    key,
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
    for _ in 0..STEPS {
        world.tick();
        if let Some(run) =
            world.assigned.iter().rev().find(|run| run.task == producer.task && run.attempt > producer.attempt)
        {
            return run.clone();
        }
    }
    panic!("the producer resumes after reporting its push")
}

pub(super) fn checked_push(
    world: &mut World,
    producer: &engine::Assignment,
    base: u64,
    file: &[u8],
) -> (u64, ObservedRun) {
    let head = push(world, producer, base, file);
    report_checked_push(world, producer, head);
    (head, continue_producer(world, producer))
}

fn assert_landed_tree(world: &World, main: u64, tip: u64, c2_head: u64, c3_head: u64) {
    let tree = &world.fake.object(tip).expect("goal tip").tree;
    let pushed_tree = &world.fake.object(c3_head).expect("C3 pushed head").tree;
    assert_eq!(tree.len(), pushed_tree.len());
    for (path, content) in pushed_tree {
        assert_eq!(tree.get(path), Some(content), "the goal tip holds C3's pushed tree");
    }
    let dependency_tree = &world.fake.object(c2_head).expect("C2 pushed head").tree;
    let base_tree = &world.fake.object(main).expect("main tip").tree;
    for (path, content) in dependency_tree {
        if !base_tree.contains_key(path) {
            assert_eq!(tree.get(path), Some(content), "C2's added path is kept");
        }
    }
}

pub(super) fn goal_world() -> (World, ObservedRun, Box<[u8]>, u64) {
    goal_world_in(world())
}

pub(super) fn goal_world_with_report() -> (World, ObservedRun, Box<[u8]>, u64) {
    goal_world_in(world_with_limits(false, None, None, 1, true))
}

fn goal_world_in(mut world: World) -> (World, ObservedRun, Box<[u8]>, u64) {
    let goal = goal_branch::assign_goal(&mut world, 92, goal_branch::goal_request(goal_branch::DEFAULT_WORDS));
    world.until(Until::Ready);
    let branch = format!("temper/{}/g{}", goal.task, goal.task).into_bytes().into_boxed_slice();
    let main = branch_tip(&mut world, &branch);
    (world, goal, branch, main)
}

fn call(world: &mut World, goal: &engine::Assignment, tool: engine::Tool) -> engine::CallAnswer {
    let number = u64::try_from(world.answers.len()).expect("bounded calls") + 93;
    call_number(world, goal, number, tool)
}

fn call_number(world: &mut World, goal: &engine::Assignment, number: u64, tool: engine::Tool) -> engine::CallAnswer {
    let before = world.answers.len();
    let event = world.protocol.call(
        CHANNEL,
        goal.task,
        goal.attempt,
        number,
        engine::Call { completion: 1, position: u32::try_from(number).expect("bounded calls"), tool },
    );
    world.send(event);
    for _ in 0..STEPS {
        world.tick();
        if let Some(answer) = world.answers.get(before) {
            return answer.clone();
        }
    }
    panic!("goal call {number} answered: {:?}", world.call_errors)
}

pub(super) fn make(world: &mut World, goal: &engine::Assignment, words: &[u8], after: &[u64]) -> u64 {
    let answer = call(
        world,
        goal,
        engine::Tool::Change {
            changes: Box::new([engine::ChangeCall {
                landing: Some(engine::ChangeLanding::Goal),
                after: after.iter().copied().map(engine::ChangeAfter::Task).collect(),
                ..engine::ChangeCall::words(words.into(), Some(b"org/repo".as_slice().into()))
            }]),
        },
    );
    let engine::CallAnswer::Delegated(made) = answer else { panic!("change admitted: {answer:?}") };
    made[0].task
}

pub(super) fn observe_push(world: &mut World, producer: &engine::Assignment) {
    world.send(engine::Event::Forge(Box::new(forge_top::Event::Hint {
        hint: skein_forge::api::Hint {
            repository: forge_world::REPO,
            change: skein_forge::api::Change::Branch(
                producer.workspace.repositories[0].push.clone().expect("push branch"),
            ),
            key: None,
        },
    })));
}

struct EarlyStory {
    world: World,
    goal: ObservedRun,
    branch: Box<[u8]>,
    base: u64,
    dependency: u64,
    change: u64,
    upstream: ObservedRun,
    producer: ObservedRun,
    head: u64,
}

fn early_story(upstream_words: &[u8], words: &[u8]) -> EarlyStory {
    let (mut world, goal, branch, base) = goal_world();
    let dependency = make(&mut world, &goal, upstream_words, &[]);
    let upstream = questions::next_producer(&mut world, dependency);
    let (head, upstream) = checked_push(&mut world, &upstream, base, b"upstream");
    let change = make(&mut world, &goal, words, &[dependency]);
    let producer = questions::next_producer(&mut world, change);
    EarlyStory { world, goal, branch, base, dependency, change, upstream, producer, head }
}

fn no_hold_or_escalation(world: &World, task: u64) {
    assert!(matches!(live_task(world, task).phase, tasks::Phase::Active(_)));
    assert!(matches!(live_task(world, task).escalation, tasks::Escalation::Unheld { .. }));
}

fn merged_start(world: &mut World, base: u64, head: u64) -> u64 {
    let mut tree: std::collections::BTreeMap<_, _> = world
        .fake
        .object(base)
        .expect("base head")
        .tree
        .iter()
        .map(|(path, content)| (path.clone(), content.clone()))
        .collect();
    tree.extend(
        world
            .fake
            .object(head)
            .expect("dependency head")
            .tree
            .iter()
            .map(|(path, content)| (path.clone(), content.clone())),
    );
    let files = tree.into_iter().map(|(path, content)| raw::File { path, content }).collect();
    fake::merge_commit(&mut world.fake, &world.fake_env.limits, base, head, files, b"Merge dependency")
        .expect("prepared start")
}

fn landed(world: &mut World, task: u64) {
    for _ in 0..STEPS {
        world.tick();
        if ended(world, task) {
            break;
        }
    }
    assert!(
        matches!(change_row(world, task).change.state, change::State::Landed { .. }),
        "change {task} landed: {:?}",
        change_row(world, task)
    );
    assert!(ended(world, task));
}

pub(super) fn stop(world: &mut World, goal: &engine::Assignment) {
    stop_task(world, goal.task);
}

pub(super) fn stop_task(world: &mut World, task: u64) {
    world.send(engine::Event::Party(engine::PartyInput::Act {
        act: Box::new({
            let intent = jig_domain_people::PartyIntent::one(
                jig_domain_contract::requests::ApplicationScope::Project(1),
                jig_domain_contract::ops::Op::Cancel { task, reason: b"Story observed".as_slice().into(), grace: None },
            );
            jig_domain_contract::ops::Act {
                by: jig_domain_contract::ops::Actor::Party {
                    reply: ReplyTo::new(Token::new(99)),
                    sign_in: world.signed_in.expect("owner session"),
                    key: [99; 16],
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
    // Cancellation drains internal work; hosted terminals need no quiet-time window.
    world.until(Until::Ready);
    for run in world.assigned.clone() {
        if !ended(world, run.task) {
            let event =
                world.protocol.answer(CHANNEL, run.task, run.attempt, 5, tasks::End::Parked, engine::Parts::none());
            world.send(event);
        }
    }
    for _ in 0..STEPS {
        world.tick();
        if ended(world, task) {
            break;
        }
    }
    assert!(ended(world, task), "story's root cancelled");
    world.close();
}

pub(super) fn active_without_producer(world: &World, task: u64) {
    assert!(matches!(live_task(world, task).phase, tasks::Phase::Active(_)));
    assert_eq!(change_row(world, task).delegate, None, "{:?}", change_row(world, task));
}

#[test]
fn a_coding_agent_reads_its_changes_after_dependency_but_cannot_message_it() {
    use crate::host_calls::scripted_task_read;
    let (mut world, goal, _, base) = goal_world();
    let dependency = make(&mut world, &goal, b"Implement the prerequisite", &[]);
    let upstream = questions::next_producer(&mut world, dependency);
    let (_, upstream) = checked_push(&mut world, &upstream, base, b"prerequisite");
    let answer = call(
        &mut world,
        &goal,
        engine::Tool::Change {
            changes: Box::new([engine::ChangeCall {
                landing: Some(engine::ChangeLanding::Goal),
                after: Box::new([engine::ChangeAfter::Task(dependency)]),
                ..engine::ChangeCall::words(b"Implement the dependent".as_slice().into(), None)
            }]),
        },
    );
    let engine::CallAnswer::Delegated(made) = answer else { panic!("{answer:?}") };
    let producer = questions::next_producer(&mut world, made[0].task);
    let text = scripted_task_read(&mut world, &producer, 300, dependency, false);
    assert!(text.contains("Implement the prerequisite"), "{text}");
    assert!(text.contains("active"), "{text}");
    let input = format!(r#"{{"target":{dependency},"form":"words","words":"Not a reference"}}"#);
    let decoded = temper_engine_smith::call(
        smith_domain_run::CallName { activation: producer.attempt, completion: 1, position: 1 },
        b"message",
        &smith_domain_run::HostInput::attested(input.into_bytes().into()).expect("message input"),
    )
    .expect("message decodes");
    let temper_engine_smith::Decoded::Call(call) = decoded else { panic!("message call") };
    let answer = world.scripted_call(&producer, 301, call.tool);
    let rendered = temper_engine_smith::answer(&answer);
    assert!(rendered.error());
    assert!(
        matches!(&answer, engine::CallAnswer::ToolDenied { findings, .. }
        if findings.as_ref() == [jig_domain_authority::Finding::Reference]),
        "{answer:?}"
    );
    assert!(String::from_utf8_lossy(rendered.text()).contains("task reference"), "{answer:?}");

    let other_change = make(&mut world, &goal, b"No after dependency", &[]);
    let other = questions::next_producer(&mut world, other_change);
    assert_eq!(live_task(&world, other.task).requester, tasks::Party::Task(other_change));
    assert!(
        scripted_task_read(&mut world, &other, 302, dependency, false).contains("Implement the prerequisite"),
        "the root person's current project role permits reading without a dependency"
    );
    let project = live_task(&world, goal.task).project;
    let outcome = super::milestones::ask(
        &mut world,
        181,
        people::PartyIntent::one(
            people::ApplicationScope::Project(project),
            jig_domain_contract::ops::Op::SetRoles { holdings: Box::new([]) },
        ),
    );
    assert_eq!(outcome, people::Outcome::RolesSet { project });
    let text = scripted_task_read(&mut world, &producer, 306, dependency, false);
    assert!(text.contains("Implement the prerequisite") && text.contains("active"), "{text}");
    assert_eq!(scripted_task_read(&mut world, &other, 307, dependency, false), "Task read refused: no reference");
    finish(&mut world, &upstream, b"Prerequisite done");
    landed(&mut world, dependency);
    assert!(
        test_access::core(world.root.test_engine()).tasks.task(dependency).is_none(),
        "dependency retained outside the core"
    );
    let text = scripted_task_read(&mut world, &producer, 303, dependency, false);
    assert!(text.contains("Implement the prerequisite"), "{text}");
    assert!(text.contains("done"), "{text}");
    let text = scripted_task_read(&mut world, &producer, 304, dependency, true);
    assert!(text.contains("Result from 0:"), "{text}");
    assert!(text.contains("pull request #"), "{text}");
    assert_eq!(scripted_task_read(&mut world, &other, 305, dependency, true), "Task read refused: no reference");
    world.close();
}

#[test]
fn a_running_early_producer_asks_then_catches_up_with_a_squashed_dependency() {
    use engine::wire::{Answer, Ask, answer};
    let EarlyStory { mut world, goal, branch, base, dependency: c2, change: c3, upstream, producer, head } =
        early_story(b"Add C2", b"Add C3");
    world.pace_forge_resume_on_tick();
    let dependency_head = translate::commit(head);
    assert_eq!(
        answer(
            &world.root,
            &test_access::core(world.root.test_engine()).tasks.run_context(producer.task).unwrap(),
            producer.attempt,
            Ask::Landed { head: dependency_head }
        ),
        Answer::Unlanded
    );
    let start = merged_start(&mut world, base, head);
    let w = push(&mut world, &producer, start, b"C3");
    finish(&mut world, &upstream, b"Add C2");
    landed(&mut world, c2);
    assert_eq!(world.fake.branch(b"org/repo", &upstream.workspace.repositories[0].push.clone().unwrap()), None);
    let tip = branch_tip(&mut world, &branch);
    assert_ne!(tip, head, "the dependency lands squashed");
    assert_eq!(world.fake.object(tip).unwrap().parent, Some(base));
    assert_eq!(world.fake.object(tip).unwrap().merge_parent, None);
    let before = world.root.deployment().commits;
    assert_eq!(
        answer(
            &world.root,
            &test_access::core(world.root.test_engine()).tasks.run_context(producer.task).unwrap(),
            producer.attempt,
            Ask::Landed { head: dependency_head }
        ),
        Answer::Landed
    );
    for (run, asked_head) in [(&producer, translate::commit(w)), (&goal, dependency_head)] {
        assert_eq!(
            answer(
                &world.root,
                &test_access::core(world.root.test_engine()).tasks.run_context(run.task).unwrap(),
                run.attempt,
                Ask::Landed { head: asked_head }
            ),
            Answer::Unlanded
        );
    }
    assert_eq!(world.root.deployment().commits, before, "the ask keeps nothing");
    // The checkout keeps W, then merges the fetched landing tip, work first.
    let files = world
        .fake
        .object(w)
        .unwrap()
        .tree
        .iter()
        .map(|(path, content)| raw::File { path: path.clone(), content: content.clone() })
        .collect();
    let caught_up = fake::merge_commit(&mut world.fake, &world.fake_env.limits, w, tip, files, b"Merge landing tip")
        .expect("caught-up checkout");
    assert_eq!(world.fake.object(caught_up).unwrap().parent, Some(w));
    assert_eq!(world.fake.object(caught_up).unwrap().merge_parent, Some(tip));
    let destination = producer.workspace.repositories[0].push.clone().unwrap();
    world.run_push(&producer, &destination, caught_up, 2);
    report_checked_push(&mut world, &producer, caught_up);
    assert_eq!(
        answer(
            &world.root,
            &test_access::core(world.root.test_engine()).tasks.run_context(producer.task).unwrap(),
            producer.attempt,
            Ask::Landed { head: dependency_head }
        ),
        Answer::Unlanded
    );
    let resumed = continue_producer(&mut world, &producer);
    assert_eq!(
        answer(
            &world.root,
            &test_access::core(world.root.test_engine()).tasks.run_context(resumed.task).unwrap(),
            resumed.attempt,
            Ask::Landed { head: dependency_head }
        ),
        Answer::Landed
    );
    finish(&mut world, &resumed, b"Add C3");
    landed(&mut world, c3);
    assert!(!test_access::core(world.root.test_engine()).current_proof(resumed.task, resumed.attempt));
    let tip = branch_tip(&mut world, &branch);
    assert_landed_tree(&world, base, tip, head, caught_up);
    stop(&mut world, &goal);
}

fn adopt_library(world: &mut World) {
    world.adopted.clear();
    world.send(engine::Event::Party(engine::PartyInput::Application {
        scope: people::ApplicationScope::Project(1),
        reply_to: ReplyTo::new(Token::new(94)),
        sign_in: world.signed_in.expect("owner session"),
        key: [94; 16],
        digest: [6; 32],
        carried: None,
        request: engine::Application::Forge(forge_top::Ask::Adopt(forge_top::Adoption {
            project: 1,
            home: false,
            forge: forge_world::REPO.forge,
            host: b"forge.example".as_slice().into(),
            owner: b"org".as_slice().into(),
            name: b"lib".as_slice().into(),
            prefix: b"temper/".as_slice().into(),
            role: forge_top::Role::Owned,
            landing: b"main".as_slice().into(),
            ci: true,
            checks: Box::new([]),
        })),
    }));
    world.until(Until::Adopted);
    assert!(
        matches!(world.adopted.as_slice(), [forge_top::ApplicationOutcome::Adopted(_)]),
        "library adopted: {:?}",
        world.adopted
    );
}

#[path = "early_start/cross_repository.rs"]
mod cross_repository;

fn land_through_another_pull(world: &mut World, branch: &[u8], c2_head: u64) {
    world.drain_cut();
    let other_branch = b"other-change".as_slice();
    assert!(matches!(
        world.external(2, raw::Op::Git(raw::Git::Create { branch: other_branch.into(), commit: c2_head })),
        raw::Answer::Branch(_)
    ));
    let other_head = fake::advance(&mut world.fake, &world.fake_env, b"org/repo", other_branch, b"other", b"added", 2)
        .expect("other change");
    let raw::Answer::Created(other_pull) = world.external(
        2,
        raw::Op::Write(raw::Write::OpenPull {
            opens_empty: false,
            title: b"Other change".as_slice().into(),
            body: Box::new([]),
            head: other_branch.into(),
            base: branch.into(),
        }),
    ) else {
        panic!("other pull opened")
    };
    assert!(matches!(
        world.external(
            1,
            raw::Op::Write(raw::Write::Merge {
                number: other_pull,
                head: other_head,
                how: raw::MergeHow::FastForwardOnly
            })
        ),
        raw::Answer::Merged(_)
    ));
    assert_eq!(
        world.external(2, raw::Op::Write(raw::Write::DeleteBranch { branch: other_branch.into() })),
        raw::Answer::Done
    );
    world.fake.reclaim();
}

/// A contained dependency is done, not cancelled.
#[test]
fn an_early_dependent_goes_on_when_its_dependency_is_already_contained() {
    let EarlyStory {
        mut world,
        goal,
        branch,
        base: main,
        dependency: c2,
        change: c3,
        upstream: producer_c2,
        producer: producer_c3,
        head: c2_head,
    } = early_story(b"Add C2", b"Add C3");
    // Keep C2's own merge unsent while C3 starts and another pull lands its head.
    world.fake_env.limits.settle_min = Duration::from_secs(20);
    world.fake_env.limits.settle_max = Duration::from_secs(20);
    finish(&mut world, &producer_c2, b"Add C2");
    assert_eq!(live_task(&world, c3).started_from(), &[c2]);
    assert_eq!(
        producer_c3.workspace.repositories[0].start,
        engine::ForgeStart::Merged { branch: branch.clone(), heads: Box::new([translate::commit(c2_head)]) }
    );
    let start = merged_start(&mut world, main, c2_head);
    for _ in 0..STEPS {
        world.tick();
        if change_row(&world, c2).pull.is_some() {
            break;
        }
    }
    let c2_pull = change_row(&world, c2).pull.expect("C2 opened while settling");
    assert!(!ended(&world, c2));
    world.fake_env.limits.settle_min = Duration::ZERO;
    world.fake_env.limits.settle_max = Duration::ZERO;
    land_through_another_pull(&mut world, &branch, c2_head);
    let c3_head = push(&mut world, &producer_c3, start, b"C3");
    world.send(engine::Event::Forge(Box::new(forge_top::Event::Hint {
        hint: skein_forge::api::Hint {
            repository: forge_world::REPO,
            change: skein_forge::api::Change::Branch(branch.clone()),
            key: None,
        },
    })));
    for _ in 0..STEPS {
        world.tick();
        if ended(&world, c2) {
            break;
        }
    }
    let key = Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Ended(c2)));
    let Some(Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Ended(row)))) = world.store.rows.get(&key)
    else {
        panic!("C2 ends without landing: {:?}", change_row(&world, c2));
    };
    let tasks::Phase::Ended(tasks::Ending::Done(tasks::TaskResult::NoChange { words, .. })) = &row.phase else {
        panic!("C2 is done, not cancelled: {:?}", row.phase);
    };
    let commit = forge_top::commit_text(&translate::commit(c2_head));
    assert_eq!(
        words.as_ref(),
        format!("The landing branch already contains its head {}.", core::str::from_utf8(&commit).expect("hex"))
            .as_bytes()
    );
    assert_eq!(change_row(&world, c2).change.state, change::State::NoChange { words: words.clone() });
    assert!(world.writes.iter().any(|write| matches!(write, skein_forge::api::Write::Post { number, body, .. } if *number == c2_pull && body == words)));
    assert!(
        world
            .writes
            .iter()
            .any(|write| matches!(write, skein_forge::api::Write::Close { number } if *number == c2_pull))
    );
    assert!(world.writes.iter().any(|write| matches!(write, skein_forge::api::Write::DeleteBranch { branch } if *branch == producer_c2.workspace.repositories[0].push.clone().expect("C2 branch"))));
    assert!(live_task(&world, c3).waiting_on.is_empty());
    no_hold_or_escalation(&world, c3);
    finish(&mut world, &producer_c3, b"Add C3");
    landed(&mut world, c3);
    assert_eq!(change_row(&world, c3).change.last_head, Some(translate::commit(c3_head)));
    assert_eq!(
        world.assigned.iter().map(|run| run.task).collect::<std::collections::BTreeSet<_>>().len(),
        TWO_CHANGES + 1,
        "only the goal and the two producers"
    );
    stop(&mut world, &goal);
}

#[test]
fn a_checked_dependency_head_starts_the_dependent_after_restart() {
    let (mut world, goal, branch, base) = goal_world();
    let dependency = make(&mut world, &goal, b"Prerequisite", &[]);
    let upstream = questions::next_producer(&mut world, dependency);
    let checked = push(&mut world, &upstream, base, b"checked");
    report_checked_push(&mut world, &upstream, checked);
    world.drain_cut();
    world.restart_same();
    let answer = call_number(
        &mut world,
        &goal,
        193,
        engine::Tool::Change {
            changes: Box::new([engine::ChangeCall {
                landing: Some(engine::ChangeLanding::Goal),
                after: Box::new([engine::ChangeAfter::Task(dependency)]),
                ..engine::ChangeCall::words(b"Use checked work after restart".as_slice().into(), None)
            }]),
        },
    );
    let engine::CallAnswer::Delegated(made) = answer else { panic!("dependent admitted") };
    let dependent = made[0].task;
    let producer = questions::next_producer(&mut world, dependent);
    assert_eq!(
        producer.workspace.repositories[0].start,
        engine::ForgeStart::Merged { branch, heads: Box::new([translate::commit(checked)]) }
    );
    assert_eq!(live_task(&world, dependent).waiting_on.as_ref(), &[dependency]);
    stop(&mut world, &goal);
}
