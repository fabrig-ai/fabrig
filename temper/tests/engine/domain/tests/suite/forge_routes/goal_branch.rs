//! A goal holds its own branch through the root, core and independent forge
//! (temper/docs/design/domain/forge/README.md, 2, and temper/docs/design/domain/forge/branches.md, 1;
//! jig/docs/design/domain/tasks/holds.md, 1–3).
use super::*;
use jig_domain_link::EndpointBound;
use temper_engine_domain_world::starting;
pub(crate) use temper_engine_domain_world::starting::stock_defaults;

#[path = "goal_branch/room.rs"]
mod room;

pub(crate) use room::passed_making;

const FORGE_CONNECTOR: u16 = 0;
const GOAL_REQUEST: u8 = 92;
const CHAT_REQUEST: u8 = 93;
const CHANGE_CALL: u64 = 94;
const STEPS: u32 = 1000; // The change world's bound for a full landing.
const FIRST_RUN: usize = 0;
const PRODUCER_RUN: usize = 1;
const ONE_MERGE: u32 = 1;
const GOAL_BUDGET: u64 = 300; // Leaves 200 of the owner's 500 units for an outside chat.
// The stock coordinator's 11K allowance at the fixture's Sol prices (K = 10,312).
const STOCK_GOAL_BUDGET: u64 = 148_632;

pub(super) const GOAL_PLAN_LINE: &str = "The goal's plan is .goal/ on the goal branch: Markdown files at its top level, \
                                        delivered as design, left out of what lands and kept on the goal's record.";

pub(super) fn stock_request() -> engine::StartWork {
    let mut call = starting::call(Some(b"goal"));
    call.words = b"TEXT".as_slice().into();
    call.values.budget = Some(tasks::TemplateBudget::Amount(STOCK_GOAL_BUDGET));
    // 2026-11-04T13:00Z, the reference walk's deadline.
    call.values.deadline = Some(engine::ways::WorkDeadline::At(skein_lib::Wall::from_nanos(1_793_797_200_000_000_000)));
    call
}

pub(super) fn stock_goal_world() -> (World, engine::StartWork) {
    stock_goal_world_at(starting::adopted)
}

pub(super) fn stock_goal_world_at(adopt: fn(World) -> World) -> (World, engine::StartWork) {
    stock_goal_world_with_inbox(None, adopt)
}

fn stock_goal_world_with_inbox(inbox: Option<u32>, adopt: fn(World) -> World) -> (World, engine::StartWork) {
    let defaults = stock_defaults();
    let mut limits = temper_engine_domain_world::forge_routes::box_limits();
    limits.documents.lines = 8;
    limits.forge.change_policy.questions = 1;
    if let Some(inbox) = inbox {
        limits.tasks.inbox_messages = inbox;
        limits.tasks.run_inbox = inbox;
        limits.people.inbox_entries = inbox;
    }
    let world = World::configured_stock_limits_with(
        &defaults,
        &stock::box_model(),
        &limits,
        StoryLimits { settings_owner: Some(forge_top::user_key(1, 7)), ..StoryLimits::default() },
    );
    let mut world = adopt(world);
    let mut event = protocol::hello_slots(Token::new(7), 3, Box::new([]));
    let engine::Event::Worker(engine::WorkerInput::Link { link: engine::Link::Hello { hello, .. }, .. }) = &mut event
    else {
        panic!("worker hello")
    };
    hello.bounds = jig_test_profile::fixtures::bounds();
    hello.bounds.turns = 800;
    hello.bounds.time = Duration::from_secs(28_800);
    let model = stock::box_model();
    hello.bounds.endpoints =
        Box::new([EndpointBound { endpoint: model.endpoint, window: model.window, output: model.output }]);
    world.send(event);
    (world, stock_request())
}

/// Start the stock goal way with its held branch.
pub(super) fn running_stock_goal() -> (World, engine::Assignment, Box<[u8]>) {
    running_stock_goal_after(|_| {})
}

pub(super) fn running_stock_goal_after(before: fn(&mut World)) -> (World, engine::Assignment, Box<[u8]>) {
    let (mut world, request) = stock_goal_world();
    before(&mut world);
    run_stock_goal(world, request)
}

pub(super) fn running_stock_goal_with_inbox(room: u32) -> (World, engine::Assignment, Box<[u8]>) {
    let (world, request) = stock_goal_world_with_inbox(Some(room), starting::adopted);
    run_stock_goal(world, request)
}

fn run_stock_goal(mut world: World, request: engine::StartWork) -> (World, engine::Assignment, Box<[u8]>) {
    let goal = assign_goal(&mut world, GOAL_REQUEST, request);
    let branch = goal_branch(goal.task);
    (world, goal, branch)
}

/// Shape a procedure fixture along the goal's change edge while retaining
/// the request parameters the procedure story is meant to exercise.
pub(super) fn change_recipe(world: &World, goal: u64, delegate: &mut engine::Delegate) {
    let core = jig_domain_core::test_access::core(world.root.test_engine());
    let recipe = core.work(goal).expect("goal recipes").named(b"change").expect("goal's change recipe");
    delegate.recipe = Some(recipe.name.clone());
    delegate.contract = recipe.template.contract.clone();
    delegate.flags = recipe.template.flags;
    delegate.label = recipe.template.label;
    delegate.tracked = recipe.template.tracked;
    delegate.wake = recipe.template.wake;
}

pub(super) fn goal_branch(goal: u64) -> Box<[u8]> {
    format!("temper/{goal}/g{goal}").into_bytes().into_boxed_slice()
}

pub(crate) fn assign_goal(world: &mut World, key: u8, call: engine::StartWork) -> engine::Assignment {
    let task = start_goal(world, key, call);
    for _ in 0..STEPS {
        if let Some(run) = world.assigned.iter().find(|run| run.task == task) {
            return run.clone();
        }
        world.tick();
    }
    panic!("started task {task} did not run: {:?}", live_task(world, task).phase);
}

pub(super) fn start_goal(world: &mut World, key: u8, call: engine::StartWork) -> u64 {
    let way = call.way.clone().expect("name the goal's way");
    starting::task(world, key, call, &way)
}

