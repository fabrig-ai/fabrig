//! Goal trains through the root and worker requests (temper/docs/design/domain/landing-prepare.md, 1.2, temper/docs/design/domain/landing-turn.md, 2, temper/docs/design/domain/landing.md, 15).
use super::super::{goal_branch, goal_closer, goal_landing};
use super::*;

fn goal_world() -> (World, engine::Assignment, Box<[u8]>) {
    goal_world_with(&StoryLimits { turn: true, ..StoryLimits::default() })
}

fn goal_world_with(limits: &StoryLimits) -> (World, engine::Assignment, Box<[u8]>) {
    goal_world_with_gate(limits, Gate::default())
}

fn goal_world_with_gate(limits: &StoryLimits, gate: Gate) -> (World, engine::Assignment, Box<[u8]>) {
    goal_world_with_files(limits, gate, &[])
}

fn goal_world_with_files(
    limits: &StoryLimits,
    gate: Gate,
    files: &[(&[u8], &[u8])],
) -> (World, engine::Assignment, Box<[u8]>) {
    let mut world =
        World::configured_limits(true, true, false, 1000, gate, None, goal_branch::with_goals(limits.clone()))
            .with_sign_in_lifetime(Duration::from_secs(3600));
    if gate.agent {
        world.env.limits.brief.budgets.task = 512;
        let client = world.env.limits.forge.client;
        world = world.with_forge_client(client);
    }
    let mut world = goal_branch::method_with_files(world, files);
    super::goal_landing::project_plan(&mut world);
    let mut hello = hello_prepare(limits.slots.unwrap_or(3));
    let engine::Event::Worker(engine::WorkerInput::Link { link: engine::Link::Hello { hello: worker, .. }, .. }) =
        &mut hello
    else {
        panic!("hello")
    };
    worker.bounds.message_bytes = world.env.limits.tasks.message_bytes;
    world.send(hello);
    let mut call = goal_branch::goal_request(goal_branch::DEFAULT_WORDS);
    if gate.agent {
        call.values.budget = Some(tasks::TemplateBudget::AsAllowed { cap: Some(500) });
    }
    let goal = goal_branch::assign_goal(&mut world, 92, call);
    let branch = format!("temper/{}/g{}", goal.task, goal.task).into_bytes().into_boxed_slice();
    world.until(Until::Ready);
    (world, goal, branch)
}

