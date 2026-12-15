//! Copied project ceilings on shipped capacities (domain/landing.md, 4.2, and domain/landing-prepare.md, 1.1, and domain/landing-proof.md, 2.3, and domain/landing.md, 13 and 16
//! ; domain/landing-search.md, 3–5).
use super::*;
use jig_domain_contract::{
    ops::{Amending, Batch, Op},
    requests::ApplicationScope,
};
use jig_domain_core::settings as s;
use jig_domain_core::test_access;
use temper_engine_domain_forge::change_way::way_gate_number;
use temper_engine_domain_forge_change as change;
use temper_engine_domain_world::{forge_routes::box_limits, starting};

// Four dispatched proofs include the shipped client's fallback polling intervals.
const STEPS: u32 = 6000;
const ROOT_ENTRIES: u32 = 20;
const CUE: &[u8] = b"gate-state";

#[derive(Clone, Copy)]
enum Policy {
    StockCopy,
    WithoutDeleteBranch,
}

fn copied_authority(value: &mut authority::Authority, policy: Policy, brought: &[authority::Executor]) {
    value.delegation.kinds = value
        .delegation
        .kinds
        .iter()
        .copied()
        .filter(|kind| {
            brought.contains(kind)
                || match kind {
                    authority::Executor::Charter(number) => [2, 4, 5, 9, 11, 13, 14, 15, 16, 17].contains(number),
                    authority::Executor::Procedure(number) => [2, 3, 4, 6].contains(number),
                    authority::Executor::Job(number) => [3, 4].contains(number),
                    authority::Executor::Role(number) => [0, 1, 2].contains(number),
                }
        })
        .collect();
    value.grants = value.grants.iter().filter(|grant| copied_grant(grant, policy)).cloned().collect();
}

fn copied_grant(grant: &authority::Grant, policy: Policy) -> bool {
    [1, 2, 3, 4, 6, 7, 8, 9, 10, 11, 12, 13, 15, 16, 17].contains(&grant.kind)
        && (matches!(policy, Policy::StockCopy) || grant.kind != 15)
}

fn copied_policy(defaults: &s::Defaults, policy: Policy) -> jig_domain_core::ConfiguredPolicy {
    let mut copy = defaults.policies.get(&1).expect("stock policy").clone();
    // Model a project whose policy already holds the running release's delegation.
    copied_authority(&mut copy.policy.ceiling, policy, &defaults.brought);
    copy.policy.projections =
        copy.policy.projections.iter().filter(|grant| copied_grant(grant, policy)).cloned().collect();
    for role in &mut copy.policy.roles {
        copied_authority(&mut role.authority, policy, &defaults.brought);
    }
    copy
}

fn repository(world: &mut World) {
    let mut tree = landing_home_tree(world);
    tree.push(raw::File { path: CUE.into(), content: b"green".as_slice().into() });
    let fillers = ROOT_ENTRIES
        .checked_sub(u32::try_from(tree.len()).expect("fixture file count"))
        .expect("room for method files");
    for entry in 1..=fillers {
        tree.push(raw::File {
            path: format!("file{entry}").into_bytes().into_boxed_slice(),
            content: b"base".as_slice().into(),
        });
    }
    world.fake = fake::Domain::new(&world.fake_env.limits, 71);
    fake::repository(
        &mut world.fake,
        &world.fake_env.limits,
        raw::Setup {
            id: 2,
            name: b"org/repo".as_slice().into(),
            default: b"main".as_slice().into(),
            tree: tree.into_boxed_slice(),
            labels: Box::new([]),
            checks: raw::Checks {
                sequence: None,
                head_pace: Box::new([]),
                contexts: Box::new([]),
                cues: Box::new([]),
                latency_min: Duration::ZERO,
                latency_max: Duration::ZERO,
                silent: 0,
                passes: 1000,
                reruns: 0,
                cue: None,
            },
            workflows: Box::new([raw::Workflow {
                file: b"gate.yml".as_slice().into(),
                jobs: Box::new([b"test".as_slice().into()]),
                requirements: Box::new([]),
                fails: Box::new([]),
                flaky: Box::new([]),
                report: None,
                select: None,
                latency_min: Duration::from_secs(1),
                latency_max: Duration::from_secs(1),
                silent: 0,
                passes: 1000,
                cue: Some(raw::Cue::File { path: CUE.into(), green: b"green".as_slice().into() }),
            }]),
            protection: None,
            hooked: false,
        },
    );
    for (user, permission) in [(1, raw::Permission::Admin), (2, raw::Permission::Write), (7, raw::Permission::Read)] {
        fake::grant(&mut world.fake, b"org/repo", user, permission);
    }
    fake::manual_merges(
        &mut world.fake,
        b"org/repo",
        raw::ManualMerges { allow_manual_merge: true, autodetect_manual_merge: true },
    );
    let main = world.fake.branch(b"org/repo", b"main").expect("main");
    assert_eq!(world.fake.object(main).expect("root").tree.len(), ROOT_ENTRIES);
}