pub(super) const SCRIPTED_GOAL: &[u8] = br#"
headline = "Scripted goal"
start = "goal"
[tasks.goal]
executor = { agent = "coordinator" }
contract = "report"
holds = ["branch"]
lands = "whole"
into = "base"
gates = []
landing = { ci = false, up_to_date = false }
delegates = { change = {} }
[tasks.change]
executor = "change"
into = "parent"
producer = "build"
landing = { ci = false, up_to_date = false }
[tasks.build]
executor = { agent = "builder" }
contract = "change"
"#;

pub(super) const COORDINATOR: (&[u8], &[u8]) =
    (b".temper/charters/coordinator.md", b"+++\nsettings = 'goal'\n+++\nCoordinate the goal.\n");
pub(super) const BUILDER: (&[u8], &[u8]) =
    (b".temper/charters/builder.md", b"+++\nsettings = 'implementer'\n+++\nBuild the change.\n");
const SCRIPTED_FILES: &[(&[u8], &[u8])] =
    &[(b".temper/ways.toml", b"offer = ['goal']\n"), (b".temper/ways/goal.toml", SCRIPTED_GOAL), COORDINATOR, BUILDER];

pub(super) fn method_room(world: &mut World) {
    // The tiny scripted peer normally holds only source files and their edits.
    let limits = &mut world.fake_env.limits.limits;
    limits.files = limits.files.max(16);
    limits.content_bytes = limits.content_bytes.max(2048);
}

const DIRECT_GOAL: &[u8] = br#"
headline = "Scripted goal landing each change"
start = "goal"
[tasks.goal]
executor = { agent = "coordinator" }
contract = "report"
tracked = true
delegates = { change = {} }
[tasks.change]
executor = "change"
into = "base"
producer = "build"
[tasks.build]
executor = { agent = "builder" }
contract = "change"
"#;

pub(super) fn direct_method(mut world: World, coordinator: &[u8]) -> World {
    method_room(&mut world);
    let charter = super::ways::charter(coordinator, b"Coordinate the goal.");
    starting::method_world(
        world,
        &[
            (b".temper/ways.toml", b"offer = ['goal']\n[defaults]\nquestions = 'up'\n"),
            (b".temper/ways/goal.toml", DIRECT_GOAL),
            (COORDINATOR.0, &charter),
            BUILDER,
        ],
    )
}

pub(super) fn report_way() -> String {
    let method = core::str::from_utf8(SCRIPTED_GOAL).expect("goal way is text");
    let method = method.replace("delegates = { change = {} }", "delegates = { change = {}, report = {} }");
    format!("{method}\n[tasks.report]\nexecutor = {{ agent = 'coordinator' }}\n")
}

pub(super) fn method_with_report(mut world: World) -> World {
    method_room(&mut world);
    let method = report_way();
    let mut files = SCRIPTED_FILES.to_vec();
    files[1].1 = method.as_bytes();
    starting::method_world(world, &files)
}

pub(crate) fn method(world: World) -> World {
    method_with_files(world, &[])
}

pub(super) fn method_with_check(mut world: World) -> World {
    method_room(&mut world);
    starting::method_world_without_ci(world, SCRIPTED_FILES)
}

pub(super) fn method_with_files(mut world: World, extra: &[(&[u8], &[u8])]) -> World {
    method_room(&mut world);
    let mut files = SCRIPTED_FILES.to_vec();
    files.extend_from_slice(extra);
    starting::method_world(world, &files)
}

pub(crate) fn repository_method(mut world: World) -> World {
    method_room(&mut world);
    let way = core::str::from_utf8(SCRIPTED_GOAL).expect("scripted way").replacen(
        "delegates = { change = {} }",
        r#"delegates = { change = {}, external = {} }
[tasks.external]
executor = "change"
into = "base"
producer = "build"
gates = []
landing = { ci = false, up_to_date = false }"#,
        1,
    );
    let mut files = SCRIPTED_FILES.to_vec();
    files[1].1 = way.as_bytes();
    starting::method_world(world, &files)
}

pub(super) fn nested_method(mut world: World) -> World {
    method_room(&mut world);
    let way = core::str::from_utf8(SCRIPTED_GOAL).expect("scripted way").replacen(
        "delegates = { change = {} }",
        r#"delegates = { change = {}, child = {} }
[tasks.child]
executor = { agent = "coordinator" }
contract = "report"
holds = ["branch"]
lands = "whole"
into = "parent"
gates = []
landing = { ci = false, up_to_date = false }
delegates = { change = {} }"#,
        1,
    );
    let mut files = SCRIPTED_FILES.to_vec();
    files[1].1 = way.as_bytes();
    starting::method_world(world, &files)
}

pub(crate) fn seed_method(world: &mut World) {
    method_room(world);
    starting::put_files(world, SCRIPTED_FILES);
    world.declare_settings_kinds();
}

pub(crate) fn goal_request(words: &[u8]) -> engine::StartWork {
    let mut call = starting::call(Some(b"goal"));
    call.words = words.into();
    call.values.budget = Some(tasks::TemplateBudget::AsAllowed { cap: Some(GOAL_BUDGET) });
    call.values.priority = Some(0);
    call
}

pub(super) const CONTROL: u64 = jig_domain_core::ToolFamilies::JIG.control.0;
pub(crate) const DEFAULT_WORDS: &[u8] = b"Make a small fix on my branch";

pub(crate) fn with_goals(limits: StoryLimits) -> StoryLimits {
    StoryLimits { scripted_ways: true, goal_closer: true, ..limits }
}

pub(super) fn unadopted_world() -> World {
    World::configured_limits(true, true, false, STEPS, Gate::default(), None, with_goals(StoryLimits::default()))
}

pub(super) fn adopted_world() -> World {
    let mut world = method(unadopted_world());
    world.send(protocol::hello_slots(Token::new(7), 2, Box::new([])));
    world
}

pub(super) fn running_goal() -> (World, engine::Assignment, Box<[u8]>) {
    running_goal_in(adopted_world())
}