#[test]
fn a_delivered_review_repair_is_reviewed_again_after_a_goal_train_advances_its_branch() {
    use temper_engine_domain_forge_change::{Delegate, State};
    let (mut world, goal, branch) = goal_world_with_gate(
        &StoryLimits {
            turn: true,
            batch: Some(4),
            landing_members: Some(4),
            slots: Some(4),
            // The closer must leave room for the review, repair and renewed review
            // on this attempt as well as the child change on the goal train.
            landing_attempts: Some(1),
            goal_question_room: Some(temper_engine_domain_world::forge_routes::GoalQuestionRoom {
                tasks: 16,
                // A delivered preparation result and its message header fit beside the goal's other results.
                inbox_bytes: 16_384,
                dependencies: None,
            }),
            inbox_messages: Some(16),
            stall: Some(Duration::from_secs(3600)),
            ..StoryLimits::default()
        },
        Gate { agent: true, ..Gate::default() },
    );
    let (first, producer) = goal_landing::producing_into_goal(&mut world, &goal, &branch, 101, b"first");
    finish_child(&mut world, &producer, b"First goal change");
    await_change(&mut world, first);
    let whole = goal_closer::start_landing(&mut world, &goal);
    let reviewer = goal_closer::producer_for(&mut world, whole);
    assert!(
        matches!(goal_landing::row(&world, whole).delegate, Some((task, Delegate::Gate { .. })) if task == reviewer.task)
    );
    reviews::finish_review(
        &mut world,
        &reviewer,
        tasks::TaskResult::Verdict {
            raised: Box::new([]),
            code: 2,
            fields: Box::new([]),
            words: b"keep both lines".as_slice().into(),
        },
    );
    for _ in 0..PAIR_TICKS {
        world.tick();
        if matches!(goal_landing::row(&world, whole).delegate, Some((_, Delegate::Repair(_)))) {
            break;
        }
    }
    let after_review = goal_landing::row(&world, whole);
    assert!(
        matches!(after_review.delegate, Some((_, Delegate::Repair(_)))),
        "review did not start a repair: {after_review:?}"
    );
    let repair = goal_closer::producer_for(&mut world, whole);
    let goal = goal_closer::wake_goal(&mut world, goal.task, 103);
    let (child, producer) = goal_landing::producing_into_goal(&mut world, &goal, &branch, 102, b"another-file");
    let delivered = world.run_push_edit(&repair, &branch, b"first", b"repaired", 1);
    finish_child(&mut world, &repair, b"Repair the review");
    finish_child(&mut world, &producer, b"Advance the goal train");
    await_change(&mut world, child);
    let head = goal_branch::branch_tip(&mut world, &branch);
    assert_ne!(head, delivered);
    let mut ended_old = None;
    for _ in 0..PAIR_TICKS {
        world.tick();
        let row = goal_landing::row(&world, whole);
        assert!(!matches!(row.change.state, State::Held { .. }), "{row:?}");
        if let Some((task, Delegate::Gate { head: reviewed, .. })) = row.delegate
            && reviewed == translate::commit(head)
            && world.assigned.iter().any(|run| run.task == task)
        {
            assert_eq!(row.change.last_head, Some(reviewed));
            assert_eq!(row.change.repairs, 1);
            assert!(row.questions.open.is_empty());
            return;
        }
        if let Some((task, Delegate::Gate { head: reviewed, .. })) = row.delegate
            && reviewed != translate::commit(head)
            && ended_old != Some(task)
            && let Some(run) = world.assigned.iter().find(|run| run.task == task).cloned()
        {
            reviews::finish_review(
                &mut world,
                &run,
                tasks::TaskResult::Verdict {
                    raised: Box::new([]),
                    code: 1,
                    fields: Box::new([]),
                    words: b"approved".as_slice().into(),
                },
            );
            ended_old = Some(task);
        }
    }
    panic!("goal train's new head must receive a fresh review: {:?}", goal_landing::row(&world, whole));
}

