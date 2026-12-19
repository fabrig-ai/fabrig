//! A goal holds its own branch through the root, core and independent forge.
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