pub(crate) fn running_goal_in(mut world: World) -> (World, engine::Assignment, Box<[u8]>) {
    let goal = assign_goal(&mut world, GOAL_REQUEST, goal_request(DEFAULT_WORDS));
    let branch = format!("temper/{}/g{}", goal.task, goal.task).into_bytes().into_boxed_slice();
    world.until(Until::Ready);
    (world, goal, branch)
}

pub(super) fn resource(branch: &[u8]) -> tasks::Name {
    tasks::Name {
        connector: FORGE_CONNECTOR,
        path: Box::new([
            forge_world::REPO.forge.to_be_bytes().into(),
            forge_world::REPO.repository.to_be_bytes().into(),
            branch.into(),
        ]),
    }
}

pub(crate) fn branch_tip(world: &mut World, branch: &[u8]) -> u64 {
    let answer = world.external(1, raw::Op::Read(raw::Read::Branch { branch: branch.into() }));
    let raw::Answer::Commit(tip) = answer else { panic!("branch {branch:?}: {answer:?}") };
    tip
}

fn ask(world: &mut World, key: u8, ask: jig_domain_people::PartyIntent) -> people::Outcome {
    world.send(engine::Event::Party(engine::PartyInput::Act {
        act: Box::new({
            let intent = ask;
            jig_domain_contract::ops::Act {
                by: jig_domain_contract::ops::Actor::Party {
                    reply: ReplyTo::new(Token::new(u64::from(key))),
                    sign_in: world.signed_in.expect("owner session"),
                    key: [key; 16],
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
        if let Some(outcome) =
            world.store.rows.values().find_map(|row| match row {
                Record::Core(jig_domain_core::Record::People(people::Stored::Answer {
                    key: request, outcome, ..
                })) if request.key == [key; 16] => Some(outcome.clone()),
                _ => None,
            })
        {
            return outcome;
        }
    }
    panic!("person request {key} did not answer")
}

pub(super) fn change(
    world: &mut World,
    run: &engine::Assignment,
    landing: engine::ChangeLanding,
) -> engine::CallAnswer {
    let before = world.answers.len();
    let event = world.protocol.call(
        Token::new(7),
        run.task,
        run.attempt,
        CHANGE_CALL,
        engine::Call {
            completion: 1,
            position: 1,
            tool: engine::Tool::Change {
                changes: Box::new([engine::ChangeCall {
                    landing: Some(landing),
                    ..engine::ChangeCall::words(b"Small fix".as_slice().into(), None)
                }]),
            },
        },
    );
    world.send(event);
    for _ in 0..STEPS {
        world.tick();
        if let Some(answer) = world.answers.get(before) {
            return answer.clone();
        }
    }
    panic!("change did not answer: {:?}", world.call_errors)
}

pub(crate) fn forge_hold<'a>(world: &'a World, branch: &[u8]) -> Option<&'a forge_top::Hold> {
    let what = forge_top::What::Branch(branch.split(|byte| *byte == b'/').map(Box::from).collect());
    world.store.rows.values().find_map(|row| match row {
        Record::Forge { row } => match row.as_ref() {
            forge_top::Stored::Hold(hold)
                if hold.name.forge == forge_world::REPO.forge
                    && hold.name.repository == forge_world::REPO.repository
                    && hold.name.what == what =>
            {
                Some(hold)
            }
            _ => None,
        },
        Record::Core(_) => None,
    })
}

/// Start a goal as if its branch's creation were committed on the previous build.
pub(super) fn assigned_goal_with_ownership(
    world: &mut World,
    request: engine::StartWork,
    ownership: forge_top::DotGoal,
) -> engine::Assignment {
    world.hold_write_answers = Some(HoldWrite::All);
    let task = start_goal(world, GOAL_REQUEST, request);
    let branch = format!("temper/{task}/g{task}");
    for _ in 0..STEPS {
        if world.writes.iter().any(|write| matches!(write, skein_forge::api::Write::CreateBranch { branch: made, .. } if made.as_ref() == branch.as_bytes())) {
            break;
        }
        world.tick();
    }
    assert_eq!(world.assigned.as_slice(), []);
    let mut hold = forge_hold(world, branch.as_bytes()).expect("the goal holds its branch").clone();
    hold.dot_goal = ownership;
    let key = Key::Forge(forge_top::Key::Hold(hold.name.clone()));
    let record = forge_top::Stored::Hold(hold);
    world.store.rows.insert(key, Record::Forge { row: Box::new(record.clone()) });
    world.send(engine::Event::Forge(Box::new(forge_top::Event::Restore { record })));
    world.release_write_answers();
    let run = reviews::next_assignment(world, 0);
    assert_eq!(run.task, task);
    run
}

pub(super) fn writer(world: &World, branch: &[u8]) -> Option<tasks::Writer> {
    let resource = resource(branch);
    world
        .store
        .rows
        .values()
        .find_map(|row| match row {
            Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Writer(slot))) if slot.resource == resource => {
                Some(slot.writer)
            }
            _ => None,
        })
        .or_else(|| match forge_hold(world, branch)?.writer? {
            forge_top::Writer::Entry(entry) => Some(tasks::Writer::Effect { entry }),
            forge_top::Writer::Run { task, attempt } | forge_top::Writer::Lost { task, attempt } => {
                Some(tasks::Writer::Run { task, attempt })
            }
        })
}

#[test]
fn a_tracked_goal_naming_its_own_goal_branch_holds_it_made_at_mains_tip() {
    let (mut world, goal, branch) = running_goal();
    let row = live_task(&world, goal.task);
    assert_eq!(row.root, goal.task);
    assert_eq!(row.tracked, Some(0));
    assert!(row.holdings.contains(&tasks::Holding::Write { resource: resource(&branch), kind: 1, idle_bound: None }));
    assert!(matches!(row.phase, tasks::Phase::Active(tasks::Active::Claimed { .. } | tasks::Active::Running { .. })));
    assert_eq!(world.assigned[FIRST_RUN].task, goal.task);
    let main = branch_tip(&mut world, b"main");
    assert_eq!(branch_tip(&mut world, &branch), main);
    assert_eq!(writer(&world, &branch), None, "the goal's inspecting run takes no writer slot");
    world.close();
}

#[test]
fn a_modifying_goals_first_run_waits_for_making_and_writes_design() {
    let (mut world, request) = stock_goal_world();
    world.hold_write_answers = Some(HoldWrite::All);
    let task = start_goal(&mut world, GOAL_REQUEST, request);
    let branch = format!("temper/{task}/g{task}").into_bytes().into_boxed_slice();
    for _ in 0..STEPS {
        world.tick();
        if world.writes.iter().any(|write| {
            matches!(write,
            skein_forge::api::Write::CreateBranch { branch: made, .. } if *made == branch)
        }) {
            break;
        }
    }
    assert!(world.writes.iter().any(|write| matches!(write,
        skein_forge::api::Write::CreateBranch { branch: made, .. } if *made == branch)));
    world.advance_ticks(20);
    assert!(world.assigned.is_empty(), "the first run must not start on the base while g is making");
    let hold = forge_hold(&world, &branch).expect("making goal hold");
    assert!(matches!(hold.writer, Some(forge_top::Writer::Entry(_))));
    assert!(hold.design_writers.is_empty());
    world.release_write_answers();
    let goal = reviews::next_assignment(&mut world, 0);
    assert_eq!(goal.task, task);
    let item = &goal.workspace.repositories[0];
    assert_eq!(item.start, engine::ForgeStart::Base(branch.clone()));
    assert_eq!(item.push.as_deref(), Some(branch.as_ref()));
    assert_eq!(item.landing.as_deref(), Some(branch.as_ref()));
    assert!(item.delivers);
    let mut goal_resource = resource(&branch);
    goal_resource.connector = 1;
    assert!(
        !world.store.rows.values().any(|row| matches!(row,
        Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Writer(slot))) if slot.resource == goal_resource)),
        "design takes no jig slot"
    );
    assert_eq!(forge_hold(&world, &branch).expect("confirmed goal hold").writer, None);
    assert_eq!(
        forge_hold(&world, &branch).expect("confirmed goal hold").design_writers.as_ref(),
        &[forge_top::DesignWriter { task, attempt: goal.attempt, rereading: false }]
    );
    let charter = temper_engine_smith::charter(&goal);
    assert!(charter.grants.deliver.is_some(), "the first run can deliver its first-wave design");
    assert_design_home(&goal, &super::work_documents::goal_line("documents"));
    early_start::stop(&mut world, &goal);
}