fn setup(policy: Policy, batch: u16) -> World {
    let defaults = goal_branch::stock_defaults();
    let mut copy = copied_policy(&defaults, policy);
    let mut limits = box_limits();
    if batch > 2 {
        limits.forge.landing_members = u32::from(batch);
        limits.forge.resources_per_task = u32::from(batch) + 1;
    }
    let mut world = World::configured_stock_turn_with(
        &defaults,
        &stock::box_model(),
        &limits,
        StoryLimits {
            batch: Some(batch),
            project_policy: Some(copy.clone()),
            settings_owner: Some(forge_top::user_key(1, 7)),
            forge_body_bytes: Some(limits.forge.client.op_bytes),
            // Live member CI and candidate proofs occupy separate forge status slots.
            forge_statuses: Some(2 * u32::from(batch) + 2),
            ..StoryLimits::default()
        },
    );
    world.fake_env.limits.limits.files = ROOT_ENTRIES;
    repository(&mut world);
    world.adopt();
    assert_eq!(
        world.root.forge().landing_way(1),
        change::Way::Turn,
        "home {:?}, limits: ({}, {}, {}, {}, {}, {})",
        world.root.project_temper_revision(1),
        world.env.limits.forge.landings,
        world.env.limits.forge.landing_members,
        world.env.limits.forge.holds,
        world.env.limits.authority.writes,
        world.env.limits.forge.resources_per_task,
        world.env.limits.tasks.holdings
    );
    let before = temper_engine_domain_world::kinds::revision(&world.store.rows);
    let mut kinds = copy.policy.ceiling.delegation.kinds.into_vec();
    kinds.push(authority::Executor::Job(1));
    copy.policy.ceiling.delegation.kinds = kinds.into_boxed_slice();
    world.send(engine::Event::Party({
        let change = Box::new(s::Change {
            against: before,
            running: s::Running::Stays,
            items: Box::new([s::Item {
                setting: s::Setting::ProjectPolicy { project: 1 },
                edit: s::Edit::Set(s::Value::Policy(Box::new(copy.clone()))),
            }]),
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
    assert_eq!(
        temper_engine_domain_world::kinds::revision(&world.store.rows),
        before + 1,
        "owner revision: {:?}",
        world.web_replies
    );
    let Some(Record::Core(jig_domain_core::Record::People(people::Stored::Policy { value, .. }))) =
        world.store.rows.get(&Key::Core(jig_domain_core::Key::People(people::Key::Policy(1))))
    else {
        panic!("copied project policy")
    };
    assert_eq!(value.ceiling.delegation.kinds.len(), copy.policy.ceiling.delegation.kinds.len());
    assert_eq!(value.ceiling.grants.len(), copy.policy.ceiling.grants.len());
    let mut hello = hello_prepare(4);
    let engine::Event::Worker(engine::WorkerInput::Link { link: engine::Link::Hello { hello: worker, .. }, .. }) =
        &mut hello
    else {
        panic!("worker hello")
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
    world
}

fn start_change(world: &mut World, key: u8) -> (u64, engine::Assignment) {
    let mut request = starting::call(Some(b"change"));
    request.words = b"Small fix".as_slice().into();
    request.repository =
        Some(forge_top::DraftRepository { owner: b"org".as_slice().into(), name: b"repo".as_slice().into() });
    // Fund the implementer and any review or repair from the person's pool.
    request.values.budget = Some(tasks::TemplateBudget::AsAllowed { cap: None });
    let change = starting::task(world, key, request, b"change");
    for _ in 0..STEPS {
        world.tick();
        if let Some(run) = world
            .assigned
            .iter()
            .find(|run| task_row(world, run.task).is_some_and(|row| row.requester == tasks::Party::Task(change)))
        {
            return (change, run.clone());
        }
    }
    panic!("producer assigned for {change}: {:?}", task_row(world, change));
}

fn push(world: &mut World, producer: &engine::Assignment, file: &[u8], content: &[u8]) -> api::Commit {
    let branch = producer.workspace.repositories[0].push.as_ref().expect("push branch").clone();
    let main = world.fake.branch(b"org/repo", b"main").expect("main");
    let parent = world.fake.branch(b"org/repo", &branch).unwrap_or(main);
    let commit = world.worker_commit(parent, file, content);
    world.run_push(producer, &branch, commit, 1);
    translate::commit(commit)
}

fn finish(world: &mut World, producer: &engine::Assignment) {
    let tasks::Party::Task(change) = live_task(world, producer.task).requester else { panic!("change's producer") };
    let row = goal_landing::row(world, change);
    let head = world.fake.branch(b"org/repo", &row.branch).expect("admitted head");
    // The branch CI passes. Only the dispatched proof on a landing candidate tests CUE.
    goal_landing::pass_landing_ci(world, &row, translate::commit(head));
    goal_landing::finish_run(
        world,
        producer,
        tasks::TaskResult::Change {
            raised: Box::new([]),
            title: tasks::ChangeTitle::new(b"Small fix".as_slice().into()),
            connector: 1,
            kind: 2,
            resource: forge_top::tag(forge_world::REPO.forge, forge_world::REPO.repository),
            words: b"pushed".as_slice().into(),
        },
    );
}

fn approve(world: &mut World, changes: &[u64]) {
    for number in changes {
        if let Some((task, change::Delegate::Gate { .. })) = goal_landing::row(world, *number).delegate
            && test_access::core(world.root.test_engine())
                .tasks
                .task(task)
                .is_some_and(|task| !matches!(task.phase, tasks::Phase::Ended(_)))
            && let Some(run) = world.assigned.iter().find(|run| run.task == task).cloned()
        {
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
}

pub(super) fn reviewed(world: &World, number: u64) -> bool {
    let row = goal_landing::row(world, number);
    row.delegate.is_none()
        && row
            .verdicts
            .iter()
            .any(|verdict| verdict.status == change::Status::Passed && Some(verdict.head) == row.change.last_head)
}

fn floor_and_named_reviewed(world: &World, number: u64) -> bool {
    let row = world.store.change_hot(number).expect("durable change");
    row.delegate.is_none()
        && [1, way_gate_number(0)].into_iter().all(|gate| {
            row.verdicts.iter().any(|verdict| {
                verdict.number == gate
                    && verdict.status == change::Status::Passed
                    && Some(verdict.head) == row.change.last_head
                    && verdict.revision == row.spec_revision
            })
        })
}

fn no_hold_record(world: &World, record: &Record) {
    if let Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(task) | tasks::Stored::Ended(task))) = record
    {
        assert!(
            !matches!(task.phase, tasks::Phase::Held { .. }),
            "task {}: {:?}; last write: {:?}",
            task.number,
            task.phase,
            world.writes.last()
        );
    }
}

fn no_hold(world: &World) {
    for record in world.store.rows.values() {
        no_hold_record(world, record);
    }
}

#[derive(Default)]
struct LandingChecks {
    checked: bool,
    writes: usize,
}

impl LandingChecks {
    fn check(&mut self, world: &World) {
        if self.checked {
            for key in &world.changed_tasks {
                if let Some(record) = world.store.rows.get(key) {
                    no_hold_record(world, record);
                }
            }
        } else {
            no_hold(world);
            self.checked = true;
        }
        assert!(
            !world
                .writes
                .iter()
                .skip(self.writes)
                .any(|write| matches!(write, api::Write::Merge { how, .. } if *how != api::MergeHow::FastForwardOnly)),
            "the turn only fast-forwards"
        );
        self.writes = world.writes.len();
    }
}

fn await_landing_end(world: &mut World, changes: &[u64], landing: Option<u64>) -> u64 {
    let mut checks = LandingChecks::default();
    for _ in 0..STEPS {
        world.tick();
        checks.check(world);
        approve(world, changes);
        if let Some(row) =
            landing_rows(world).into_iter().find(|row| landing.is_none_or(|task| row.landing.task == task))
            && ended(world, row.landing.task)
        {
            return row.landing.task;
        }
    }
    panic!(
        "landing did not end: {:?}; changes: {:?}",
        landing_rows(world),
        changes.iter().map(|change| goal_landing::row(world, *change)).collect::<Vec<_>>()
    );
}

fn dispatches(world: &World) -> Vec<(&[u8], &[api::Input])> {
    world
        .writes
        .iter()
        .filter_map(|write| match write {
            api::Write::Dispatch { branch, inputs, .. } => Some((branch.as_ref(), inputs.as_ref())),
            _ => None,
        })
        .collect()
}

fn merged_pull(world: &mut World, number: u64) {
    let row = goal_landing::row(world, number);
    let change::State::Landed { merge, .. } = row.change.state else { panic!("change landed: {:?}", row.change.state) };
    let raw::Answer::Pull(pull) =
        world.external(1, raw::Op::Read(raw::Read::Pull { number: row.pull.expect("member pull") }))
    else {
        panic!("pull")
    };
    assert_eq!(pull.merged.map(translate::commit), Some(merge));
}

#[test]
fn a_deployment_sized_repository_root_lands_by_turn() {
    let mut world = setup(Policy::StockCopy, 1);
    let (change, producer) = start_change(&mut world, 100);
    push(&mut world, &producer, b"file1", b"fixed");
    finish(&mut world, &producer);
    let landing = await_landing_end(&mut world, &[change], None);
    let row = landing_rows(&world).into_iter().find(|row| row.landing.task == landing).expect("landing");
    assert_eq!(row.landing.phase, forge_top::LandingPhase::Landed);
    assert_eq!(row.landing.preparation, 1);
    assert_eq!(dispatches(&world).len(), 1);
    assert_eq!(
        world
            .writes
            .iter()
            .filter(|write| matches!(write, api::Write::Merge { how: api::MergeHow::FastForwardOnly, .. }))
            .count(),
        1
    );
    let prepares = world
        .store
        .rows
        .values()
        .filter(|record| {
            matches!(record,
        Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Ended(task)))
        if task.requester == tasks::Party::Task(landing) && task.executor() == tasks::Executor::Job { kind: 1 })
        })
        .count();
    assert_eq!(prepares, 1);
    merged_pull(&mut world, change);
}

#[test]
fn a_copied_projects_red_member_repairs_and_lands_later() {
    let mut world = setup(Policy::WithoutDeleteBranch, 1);
    let base = world.fake.branch(b"org/repo", b"main");
    let (change, producer) = start_change(&mut world, 100);
    let red_head = push(&mut world, &producer, CUE, b"red");
    finish(&mut world, &producer);
    let first = await_landing_end(&mut world, &[change], None);
    let row = landing_rows(&world).into_iter().find(|row| row.landing.task == first).expect("first landing");
    assert!(matches!(row.landing.members[0].left, Some(forge_top::LandingLeave::Failed { .. })));
    assert!(row.landing.members.iter().all(|member| member.landed.is_none()));
    assert_eq!(row.landing.phase, forge_top::LandingPhase::Landed);
    assert_eq!(world.fake.branch(b"org/repo", b"main"), base);
    let task = task_row(&world, first).expect("ended landing");
    assert!(!task.authority.grants.iter().any(|grant| grant.kind == 15));
    for member in &row.landing.members {
        assert_eq!(world.fake.branch(b"org/repo", &member.branch), None);
    }
    assert_eq!(task.holdings.len(), 1, "the landing's branch was held");
    for holding in &task.holdings {
        let tasks::Holding::Write { resource, .. } = holding else { panic!("branch holding") };
        assert_eq!(test_access::core(world.root.test_engine()).tasks.holder(resource), None);
    }
    assert!(matches!(goal_landing::row(&world, change).change.state, change::State::Repairing { .. }));
    let first_key = dispatches(&world)[0]
        .1
        .iter()
        .find(|input| input.name.as_ref() == b"temper_key")
        .expect("first key")
        .value
        .clone();
    let repair = (0..STEPS)
        .find_map(|_| {
            world.tick();
            no_hold(&world);
            let (task, change::Delegate::Repair(_)) = goal_landing::row(&world, change).delegate? else { return None };
            world.assigned.iter().find(|run| run.task == task).cloned()
        })
        .expect("repair assigned");
    let repaired = push(&mut world, &repair, CUE, b"green repaired");
    assert_ne!(repaired, red_head);
    finish(&mut world, &repair);
    // Only the successor round's opening answer is delayed, after its member review.
    let successor = (0..STEPS)
        .find_map(|_| {
            world.tick();
            no_hold(&world);
            approve(&mut world, &[change]);
            landing_rows(&world).iter().find(|row| row.landing.task != first).map(|row| row.landing.task)
        })
        .expect("successor formed");
    world.hold_write_answers = Some(HoldWrite::All);
    for _ in 0..STEPS {
        world.tick();
        no_hold(&world);
        if !world.held_write_answers.is_empty() {
            break;
        }
    }
    assert_eq!(world.held_write_answers.len(), 1, "one opening answer held");
    let branch = &landing_rows(&world)
        .into_iter()
        .find(|row| row.landing.task == successor)
        .expect("successor")
        .landing
        .round
        .branch;
    assert!(
        matches!(world.writes.last(), Some(api::Write::OpenPull { head, .. }) if head == branch),
        "successor opening answer: {:?}",
        world.writes.last()
    );
    world.release_write_answers();
    assert_eq!(await_landing_end(&mut world, &[change], Some(successor)), successor);
    assert_eq!(dispatches(&world).len(), 2);
    let second_key = &dispatches(&world)[1]
        .1
        .iter()
        .find(|input| input.name.as_ref() == b"temper_key")
        .expect("successor key")
        .value;
    assert_ne!(&first_key, second_key);
    let row = landing_rows(&world).into_iter().find(|row| row.landing.task == successor).expect("successor");
    assert_eq!(row.landing.members[0].head, Some(repaired));
    assert!(row.landing.members[0].landed.is_some());
    assert_eq!(
        world
            .writes
            .iter()
            .filter(|write| matches!(write, api::Write::OpenPull { head, .. } if *head == row.landing.round.branch))
            .count(),
        1,
        "held opening is found once"
    );
    merged_pull(&mut world, change);
}

fn readiness_latch(world: &mut World) -> u64 {
    let mut ask = world.chat(1, b"Ready together");
    let Some(Op::Create { batch: Batch::People(batch) }) = ask.ops.get_mut(0) else { unreachable!("task creation") };
    let member = &mut batch[0];
    member.executor = people::TaskExecutor::Person(people::PersonAddress::Person(1));
    member.contract = people::Contract::Report { words: tasks::REPORT_FLOOR };
    member.flags = people::Flags::PLAIN;
    member.authority.delegation = people::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 };
    member.budget = people::Budget::AsAllowed { cap: Some(100) };
    let outcome = milestones::ask(world, 110, ask);
    let people::Outcome::Created { first, .. } = outcome else { panic!("readiness latch: {outcome:?}") };
    first
}

fn wait_on(world: &mut World, task: u64, latch: u64, key: u8) {
    let revision = live_task(world, task).revisions.spec;
    let outcome = milestones::ask(
        world,
        key,
        people::PartyIntent::one(
            ApplicationScope::Project(1),
            Op::Amend {
                task,
                revision,
                change: Amending::People {
                    amendment: Box::new(people::Amendment {
                        cadence: None,
                        name: None,
                        tracked: None,
                        addressed: None,
                        instructions: None,
                        spec: None,
                        wake: None,
                        dependencies: Some(Box::new([latch])),
                        authority: None,
                        llm: None,
                        reason: b"Ready together".as_slice().into(),
                    }),
                    release: None,
                },
            },
        ),
    );
    assert!(matches!(outcome, people::Outcome::Amended { .. }), "dependency: {outcome:?}");
    assert_eq!(live_task(world, task).waiting_on.as_ref(), [latch]);
}

fn release_latch(world: &mut World, task: u64) {
    let revision = live_task(world, task).revisions.person;
    let outcome = milestones::ask(
        world,
        125,
        people::PartyIntent::one(
            ApplicationScope::Project(1),
            Op::AnswerPerson {
                task,
                revision,
                result: people::PersonResult::Report { words: b"Ready together".as_slice().into() },
            },
        ),
    );
    assert_eq!(outcome, people::Outcome::PersonAnswered { task });
}

#[test]
fn a_batch_of_four_narrows_its_breaking_member_with_deployment_limits() {
    let mut world = setup(Policy::StockCopy, 4);
    // One dependency keeps every reviewed change out of the forming decision.
    let latch = readiness_latch(&mut world);
    let mut changes = Vec::new();
    for number in 1..=4 {
        let (change, producer) = start_change(&mut world, 100 + number);
        push(&mut world, &producer, format!("file{number}").as_bytes(), b"fixed");
        if number == 2 {
            push(&mut world, &producer, CUE, b"red");
        }
        changes.push(change);
        wait_on(&mut world, change, latch, 120 + number);
        finish(&mut world, &producer);
        for _ in 0..STEPS {
            world.tick();
            no_hold(&world);
            approve(&mut world, &changes);
            if floor_and_named_reviewed(&world, change) {
                break;
            }
        }
    }
    assert!(landing_rows(&world).is_empty(), "no member forms alone");
    for number in &changes {
        assert!(
            floor_and_named_reviewed(&world, *number),
            "both reviews ended before readiness is released for T{number}: {:?}",
            world.store.change_hot(*number)
        );
    }
    // Queue priority, not the concurrent readiness gathers' finish order, puts the red member second
    // (domain/forge/queues.md, 1).
    for (index, change) in changes.iter().enumerate() {
        world.send(engine::Event::Forge(Box::new(forge_top::Event::Priority {
            task: *change,
            priority: i32::try_from(index).expect("four changes"),
        })));
    }
    let before_release = world.assigned.len();
    release_latch(&mut world, latch);
    let landing = await_landing_end(&mut world, &changes, None);
    for run in &world.assigned[before_release..] {
        let task = task_row(&world, run.task).expect("assigned task");
        assert!(!matches!(task.contract, tasks::Contract::Verdict { .. }), "no review in the turn: T{}", run.task);
    }
    let rows = landing_rows(&world);
    assert_eq!(rows.len(), 1);
    let row = rows[0];
    assert_eq!(row.landing.task, landing);
    assert_eq!(row.landing.members.len(), changes.len());
    assert!(row.landing.members.iter().all(|member| changes.contains(&member.change)));
    assert_eq!(row.landing.members[1].change, changes[1], "the second member is red");
    assert_eq!(row.landing.preparation, 2);
    assert!(matches!(row.landing.members[1].left, Some(forge_top::LandingLeave::Blamed { .. })));
    assert!(row.landing.members[1].landed.is_none());
    assert!(matches!(goal_landing::row(&world, changes[1]).change.state, change::State::Repairing { .. }));
    let dispatches = dispatches(&world);
    assert_eq!(dispatches.len(), 4);
    assert_eq!(
        dispatches.iter().map(|(branch, _)| *branch).collect::<Vec<_>>(),
        [
            row.landing.members[3].branch.as_ref(),
            row.landing.members[1].branch.as_ref(),
            row.landing.members[0].branch.as_ref(),
            row.landing.members[3].branch.as_ref()
        ],
        "top, probe 2 red, probe 1 green, restacked top"
    );
    assert_eq!(row.landing.members[2].base, row.landing.members[0].landed);
    assert_eq!(row.landing.members[3].base, row.landing.members[0].landed);
    assert_eq!(row.landing.members[0].round, Some(1));
    assert_eq!(row.landing.members[2].round, Some(2));
    assert_eq!(row.landing.members[3].round, Some(2));
    let third = row.landing.members[2].landed.expect("third landed");
    let fourth = row.landing.members[3].landed.expect("fourth landed");
    assert_eq!(
        world
            .fake
            .object(fake::commit_count(&fourth).expect("fourth commit"))
            .expect("restacked top")
            .parent
            .map(translate::commit),
        Some(third)
    );
    let merges: Vec<_> = world
        .writes
        .iter()
        .filter_map(|write| match write {
            api::Write::Merge { head, how: api::MergeHow::FastForwardOnly, .. } => Some(*head),
            _ => None,
        })
        .collect();
    assert_eq!(
        merges,
        [row.landing.members[0].landed.expect("round 1"), row.landing.members[3].landed.expect("round 2")]
    );
    for number in [changes[0], changes[2], changes[3]] {
        merged_pull(&mut world, number);
    }
}