fn main_producer(world: &mut World, goal: &engine::Assignment, call: u64, file: &[u8]) -> (u64, engine::Assignment) {
    let assigned = world.assigned.len();
    let answer = goal_landing::mine(world, goal, call, br#"{"words":"Independent main change"}"#);
    let Some(engine::CallAnswer::Delegated(made)) = answer else {
        panic!("main change: {answer:?}; errors {:?}", world.call_errors)
    };
    let producer = reviews::next_assignment(world, assigned);
    let branch = producer.workspace.repositories[0].push.clone().expect("producer branch");
    let base = world.fake.branch(b"org/repo", b"main").expect("main");
    let commit = world.worker_commit(base, file, b"added");
    world.run_push(&producer, &branch, commit, 1);
    (made[0].task, producer)
}

#[expect(clippy::too_many_lines, reason = "the fixture keeps both trains in view across the dependency cut")]
pub(crate) fn dependency_across_trains() -> (World, u64, u64, u64) {
    use temper_engine_domain_world::starting;
    const FILES: &[(&[u8], &[u8])] = &[
        (b".temper/ways.toml", b"offer = ['goal', 'coordinate-main']\n[defaults]\nquestions = 'up'\n"),
        (
            b".temper/ways/coordinate-main.toml",
            br"headline = 'Coordinate main changes'
start = 'coordinator'
[tasks.coordinator]
executor = { agent = 'coordinator' }
delegates = { change = {} }
[tasks.change]
executor = 'change'
into = 'base'
producer = 'build'
gates = []
landing = { ci = false, up_to_date = false }
[tasks.build]
executor = { agent = 'builder' }
contract = 'change'
",
        ),
    ];
    let (mut world, goal, branch) = goal_world_with_files(
        &StoryLimits {
            turn: true,
            batch: Some(3),
            slots: Some(4),
            tasks: Some(12),
            inbox_messages: Some(16),
            ..StoryLimits::default()
        },
        Gate::default(),
        FILES,
    );
    assert_eq!(
        world.root.forge().landing_way(1),
        temper_engine_domain_forge_change::Way::Turn,
        "turn fixture home: {:?}",
        world.root.project_temper_revision(1)
    );
    world.manual_prepare_jobs();
    let mut call = starting::call(Some(b"coordinate-main"));
    call.values.budget = Some(tasks::TemplateBudget::AsAllowed { cap: Some(200) });
    let coordinator = starting::task(&mut world, 93, call, b"coordinate-main");
    let chat = starting::assigned(&mut world, coordinator);
    let (upstream, producer_upstream) = goal_landing::producing_into_goal(&mut world, &goal, &branch, 101, b"upstream");
    let (dependent, producer_dependent) = main_producer(&mut world, &chat, 102, b"dependent");
    world.send(engine::Event::Party(engine::PartyInput::Act {
        act: Box::new({
            let intent = jig_domain_people::PartyIntent::one(
                jig_domain_contract::requests::ApplicationScope::Project(1),
                jig_domain_contract::ops::Op::Amend {
                    task: dependent,
                    revision: live_task(&world, dependent).revisions.spec,
                    change: jig_domain_contract::ops::Amending::People {
                        amendment: Box::new(people::Amendment {
                            cadence: None,
                            name: None,
                            tracked: None,
                            addressed: None,
                            instructions: None,
                            spec: None,
                            wake: None,
                            dependencies: Some(Box::new([upstream])),
                            authority: None,
                            llm: None,
                            reason: b"Land the goal branch change first".as_slice().into(),
                        }),
                        release: None,
                    },
                },
            );
            jig_domain_contract::ops::Act {
                by: jig_domain_contract::ops::Actor::Party {
                    reply: ReplyTo::new(Token::new(950)),
                    sign_in: world.signed_in.expect("owner"),
                    key: [95; 16],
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
    world.until(Until::Ready);
    assert_eq!(live_task(&world, dependent).waiting_on.as_ref(), [upstream]);
    finish_child(&mut world, &producer_dependent, b"Dependent main change");
    let (other, producer_other) = main_producer(&mut world, &chat, 103, b"other");
    finish_child(&mut world, &producer_other, b"Independent main change");
    finish_child(&mut world, &producer_upstream, b"Goal change");
    for _ in 0..PAIR_TICKS {
        world.tick();
        if landing_rows(&world).len() == 2 && world.jobs.len() == 2 {
            break;
        }
    }
    assert_eq!(
        landing_rows(&world).len(),
        2,
        "change states: {:?}",
        [upstream, dependent, other].map(|task| goal_landing::row(&world, task).change.state)
    );
    assert_eq!(live_task(&world, dependent).waiting_on.as_ref(), [upstream]);
    assert_eq!(world.root.forge().landing_of(dependent), None);
    (world, upstream, dependent, other)
}

#[test]
fn drill_14_a_dependency_across_goal_and_main_trains_survives_restart() {
    let (mut world, upstream, dependent, other) = dependency_across_trains();
    let before = landing_rows(&world).iter().map(|row| row.landing.task).collect::<Vec<_>>();
    world.drain_cut();
    world.restart_same();
    let mut hello = hello_prepare(4);
    let engine::Event::Worker(engine::WorkerInput::Link { link: engine::Link::Hello { hello: worker, .. }, .. }) =
        &mut hello
    else {
        panic!("hello")
    };
    worker.bounds.message_bytes = world.env.limits.tasks.message_bytes;
    world.send(hello);
    world.automatic_prepare_jobs();
    let mut saw_upstream = false;
    for _ in 0..PAIR_TICKS {
        world.tick();
        saw_upstream |= goal_landing::ended(&world, upstream).is_some();
        if world.root.forge().landing_of(dependent).is_some() {
            assert!(saw_upstream, "dependent only forms after upstream ends");
        }
        for change in [upstream, dependent, other] {
            assert!(!matches!(task_row(&world, change).expect("change task").phase, tasks::Phase::Held { .. }));
        }
        if [upstream, dependent, other].iter().all(|change| goal_landing::ended(&world, *change).is_some()) {
            break;
        }
    }
    assert!(
        saw_upstream,
        "landings {:?}; jobs {:?}; tasks {:?}",
        landing_rows(&world),
        world.jobs,
        world
            .store
            .rows
            .values()
            .filter_map(|record| {
                if let Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(row))) = record {
                    Some((row.number, &row.phase))
                } else {
                    None
                }
            })
            .collect::<Vec<_>>()
    );
    assert!(
        [upstream, dependent, other].iter().all(|change| goal_landing::ended(&world, *change).is_some()),
        "{:?}",
        landing_rows(&world)
    );
    let rows = landing_rows(&world);
    assert_eq!(rows.len(), 3, "no duplicate landing after restart");
    assert!(before.iter().all(|task| rows.iter().any(|row| row.landing.task == *task)));
    for change in [upstream, dependent, other] {
        assert_eq!(
            rows.iter().filter(|row| row.landing.members.iter().any(|member| member.change == change)).count(),
            1
        );
    }
    assert_eq!(
        world
            .writes
            .iter()
            .filter(|write| matches!(write, api::Write::Merge { how: api::MergeHow::FastForwardOnly, .. }))
            .count(),
        3
    );
    world.close();
}

fn await_change(world: &mut World, change: u64) {
    for _ in 0..PAIR_TICKS {
        world.tick();
        assert!(
            !matches!(task_row(world, change).expect("change task").phase, tasks::Phase::Held { .. }),
            "{:?}",
            goal_landing::row(world, change)
        );
        if goal_landing::ended(world, change).is_some() {
            return;
        }
    }
    panic!("change did not land: {:?}; landings {:?}", goal_landing::row(world, change), landing_rows(world));
}

fn finish_child(world: &mut World, producer: &engine::Assignment, title: &[u8]) {
    let tasks::Contract::Change { connector, .. } = live_task(world, producer.task).contract else {
        panic!("producer contract")
    };
    goal_landing::finish_run(
        world,
        producer,
        tasks::TaskResult::Change {
            raised: Box::new([]),
            title: tasks::ChangeTitle::new(title.into()),
            connector,
            kind: 2,
            resource: forge_top::tag(forge_world::REPO.forge, forge_world::REPO.repository),
            words: b"A change for the goal.\n\nFurther detail.".as_slice().into(),
        },
    );
}

fn narrow(authority: &mut authority::Authority) {
    authority.grants = authority.grants.iter().filter(|grant| grant.kind != 15).cloned().collect();
    authority.delegation.kinds =
        authority.delegation.kinds.iter().filter(|kind| **kind != authority::Executor::Job(1)).copied().collect();
}

fn narrow_policy(policy: &mut jig_domain_core::ConfiguredPolicy) {
    narrow(&mut policy.policy.ceiling);
    policy.policy.projections = policy.policy.projections.iter().filter(|grant| grant.kind != 15).cloned().collect();
    for role in &mut policy.policy.roles {
        narrow(&mut role.authority);
    }
}

fn settings_revision(world: &World) -> u32 {
    temper_engine_domain_world::kinds::revision(&world.store.rows)
}

fn reviewed_change(world: &mut World, change: u64) {
    let mut reviewed = Vec::new();
    for _ in 0..PAIR_TICKS {
        world.tick();
        if let Some((task, temper_engine_domain_forge_change::Delegate::Gate { .. })) =
            goal_landing::row(world, change).delegate
            && !reviewed.contains(&task)
            && let Some(run) = world.assigned.iter().find(|run| run.task == task).cloned()
        {
            reviewed.push(task);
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
        if goal_landing::ended(world, change).is_some() {
            assert!(
                matches!(
                    goal_landing::row(world, change).change.state,
                    temper_engine_domain_forge_change::State::Landed { .. }
                ),
                "{:?}",
                goal_landing::row(world, change)
            );
            return;
        }
    }
    panic!("reviewed change did not end: {:?}; landings {:?}", goal_landing::row(world, change), landing_rows(world));
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one owner act and its running stock goal are checked together through both trains"
)]
fn drill_15_an_owner_widens_its_own_project_roles_for_stock_goal_trains() {
    use jig_domain_core::settings as s;
    let broad = goal_branch::stock_defaults();
    let mut defaults = goal_branch::stock_defaults();
    narrow(&mut defaults.rules.ceiling);
    narrow_policy(defaults.policies.get_mut(&1).expect("policy 1"));
    let mut own = broad.policies.get(&1).expect("policy 1").clone();
    own.permissions[0].role = 2;
    own.policy.roles.iter_mut().find(|role| role.number == 1).expect("member role").requests = authority::Requests(185);
    assert_ne!(own, *broad.policies.get(&1).expect("policy 1"));
    let mut initial = own.clone();
    narrow_policy(&mut initial);
    let mut limits = temper_engine_domain_world::forge_routes::box_limits();
    limits.documents.lines = 8;
    let mut world = World::configured_stock_turn_with(
        &defaults,
        &stock::box_model(),
        &limits,
        StoryLimits {
            project_policy: Some(initial),
            settings_owner: Some(forge_top::user_key(1, 7)),
            ..StoryLimits::default()
        },
    );
    world.adopt();
    super::goal_landing::project_plan(&mut world);
    let mut hello = hello_prepare(3);
    let engine::Event::Worker(engine::WorkerInput::Link { link: engine::Link::Hello { hello: worker, .. }, .. }) =
        &mut hello
    else {
        panic!("hello")
    };
    worker.bounds = jig_test_profile::fixtures::bounds();
    worker.bounds.turns = 800;
    worker.bounds.time = Duration::from_secs(28_800);
    let model = stock::box_model();
    worker.bounds.endpoints = Box::new([jig_domain_link::EndpointBound {
        endpoint: model.endpoint,
        window: model.window,
        output: model.output,
    }]);
    world.send(hello);
    let goal = goal_branch::assign_goal(&mut world, 92, goal_branch::stock_request());
    assert_eq!(goal.charter, 5);
    let branch = format!("temper/{}/g{}", goal.task, goal.task).into_bytes().into_boxed_slice();
    let prior = settings_revision(&world);
    assert_eq!(live_task(&world, goal.task).settings.task, prior);
    world.send(engine::Event::Party({
        let change = Box::new(s::Change {
            against: prior,
            running: s::Running::Stays,
            items: Box::new([
                s::Item { setting: s::Setting::Rules, edit: s::Edit::Set(s::Value::Rules(Box::new(broad.rules))) },
                s::Item {
                    setting: s::Setting::Policy(1),
                    edit: s::Edit::Set(s::Value::Policy(Box::new(broad.policies.get(&1).expect("policy 1").clone()))),
                },
                s::Item {
                    setting: s::Setting::ProjectPolicy { project: 1 },
                    edit: s::Edit::Set(s::Value::Policy(Box::new(own.clone()))),
                },
            ]),
        });
        engine::PartyInput::Act {
            act: Box::new(jig_domain_contract::ops::Act::one(
                jig_domain_contract::ops::Actor::Party {
                    reply: ReplyTo::new(Token::new(950)),
                    sign_in: world.signed_in.expect("owner"),
                    key: [95; 16],
                },
                jig_domain_contract::requests::ApplicationScope::Deployment,
                jig_domain_contract::ops::Op::ChangeSettings {
                    against: change.against,
                    digest: [95; 32],
                    projects: jig_domain_core::settings::application::projects(&change.items),
                },
            )),
            carrying: Some(jig_domain_core::Carrying::Settings(change)),
            models: Box::new([]),
            kinds: Box::new([]),
        }
    }));
    world.until(Until::Ready);
    assert_eq!(settings_revision(&world), prior + 1, "one owner act: {:?}", world.web_replies);
    assert_eq!(live_task(&world, goal.task).settings.task, prior, "running stays");
    assert_eq!(live_task(&world, goal.task).settings.run, Some(prior));
    let Some(Record::Core(jig_domain_core::Record::People(people::Stored::Policy { value, .. }))) =
        world.store.rows.get(&Key::Core(jig_domain_core::Key::People(people::Key::Policy(1))))
    else {
        panic!("project policy")
    };
    assert_eq!(value.permissions, own.permissions);
    assert_eq!(value.roles.iter().find(|role| role.number == 1).expect("own member").requests, 185);
    for number in 1..=2 {
        let (change, producer) = goal_landing::producing_into_goal(
            &mut world,
            &goal,
            &branch,
            100 + number,
            format!("file{number}").as_bytes(),
        );
        finish_child(&mut world, &producer, b"Stock goal change");
        reviewed_change(&mut world, change);
    }
    let whole = goal_closer::start_landing(&mut world, &goal);
    reviewed_change(&mut world, whole);
    for _ in 0..PAIR_TICKS {
        if landing_rows(&world).iter().all(|row| row.landing.phase == forge_top::LandingPhase::Landed) {
            break;
        }
        world.tick();
    }
    let rows = landing_rows(&world);
    assert_eq!(rows.len(), 3);
    assert!(rows.iter().all(|row| row.landing.members.len() == 1));
    assert_eq!(rows.iter().filter(|row| row.landing.branch == branch).count(), 2);
    assert_eq!(rows.iter().filter(|row| row.landing.branch.as_ref() == b"main").count(), 1);
    assert!(rows.iter().all(|row| row.landing.phase == forge_top::LandingPhase::Landed), "{rows:?}");
    goal_landing::finish_goal(&mut world, &goal);
    world.close();
}

fn assert_pull(world: &mut World, change: u64, commit: u64) {
    let number = goal_landing::row(world, change).pull.expect("member pull");
    let raw::Answer::Pull(pull) = world.external(1, raw::Op::Read(raw::Read::Pull { number })) else { panic!("pull") };
    assert_eq!(pull.merged, Some(commit));
    assert!(matches!(goal_landing::row(world, change).change.state,
        temper_engine_domain_forge_change::State::Landed { merge, .. } if merge == translate::commit(commit)));
}

#[test]
fn drill_12_three_squashes_into_a_goal_then_its_gated_merge_into_main() {
    let (mut world, goal, branch) = goal_world();
    let main = goal_branch::branch_tip(&mut world, b"main");
    let mut below = main;
    let mut landed = Vec::new();
    for number in 1..=3 {
        let title = format!("Goal change {number}");
        let file = format!("file{number}");
        let (change, producer) = goal_landing::start_goal_child(
            &mut world,
            &goal,
            &branch,
            100 + number,
            title.as_bytes(),
            file.as_bytes(),
            b"",
        );
        finish_child(&mut world, &producer, title.as_bytes());
        await_change(&mut world, change);
        let commit = goal_branch::branch_tip(&mut world, &branch);
        let object = world.fake.object(commit).expect("squash commit");
        assert_eq!(object.parent, Some(below));
        assert_eq!(object.merge_parent, None);
        let row = goal_landing::row(&world, change);
        let expected = format!(
            "{title}\n\nA change for the goal.\n\nChange: {change}\nPull-request: {}\nHead: {}\nGoal: {}",
            row.pull.expect("pull"),
            String::from_utf8_lossy(&engine::commit_text(&row.change.last_head.expect("delivered head"))),
            goal.task
        );
        assert_eq!(object.message.as_ref(), expected.as_bytes());
        assert_pull(&mut world, change, commit);
        assert_eq!(goal_branch::branch_tip(&mut world, b"main"), main);
        let rows = landing_rows(&world);
        let landing = rows.iter().find(|row| row.landing.members[0].change == change).expect("goal landing");
        assert_eq!(landing.landing.members.len(), 1);
        assert!(landing.landing.members[0].gates.is_empty());
        assert_eq!(landing.landing.members[0].combined, Some(engine::Combine::Squash));
        landed.push(landing.landing.task);
        below = commit;
    }
    assert_eq!(landed.len(), 3);
    assert!(!world.writes.iter().any(|write| matches!(write, api::Write::Dispatch { .. })));
    let whole = goal_closer::start_landing(&mut world, &goal);
    let goal = goal_closer::wake_goal(&mut world, goal.task, 110);
    await_change(&mut world, whole);
    let main = goal_branch::branch_tip(&mut world, b"main");
    assert_eq!(world.fake.object(main).expect("main merge").merge_parent, Some(below));
    assert_pull(&mut world, whole, main);
    assert_eq!(landing_rows(&world).len(), 4);
    assert_eq!(world.writes.iter().filter(|write| matches!(write, api::Write::Dispatch { .. })).count(), 1);
    goal_landing::assert_goal_holds(&world, goal.task, &branch);
    world.close();
}

#[test]
fn a_goal_train_moving_the_head_ends_an_unstarted_landing_repair_and_lands_afresh() {
    use temper_engine_domain_forge_change::{Delegate, Repair, State};
    let (mut world, goal, branch) = goal_world_with(&StoryLimits {
        turn: true,
        batch: Some(4),
        landing_members: Some(4),
        slots: Some(3),
        tasks: Some(12),
        inbox_messages: Some(16),
        dispatch_tests: Some(b"failures"),
        ..StoryLimits::default()
    });
    world.pace_forge_resume_on_tick();
    let (first, producer) = goal_landing::producing_into_goal(&mut world, &goal, &branch, 101, b"failures");
    finish_child(&mut world, &producer, b"Break the landing gate");
    await_change(&mut world, first);
    let old = goal_branch::branch_tip(&mut world, &branch);
    world.interrupt_repair_briefs = true;
    let whole = goal_closer::start_landing(&mut world, &goal);
    for _ in 0..PAIR_TICKS {
        world.tick();
        if matches!(goal_landing::row(&world, whole).delegate, Some((_, Delegate::Repair(Repair::LandingAt { .. })))) {
            break;
        }
    }
    let row = goal_landing::row(&world, whole);
    let (repair, Delegate::Repair(Repair::LandingAt { candidate: failed, .. })) =
        row.delegate.clone().unwrap_or_else(|| {
            panic!("landing repair: {row:?}; landings {:?}; jobs {:?}", landing_rows(&world), world.jobs)
        })
    else {
        panic!("landing repair: {row:?}")
    };
    let old_landing = landing_rows(&world)
        .into_iter()
        .find(|row| row.landing.members.iter().any(|member| member.change == whole))
        .expect("failed main landing")
        .landing
        .task;
    assert_eq!(row.change.last_head, Some(translate::commit(old)));
    assert_eq!(live_task(&world, repair).attempt, 0, "repair has not started");
    assert!(!world.assigned.iter().any(|run| run.task == repair));
    let goal = goal_closer::wake_goal(&mut world, goal.task, 103);
    let (child, producer) = goal_landing::producing_into_goal(&mut world, &goal, &branch, 102, b"failures");
    let child_branch = goal_landing::row(&world, child).branch.clone();
    world.run_push_edit(&producer, &child_branch, b"failures", b"", 1);
    finish_child(&mut world, &producer, b"Repair the gate through the goal train");
    await_change(&mut world, child);
    let head = goal_branch::branch_tip(&mut world, &branch);
    world.interrupt_repair_briefs = false;
    assert_ne!(head, old);
    for _ in 0..PAIR_TICKS {
        world.tick();
        assert!(!matches!(goal_landing::row(&world, whole).change.state, State::Held { .. }));
        if goal_landing::ended(&world, repair).is_some() {
            break;
        }
    }
    let ended = goal_landing::ended(&world, repair).expect("moved head ends the idle repair");
    let expected = format!(
        "the change's head moved to {}",
        String::from_utf8_lossy(&engine::commit_text(&translate::commit(head)))
    );
    assert!(
        matches!(&ended.phase, tasks::Phase::Ended(tasks::Ending::Cancelled { reason, .. }) if reason.as_ref() == expected.as_bytes()),
        "{:?}",
        ended.phase
    );
    assert!(!world.assigned.iter().any(|run| run.task == repair), "cancelled without starting a run");
    await_change(&mut world, whole);
    for _ in 0..PAIR_TICKS {
        world.tick();
        if landing_rows(&world).iter().any(|row| {
            row.landing.task != old_landing
                && row.landing.members.iter().any(|member| member.change == whole)
                && row.landing.phase == forge_top::LandingPhase::Landed
        }) {
            break;
        }
    }
    let row = goal_landing::row(&world, whole);
    assert_eq!(row.change.last_head, Some(translate::commit(head)));
    assert_eq!(row.drift, None);
    assert_eq!(row.change.repairs, 1);
    let fresh = landing_rows(&world)
        .into_iter()
        .find(|row| row.landing.task != old_landing && row.landing.members.iter().any(|member| member.change == whole))
        .expect("reformed main landing");
    assert_eq!(fresh.landing.phase, forge_top::LandingPhase::Landed);
    let candidate = fresh.landing.members[0].candidate.expect("fresh candidate");
    assert_ne!(candidate, failed);
    assert_eq!(fresh.landing.members[0].head, Some(translate::commit(head)));
    assert!(world.writes.iter().any(
        |write| matches!(write, api::Write::Dispatch { branch, .. } if *branch == fresh.landing.members[0].branch)
    ));
    let main = goal_branch::branch_tip(&mut world, b"main");
    assert_eq!(world.fake.object(main).expect("main merge").merge_parent, Some(head));
    super::super::goal_closes::acknowledge_goal_close(&mut world, goal.task);
    goal_landing::wait_finished_goal(&mut world, goal.task);
    world.close();
}