pub(super) fn assert_design_home(goal: &engine::Assignment, plan: &str) {
    const DELIVERY_LINE: &str = "deliver pushes the checkout's Markdown straight to the goal branch, merging its moved tip first; code goes through change.";
    let home = goal
        .sections
        .iter()
        .find(|section| section.kind == engine::BriefKind::Forge(engine::ForgeBriefKind::Home))
        .expect("design Home section");
    let expected = format!("{DELIVERY_LINE}\n{plan}").into_bytes().into_boxed_slice();
    assert_eq!(home.body, engine::BriefBody::Text(expected));
}

#[test]
fn releasing_a_goals_failed_making_reads_and_makes_its_branch_again() {
    for (failed_write, present) in [(false, false), (false, true), (true, false), (true, true)] {
        let mut world = adopted_world();
        let goal = start_goal(&mut world, GOAL_REQUEST, goal_request(DEFAULT_WORDS));
        let mut refused = false;
        for _ in 0..STEPS {
            for event in &mut world.events {
                if let engine::Event::Forge(event) = event
                    && let forge_top::Event::Client(skein_forge_client::Event::Answered { result, .. }) = event.as_mut()
                    && ((!failed_write && *result == Err(skein_forge::api::Error::Missing))
                        || (failed_write && matches!(result, Ok(skein_forge::api::Answer::Branch(_)))))
                {
                    // A terminal refusal at the read or creation boundary.
                    *result = Err(skein_forge::api::Error::Forbidden);
                    refused = true;
                }
            }
            world.tick();
            if matches!(live_task(&world, goal).phase, tasks::Phase::Held { why: tasks::Hold::EffectFailed, .. }) {
                break;
            }
        }
        assert!(refused, "the goal branch read or creation was refused");
        assert!(matches!(live_task(&world, goal).phase, tasks::Phase::Held { why: tasks::Hold::EffectFailed, .. }));
        world.until(Until::Ready);
        let branch = format!("temper/{goal}/g{goal}").into_bytes().into_boxed_slice();
        if failed_write {
            world.external(2, raw::Op::Write(raw::Write::DeleteBranch { branch: branch.clone() }));
        }
        let tip = if present {
            world.external(2, raw::Op::Git(raw::Git::Create { branch: branch.clone(), commit: 1 }));
            fake::advance(&mut world.fake, &world.fake_env, b"org/repo", &branch, b"outside", b"present", 2)
                .expect("existing branch")
        } else {
            branch_tip(&mut world, b"main")
        };
        let revision = live_task(&world, goal).revisions.hold;
        ask(
            &mut world,
            CHAT_REQUEST,
            jig_domain_people::PartyIntent::one(
                jig_domain_contract::requests::ApplicationScope::Project(1),
                jig_domain_contract::ops::Op::Release { task: goal, revision, again: None },
            ),
        );
        world.until(Until::ForgeReplies);
        assert_eq!(branch_tip(&mut world, &branch), tip, "a present branch is never reset");
        assert!(!matches!(live_task(&world, goal).phase, tasks::Phase::Held { .. }));
        assert_eq!(forge_hold(&world, &branch).expect("goal's hold").writer, None);
        world.close();
    }
}

#[test]
fn a_goal_without_push_authority_inspects_g_without_a_delivery_or_writer() {
    let world = World::configured_limits(
        true,
        true,
        false,
        STEPS,
        Gate::default(),
        None,
        with_goals(StoryLimits { omit_landing_grant: Some(2), ..StoryLimits::default() }),
    );
    let mut world = method(world);
    world.send(protocol::hello_slots(Token::new(7), 2, Box::new([])));
    let goal = assign_goal(&mut world, GOAL_REQUEST, goal_request(DEFAULT_WORDS));
    world.until(Until::Ready);
    let branch = format!("temper/{}/g{}", goal.task, goal.task);
    let run_branch = format!("temper/{}/r{}", goal.task, goal.task);
    assert!(goal.run.policy.modify);
    assert!(!goal.run.authority.grants.iter().any(|grant| grant.kind == 2));
    let repository = &goal.workspace.repositories[0];
    assert_eq!(repository.start, engine::ForgeStart::Branch(branch.as_bytes().into()));
    assert_eq!(repository.push, None);
    assert_eq!(repository.landing, None);
    assert!(
        !goal.sections.iter().any(|section| section.kind == engine::BriefKind::Forge(engine::ForgeBriefKind::Home)),
        "a read-only run has no design delivery line"
    );
    assert!(!repository.delivers);
    assert_eq!(writer(&world, branch.as_bytes()), None);
    assert_eq!(writer(&world, run_branch.as_bytes()), None);
    let charter = temper_engine_smith::charter(&goal);
    assert!(charter.grants.deliver.is_none());
    assert!(!charter.grants.tools.modify);
    world.close();
}

fn repository_branches(world: &mut World) -> Vec<Box<[u8]>> {
    let raw::Answer::Cloned { branches, .. } = world.external(1, raw::Op::Git(raw::Git::Clone)) else {
        panic!("the repository's branches")
    };
    branches.into_iter().map(|branch| branch.branch).collect()
}

#[test]
fn an_untracked_task_naming_its_own_goal_branch_is_refused() {
    let mut world = adopted_world();
    let before = repository_branches(&mut world);
    let invalid = core::str::from_utf8(SCRIPTED_GOAL)
        .expect("scripted goal")
        .replace("holds = [\"branch\"]", "holds = [\"branch\"]\ntracked = false");
    let revision = starting::publish(&mut world, &[(b".temper/ways/goal.toml", invalid.as_bytes())], true);
    let refused = revision.refused.expect("untracked held recipe refused");
    assert!(core::str::from_utf8(&refused.words).unwrap().contains("an agent holding a branch is tracked"));
    world.until(Until::Ready);
    assert_eq!(repository_branches(&mut world), before, "no branch is made");
    assert_eq!(world.assigned.len(), 0);
    world.close();
}

#[test]
fn a_change_into_a_goal_branch_from_outside_its_goal_is_refused_naming_it() {
    let (mut world, goal, branch) = running_goal();
    let other = assign_goal(&mut world, CHAT_REQUEST, goal_request(b"Coordinate another goal"));
    let input = format!(r#"{{"words":"Small fix","landing":"{}"}}"#, core::str::from_utf8(&branch).unwrap());
    let answer = super::goal_landing::mine(&mut world, &other, CHANGE_CALL, input.as_bytes());
    assert_eq!(answer, None);
    assert_eq!(
        world.call_errors.last().expect("landing refusal").text.as_ref(),
        b"landing: the recipe decides where this change lands; omit landing or name that branch",
    );
    assert_ne!(other.task, goal.task, "the recipe does not let another goal make a change into this hold");
    assert!(live_task(&world, goal.task).holdings.contains(&tasks::Holding::Write {
        resource: resource(&branch),
        kind: 1,
        idle_bound: None
    }));
    assert!(!world.store.rows.keys().any(|key| matches!(key, Key::Forge(forge_top::Key::ChangeHot(_)))));
    world.close();
}

#[test]
fn a_goals_end_keeps_its_own_branch() {
    let (mut world, goal, branch) = running_goal();
    let tip = branch_tip(&mut world, &branch);
    let event = world.protocol.answer(
        Token::new(7),
        goal.task,
        goal.attempt,
        1,
        tasks::End::Finished {
            result: tasks::TaskResult::Report { raised: Box::new([]), words: b"Done".as_slice().into() },
            cancel_delegates: false,
        },
        engine::Parts::none(),
    );
    world.send(event);
    let ended = Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Ended(goal.task)));
    for _ in 0..STEPS {
        world.tick();
        if world.store.rows.contains_key(&ended) {
            break;
        }
    }
    let Some(Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Ended(row)))) = world.store.rows.get(&ended)
    else {
        panic!("goal ended")
    };
    assert!(matches!(row.phase, tasks::Phase::Ended(tasks::Ending::Done(_))));
    world.until(Until::Ready);
    assert!(!world.store.rows.contains_key(&Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Live(goal.task)))));
    assert!(forge_hold(&world, &branch).is_none(), "ending releases the forge hold");
    assert_eq!(writer(&world, &branch), None);
    assert_eq!(branch_tip(&mut world, &branch), tip, "the branch survives at its original tip");
    world.close();
}

#[test]
fn a_change_by_the_goal_into_its_own_branch_lands_there_taking_its_writer_slot() {
    let (mut world, goal, branch) = running_goal();
    let answer = change(&mut world, &goal, engine::ChangeLanding::Goal);
    let engine::CallAnswer::Delegated(made) = answer else { panic!("goal change admitted: {answer:?}") };
    let change = made[FIRST_RUN].task;
    world.until(Until::SecondAssignment);
    let producer = world.assigned[PRODUCER_RUN].clone();
    let Some(row) = world.store.change(change) else { panic!("durable change") };
    assert_eq!(row.base, branch);
    let change_branch = row.branch.clone();
    let main = branch_tip(&mut world, b"main");
    world.hold_write_answers = Some(HoldWrite::Merge);
    change_tool::land_change(&mut world, &producer, &change_branch);
    for _ in 0..STEPS {
        if !world.held_write_answers.is_empty() {
            break;
        }
        world.tick();
    }
    let entry = world
        .store
        .rows
        .values()
        .find_map(|row| match row {
            Record::Forge { row } => match row.as_ref() {
                forge_top::Stored::Entry { entry, .. }
                    if entry.task == change && matches!(entry.effect.write, skein_forge::api::Write::Merge { .. }) =>
                {
                    Some(entry.number)
                }
                _ => None,
            },
            Record::Core(_) => None,
        })
        .expect("in-flight merge entry");
    assert_eq!(writer(&world, &branch), Some(tasks::Writer::Effect { entry }));
    world.release_write_answers();
    world.until(Until::Ready);
    assert_eq!(world.merges, ONE_MERGE);
    assert_eq!(writer(&world, &branch), None, "the settled merge frees its slot");
    assert_ne!(branch_tip(&mut world, &branch), main, "the change advances the goal's branch");
    assert_eq!(branch_tip(&mut world, b"main"), main);
    world.close();
}

fn seeded_goal(branch_hooks: bool) -> (World, engine::Assignment, Box<[u8]>) {
    let world = World::configured_limits(
        true,
        true,
        false,
        1000,
        Gate::default(),
        None,
        with_goals(StoryLimits {
            branch_hooks,
            slots: Some(3),
            result_bytes: Some(tasks::HOLD_ACCOUNT_BYTES),
            stall: Some(Duration::from_secs(300)),
            goal_question_room: Some(temper_engine_domain_world::forge_routes::GoalQuestionRoom {
                tasks: 12,
                inbox_bytes: 4096,
                dependencies: None,
            }),
            ..StoryLimits::default()
        }),
    );
    let mut world = method(world);
    world.send(protocol::hello_slots(Token::new(7), 3, Box::new([])));
    let goal = assign_goal(&mut world, GOAL_REQUEST, goal_request(DEFAULT_WORDS));
    let branch = format!("temper/{}/g{}", goal.task, goal.task).into_bytes().into_boxed_slice();
    world.until(Until::Ready);
    let engine::CallAnswer::Delegated(warmup) = change_tool::change_landing(
        &mut world,
        &goal,
        CHANGE_CALL,
        None,
        b"Seed fix",
        Some(engine::ChangeLanding::Goal),
    ) else {
        panic!("seed change admitted")
    };
    let seed = super::reviews::next_assignment(&mut world, 1);
    let seed_branch = super::goal_landing::row(&world, warmup[0].task).branch.clone();
    change_tool::land_change(&mut world, &seed, &seed_branch);
    world.until(Until::Ready);
    world.scripted_read_inbox(&goal);
    (world, goal, branch)
}

fn merging_siblings() -> (World, engine::Assignment, Box<[u8]>, u64) {
    merging_siblings_with_branch_hooks(false)
}

fn merging_siblings_with_branch_hooks(branch_hooks: bool) -> (World, engine::Assignment, Box<[u8]>, u64) {
    let (mut world, goal, branch) = seeded_goal(branch_hooks);
    let first_answer = change_tool::change_landing(
        &mut world,
        &goal,
        CHANGE_CALL + 1,
        None,
        b"First fix",
        Some(engine::ChangeLanding::Goal),
    );
    let engine::CallAnswer::Delegated(first) = first_answer else { panic!("first change admitted: {first_answer:?}") };
    let producer = super::reviews::next_assignment(&mut world, 2);
    let engine::CallAnswer::Delegated(second) = change_tool::change_landing(
        &mut world,
        &goal,
        CHANGE_CALL + 2,
        None,
        b"Sibling fix",
        Some(engine::ChangeLanding::Goal),
    ) else {
        panic!("sibling admitted")
    };
    let sibling = super::reviews::next_assignment(&mut world, 3);
    assert_ne!(producer.task, sibling.task);
    let first_branch = super::goal_landing::row(&world, first[0].task).branch.clone();
    world.merges = 0;
    world.hold_write_answers = Some(HoldWrite::Merge);
    change_tool::deliver_change(&mut world, &producer, &first_branch, b"Small fix");
    for _ in 0..STEPS {
        if !world.held_write_answers.is_empty() {
            break;
        }
        world.tick();
    }
    assert_eq!(world.held_write_answers.len(), 1, "fake forge applied the merge");
    (world, goal, branch, second[0].task)
}

pub(super) fn hint_goal_branch(world: &mut World, branch: &[u8]) {
    world.send(engine::Event::Forge(Box::new(forge_top::Event::Hint {
        hint: skein_forge::api::Hint {
            repository: forge_world::REPO,
            change: skein_forge::api::Change::Branch(branch.into()),
            key: None,
        },
    })));
}

pub(super) fn observe_goal_branch(world: &mut World, branch: &[u8]) {
    hint_goal_branch(world, branch);
    world.advance_ticks(200);
}

/// Delay a keep observation without reserving a procedure's fresh-read chain.
pub(super) fn start_slow_keep_read(world: &mut World, branch: &[u8]) -> Token {
    for _ in 0..STEPS {
        world.tick();
        let deciding = world.store.rows.values().any(|record| {
            matches!(record,
            Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(row)))
                if matches!(row.executor(), tasks::Executor::Procedure { .. })
                && matches!(row.phase, tasks::Phase::Active(tasks::Active::Due)))
        });
        if !deciding
            && world.root.quiescent()
            && world.events.is_empty()
            && world.store.pending.is_empty()
            && world.pending.is_empty()
        {
            break;
        }
    }
    assert!(world.pending.is_empty(), "prior forge reads settle before delaying keep");
    world.slow_branch = Some(branch.into());
    world.send(engine::Event::Forge(Box::new(forge_top::Event::Client(skein_forge_client::Event::Hint {
        hint: skein_forge::api::Hint {
            repository: forge_world::REPO,
            change: skein_forge::api::Change::Branch(branch.into()),
            key: None,
        },
    }))));
    for _ in 0..STEPS {
        if let Some(call) = world.pending.iter().find_map(|(call, op)| match op {
            skein_forge::api::Op::Read(skein_forge::api::Read::Branch { branch: read }) if read.as_ref() == branch => {
                Some(*call)
            }
            _ => None,
        }) {
            world.slow_branch = None;
            return call;
        }
        world.tick();
    }
    panic!("the keep read must start before the merge")
}

#[test]
fn a_merge_into_the_goal_branch_observed_before_its_answer_is_not_drift() {
    let (mut world, goal, branch, sibling) = merging_siblings();
    let main = branch_tip(&mut world, b"main");
    assert_ne!(branch_tip(&mut world, &branch), main);
    observe_goal_branch(&mut world, &branch);
    assert!(
        !matches!(live_task(&world, goal.task).phase, tasks::Phase::Held { .. }),
        "own merge must not hold the goal: {:?}",
        live_task(&world, goal.task).phase
    );
    assert!(
        !matches!(live_task(&world, sibling).phase, tasks::Phase::Held { .. }),
        "sibling: {:?}",
        live_task(&world, sibling).phase
    );
    assert!(forge_hold(&world, &branch).expect("goal branch hold").drift.is_none());
    world.release_write_answers();
    world.until(Until::Ready);
    observe_goal_branch(&mut world, &branch);
    assert_eq!(writer(&world, &branch), None, "confirmed merge frees its writer");
    assert_eq!(branch_tip(&mut world, b"main"), main);
    finish_siblings(&mut world, &goal);
}

fn finish_current_task(world: &mut World, task: u64, result: &tasks::TaskResult) {
    let ended = Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Ended(task)));
    let mut answered = None;
    for _ in 0..STEPS {
        world.tick();
        if world.store.rows.contains_key(&ended) {
            return;
        }
        if let Some(run) = world.assigned.iter().rev().find(|run| run.task == task)
            && answered != Some(run.attempt)
        {
            let attempt = run.attempt;
            let event = world.protocol.answer(
                Token::new(7),
                task,
                attempt,
                9,
                tasks::End::Finished { result: result.clone(), cancel_delegates: false },
                engine::Parts::none(),
            );
            world.send(event);
            answered = Some(attempt);
        }
    }
    panic!("task {task} did not finish: {:?}", live_task(world, task).phase)
}

fn finish_siblings(world: &mut World, goal: &engine::Assignment) {
    let sibling = world.assigned.iter().rev().find(|run| run.task != goal.task).expect("sibling producer").task;
    finish_current_task(
        world,
        sibling,
        &tasks::TaskResult::NoChange { raised: Box::new([]), words: b"No further change".as_slice().into() },
    );
    finish_current_task(
        world,
        goal.task,
        &tasks::TaskResult::Report { raised: Box::new([]), words: b"Done".as_slice().into() },
    );
    world.until(Until::Ready);
    world.close();
}

#[test]
fn a_merge_answer_before_the_goal_branch_observation_is_not_drift() {
    let (mut world, goal, branch, sibling) = merging_siblings();
    let main = branch_tip(&mut world, b"main");
    world.release_write_answers();
    world.until(Until::Ready);
    observe_goal_branch(&mut world, &branch);
    assert!(!matches!(live_task(&world, goal.task).phase, tasks::Phase::Held { .. }));
    assert!(!matches!(live_task(&world, sibling).phase, tasks::Phase::Held { .. }));
    assert!(forge_hold(&world, &branch).expect("goal branch hold").drift.is_none());
    assert_eq!(writer(&world, &branch), None);
    assert_eq!(branch_tip(&mut world, b"main"), main);
    finish_siblings(&mut world, &goal);
}

#[derive(Clone, Copy)]
enum BranchMove {
    Outside,
    Backwards,
    Deleted,
    Unowned,
}

fn goal_drift(movement: BranchMove) {
    let (mut world, goal, branch, _) = merging_siblings();
    if matches!(movement, BranchMove::Unowned) {
        world.release_write_answers();
        world.until(Until::Ready);
        super::park_chat(&mut world, &goal);
        for _ in 0..STEPS {
            world.tick();
            if forge_hold(&world, &branch).expect("goal hold").design_writers.is_empty() {
                break;
            }
        }
        assert!(
            forge_hold(&world, &branch).expect("goal hold").design_writers.is_empty(),
            "no design writer remains for this move"
        );
    }
    observe_goal_branch(&mut world, &branch);
    let expected = branch_tip(&mut world, &branch);
    let observed = match movement {
        BranchMove::Outside | BranchMove::Unowned => Some(
            fake::advance(&mut world.fake, &world.fake_env, b"org/repo", &branch, b"outside", b"moved", 2)
                .expect("outside push"),
        ),
        BranchMove::Backwards | BranchMove::Deleted => {
            world.external(1, raw::Op::Write(raw::Write::DeleteBranch { branch: branch.clone() }));
            if matches!(movement, BranchMove::Backwards) {
                assert_eq!(
                    world.external(2, raw::Op::Git(raw::Git::Create { branch: branch.clone(), commit: 1 })),
                    raw::Answer::Branch(raw::Created::Created)
                );
                Some(1)
            } else {
                None
            }
        }
    };
    if matches!(movement, BranchMove::Outside | BranchMove::Backwards) {
        // The backward move is to an older recorded tip. Its actor is what
        // distinguishes the reset from a read behind temper's writes.
        world.send(engine::Event::Forge(Box::new(forge_top::Event::Hint {
            hint: skein_forge::api::Hint {
                repository: forge_world::REPO,
                key: None,
                change: skein_forge::api::Change::BranchMoved {
                    branch: branch.clone(),
                    head: translate::commit(observed.expect("outside push has a head")),
                    actor: 2,
                },
            },
        })));
    }
    observe_goal_branch(&mut world, &branch);
    assert_drift_account(&world, goal.task, &branch, expected, observed);
    settle_drift(&mut world, &goal, movement);
}

fn settle_drift(world: &mut World, goal: &engine::Assignment, movement: BranchMove) {
    world.release_write_answers();
    world.until(Until::Ready);
    world.signed_in = None;
    world.sign_in();
    let revision = live_task(world, goal.task).revisions.hold;
    world.send(engine::Event::Party(engine::PartyInput::Act {
        act: Box::new({
            let intent = if matches!(movement, BranchMove::Deleted) {
                jig_domain_people::PartyIntent::one(
                    jig_domain_contract::requests::ApplicationScope::Project(1),
                    jig_domain_contract::ops::Op::Cancel {
                        task: goal.task,
                        reason: b"Keep the deletion".as_slice().into(),
                        grace: None,
                    },
                )
            } else {
                jig_domain_people::PartyIntent::one(
                    jig_domain_contract::requests::ApplicationScope::Project(1),
                    jig_domain_contract::ops::Op::Release { task: goal.task, revision, again: None },
                )
            };
            jig_domain_contract::ops::Act {
                by: jig_domain_contract::ops::Actor::Party {
                    reply: ReplyTo::new(Token::new(101)),
                    sign_in: world.signed_in.expect("owner"),
                    key: [101; 16],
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
    assert!(
        !matches!(live_task(world, goal.task).phase, tasks::Phase::Held { .. }),
        "release: {:?}",
        world.web_replies
    );
    finish_siblings(world, goal);
}

fn assert_drift_account(world: &World, goal: u64, branch: &[u8], expected: u64, observed: Option<u64>) {
    let drift = forge_hold(world, branch).expect("goal branch hold").drift.as_ref().expect("outside move retained");
    assert_eq!(
        drift.change,
        forge_top::DriftChange::Branch {
            expected: translate::commit(expected),
            observed: observed.map(translate::commit),
        }
    );
    let tasks::Phase::Held { why: tasks::Hold::Drift, source: Some(source), .. } = &live_task(world, goal).phase else {
        panic!("goal retains drift account")
    };
    let tasks::HoldSource::Account { words, .. } = source.as_ref() else { panic!("forge account") };
    let words = std::str::from_utf8(words).expect("hold text");
    assert!(words.contains(std::str::from_utf8(branch).expect("branch text")) && words.contains("org/repo"), "{words}");
    assert!(words.contains(&format!("at {} ns since Unix epoch", drift.at.as_nanos())), "{words}");
    assert!(
        words.contains(std::str::from_utf8(&engine::commit_text(&translate::commit(expected))).expect("head text")),
        "{words}"
    );
    let moved = observed.map_or_else(
        || "deletion".into(),
        |head| String::from_utf8(engine::commit_text(&translate::commit(head)).into()).expect("head text"),
    );
    assert!(words.contains(&format!("found {moved}")), "{words}");
    assert!(words.contains("temper's last write on it: merge into branch"), "{words}");
}

#[test]
fn an_outside_push_during_a_goal_merge_names_the_resource_and_move() {
    goal_drift(BranchMove::Outside);
}

#[test]
fn a_backward_move_during_a_goal_merge_names_the_resource_and_move() {
    goal_drift(BranchMove::Backwards);
}

#[test]
fn a_deletion_during_a_goal_merge_names_the_resource_and_move() {
    goal_drift(BranchMove::Deleted);
}

#[test]
fn a_forward_move_without_a_goal_writer_names_the_resource_and_move() {
    goal_drift(BranchMove::Unowned);
}

fn delayed_goal_merge_readback(world: &mut World, branch: &[u8]) -> engine::Event {
    use skein_forge::api::{Answer, Read, Write};
    let head = translate::commit(branch_tip(world, branch));
    let number = world
        .writes
        .iter()
        .rev()
        .find_map(|write| match write {
            Write::Merge { number, .. } => Some(*number),
            _ => None,
        })
        .expect("merge sent");
    world.forge_reads = Some(Vec::new());
    hint_goal_branch(world, branch);
    for _ in 0..STEPS {
        world.tick();
        if let Some(index) = world.events.iter().position(|event| {
            matches!(event,
            engine::Event::Forge(event) if matches!(event.as_ref(), forge_top::Event::Client(
                skein_forge_client::Event::Answered { call, result: Ok(Answer::Pull(pull)), .. }
            ) if pull.merged == Some(head) && world.forge_reads.as_ref().expect("recorded reads").iter().any(|(asked, read)|
                asked == call && *read == Read::Pull { number, ci: false })))
        }) {
            return world.events.remove(index).expect("selected merge readback");
        }
    }
    panic!("the keep reads the observed merge's pull before its confirmation: {:?}", world.forge_reads)
}

#[test]
fn a_goal_merge_confirmed_while_its_observation_is_being_compared_is_not_drift() {
    let (mut world, goal, branch, sibling) = merging_siblings();
    let comparison = delayed_goal_merge_readback(&mut world, &branch);
    world.release_write_answers();
    for _ in 0..STEPS {
        world.tick();
        if writer(&world, &branch).is_none() {
            break;
        }
    }
    assert_eq!(writer(&world, &branch), None);
    world.send(comparison);
    observe_goal_branch(&mut world, &branch);
    assert!(!matches!(live_task(&world, goal.task).phase, tasks::Phase::Held { .. }));
    assert!(!matches!(live_task(&world, sibling).phase, tasks::Phase::Held { .. }));
    assert!(forge_hold(&world, &branch).expect("goal branch hold").drift.is_none());
    finish_siblings(&mut world, &goal);
}

#[test]
fn a_design_answer_before_a_late_merge_record_keeps_the_goals_newer_tip() {
    const FORGE_WRITER: u64 = 1; // The home forge's configured writer.
    // Both ref moves send branch news independently of the held merge answer.
    let (mut world, goal, branch, sibling) = merging_siblings_with_branch_hooks(true);
    let design = world.run_push_edit(&goal, &branch, b"after-merge.md", b"added", FORGE_WRITER);
    super::park_chat(&mut world, &goal);
    for _ in 0..STEPS {
        world.tick();
        if forge_hold(&world, &branch).expect("held goal").design_writers.is_empty() {
            break;
        }
    }
    let hold = forge_hold(&world, &branch).expect("held goal");
    assert!(hold.design_writers.is_empty());
    assert!(hold.drift.is_none());
    world.release_write_answers();
    world.until(Until::Ready);
    observe_goal_branch(&mut world, &branch);
    assert_eq!(branch_tip(&mut world, &branch), design);
    let hold = forge_hold(&world, &branch).expect("held goal");
    assert!(hold.drift.is_none(), "{hold:?}");
    let name = hold.name.clone();
    assert!(world.store.rows.values().any(|row| matches!(row,
        Record::Forge { row } if matches!(row.as_ref(), forge_top::Stored::BranchHead(head)
            if head.name == name && head.commit == translate::commit(design) && head.owned))));
    assert!(!matches!(live_task(&world, goal.task).phase, tasks::Phase::Held { .. }));
    assert!(!matches!(live_task(&world, sibling).phase, tasks::Phase::Held { .. }));
    finish_siblings(&mut world, &goal);
}
