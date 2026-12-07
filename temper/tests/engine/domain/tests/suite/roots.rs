//! Only a start in a way makes work (temper/docs/design/domain/ways/roots.md, 5).
use crate::forge_routes::{assigned_chat, goal_branch::stock_defaults, live_task, work};
use jig_domain_contract::{
    ops::{Act, Actor, Batch, Op, Proposed},
    requests::{ApplicationScope, PartyIntent},
};
use jig_domain_core::{self as core, test_access};
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use skein_lib::{ReplyTo, Token};
use temper_engine_domain::{self as engine, CallAnswer, Tool};
use temper_engine_domain_translate::CHANGE_CODE;
use temper_engine_domain_world::{fixtures::report_delegate, forge_routes::World};
use work::use_tools::{assigned, delegated, refused_tool, worker};

mod budgets;
mod chat_models;

const PROJECT: u32 = 1;
const FORGE: u16 = 1;
const BOUND: usize = 256;
const SPEND: u64 = 190_000;
const CHATS: [u32; 2] = [1, 5];
const TRIAGER: u32 = 14;
const IMPLEMENTER: u32 = 2;
const WORDS: &[u8] = b"Read the examples";
const STARTS: &str = "change, goal, milestone";

fn defaults() -> core::settings::Defaults {
    let mut defaults = stock_defaults();
    let families = core::ToolFamilies::JIG;
    // Expose the two raw tools to the tested callers, including Ask temper's charter.
    let tools = families.delegate.0 | families.propose.0;
    for charter in &mut defaults.charters {
        if [11, TRIAGER, 17].contains(&charter.number) {
            charter.policy.tools.0 |= tools;
        }
    }
    defaults.rules.ceiling.tools.0 |= tools;
    let project = defaults.policies.get_mut(&PROJECT).expect("stock project");
    project.policy.ceiling.tools.0 |= tools;
    project.policy.roles[0].authority.tools.0 |= tools;
    defaults
}

fn signed_world(defaults: &core::settings::Defaults) -> World {
    let mut world = work::unadopted_with(defaults);
    world.declare_settings_kinds();
    world.sign_in();
    name_project(&mut world);
    world
}

fn client_act(world: &mut World, key: u8, op: Op) -> people::Reply {
    let before = world.web_replies.len();
    world.send(engine::Event::Party(engine::PartyInput::Act {
        act: Box::new(Act::one(
            Actor::Party {
                reply: ReplyTo::new(Token::new(u64::from(key))),
                sign_in: world.signed_in.expect("owner's sign-in"),
                key: [key; 16],
            },
            ApplicationScope::Project(PROJECT),
            op,
        )),
        carrying: None,
        models: Box::new([]),
        kinds: Box::new([]),
    }));
    for _ in 0..BOUND {
        if let Some(reply) = world.web_replies.get(before) {
            return reply.clone();
        }
        world.tick();
    }
    panic!("party act {key} did not answer");
}

fn name_project(world: &mut World) {
    let reply = client_act(world, 89, Op::Rename { name: "acme".into() });
    assert!(matches!(reply, people::Reply::Outcome(people::Outcome::Renamed { .. })), "{reply:?}");
}

fn member(intent: PartyIntent) -> people::Member {
    let Some(Op::Create { batch: Batch::People(batch) }) = intent.ops.into_boxed().into_iter().next() else {
        panic!("a creation batch")
    };
    let [member] = *Box::<[people::Member; 1]>::try_from(batch).expect("one member");
    member
}

fn chat(world: &World, defaults: &core::settings::Defaults, template_number: u32) -> people::Member {
    let mut member = member(world.chat(PROJECT, WORDS));
    let template = defaults.templates.iter().find(|row| row.number == template_number).expect("chat template");
    let people::TemplateExecutor::Charter(charter) = template.executor else { panic!("chat charter") };
    assert!(member.flags.conversation && template.flags.conversation);
    member.executor = people::TaskExecutor::Agent { charter };
    member.budget = people::Budget::Named;
    member.authority.spend = SPEND;
    member
}

fn leaf(world: &World) -> people::Member {
    let mut member = member(world.chat(PROJECT, WORDS));
    member.executor = people::TaskExecutor::Agent { charter: IMPLEMENTER };
    member.flags = people::Flags::PLAIN;
    member.authority.delegation = people::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 };
    member.authority.tools = 0;
    member.authority.grants = Box::new([]);
    member.authority.spend = 0;
    member.budget = people::Budget::Named;
    member
}

fn need(world: &World) -> people::Member {
    let mut member = leaf(world);
    member.executor = people::TaskExecutor::Person(people::PersonAddress::Role(0));
    member.parameters = Box::new([
        people::Parameter::Bytes { name: 1, value: b"yes".as_slice().into() },
        people::Parameter::Bytes { name: 2, value: b"no".as_slice().into() },
    ]);
    member.contract = people::Contract::Verdict {
        choices: [1, 2]
            .map(|code| people::Verdict { code, words: tasks::REPORT_FLOOR, followups: 0, fields: Box::new([]) })
            .into(),
    };
    member
}

fn tasks_made(world: &World) -> usize {
    world
        .store
        .rows
        .keys()
        .filter(|key| matches!(key, engine::Key::Core(core::Key::Tasks(tasks::Key::Live(_) | tasks::Key::Ended(_)))))
        .count()
}

#[test]
fn a_party_batch_cannot_make_or_propose_a_root_of_work() {
    let defaults = defaults();
    let mut world = signed_world(&defaults);
    let goal = defaults.templates.iter().find(|row| row.number == 2).expect("goal template");
    let mile = defaults.templates.iter().find(|row| row.number == 8).expect("milestone template");
    let mut tracked = leaf(&world);
    tracked.tracked = goal.tracked;
    tracked.label = goal.label;
    tracked.flags.listed = goal.flags.listed;
    let mut gathering = tracked.clone();
    gathering.executor = people::TaskExecutor::Procedure { connector: core::RECURRING, code: core::GATHERING };
    gathering.flags.ended_by = people::EndedBy::Requester;
    gathering.label = mile.label;
    let mut change = leaf(&world);
    change.executor = people::TaskExecutor::Procedure { connector: FORGE, code: CHANGE_CODE };
    let mut delegating = leaf(&world);
    delegating.authority.delegation =
        people::Delegation { kinds: Box::new([people::Executor::Charter(IMPLEMENTER)]), tasks: 1, depth: 1 };
    let before = tasks_made(&world);
    for (key, root) in [(91, tracked), (93, gathering), (95, change), (97, delegating)] {
        let create = Op::Create { batch: Batch::People(Box::new([root.clone()])) };
        let propose = Op::Propose {
            proposed: Proposed::Batch(Batch::People(Box::new([need(&world), root]))),
            reason: b"Please decide".as_slice().into(),
            as_holder: false,
        };
        for (at, op) in [(1, create), (2, propose)] {
            let reply = client_act(&mut world, key + at - 1, op);
            let expected = format!("task {at} would be a root of work, which starts in a way; acme offers {STARTS}");
            assert_eq!(reply, people::Reply::Refused(people::Refusal::Recipe { words: expected.into_bytes().into() }));
            assert_eq!(tasks_made(&world), before);
        }
    }
    world.oracle_settle();
}

#[test]
fn a_party_can_still_make_chats_a_standing_role_a_need_and_a_leaf() {
    let defaults = defaults();
    let mut world = signed_world(&defaults);
    let role = member(world.standing(PROJECT, TRIAGER, SPEND, b"Watch the project"));
    for (key, member) in [
        (91, chat(&world, &defaults, 1)),
        (92, chat(&world, &defaults, 5)),
        (93, role),
        (94, need(&world)),
        (95, leaf(&world)),
    ] {
        let flags = member.flags;
        let reply = client_act(&mut world, key, Op::Create { batch: Batch::People(Box::new([member])) });
        let people::Reply::Outcome(people::Outcome::Created { first, last, .. }) = reply else {
            panic!("creation {key}: {reply:?}")
        };
        assert_eq!(first, last);
        let row = live_task(&world, first);
        assert_eq!(row.flags.conversation, flags.conversation);
        assert_eq!(row.flags.ended_by == tasks::EndedBy::Standing, flags.ended_by == people::EndedBy::Standing);
        assert_eq!(row.work, 0);
    }
    world.oracle_settle();
}

fn raw_leaf() -> engine::Delegate {
    let mut member = report_delegate(WORDS, Box::new([]));
    member.executor = tasks::Executor::Agent { charter: IMPLEMENTER };
    member.authority.tools = tasks::Tools(0);
    member
}

fn raw_change() -> engine::Delegate {
    let mut member = raw_leaf();
    member.executor = tasks::Executor::Procedure { connector: FORGE, code: CHANGE_CODE };
    member
}

fn delegate(member: engine::Delegate) -> Tool {
    Tool::Delegate { batch: Box::new([member]) }
}

fn propose(member: engine::Delegate) -> Tool {
    Tool::Propose {
        action: engine::ProposedAction::Batch(Box::new([member])),
        reason: b"Please decide".as_slice().into(),
        as_holder: false,
    }
}

fn check_error(world: &mut World, run: &engine::Assignment, call: u64, tool: Tool, expected: &str) {
    refused_tool(world, run, call, tool, expected.as_bytes());
    assert_eq!(world.call_errors.last().expect("tool refused").text.as_ref(), expected.as_bytes());
    assert!(live_task(world, run.task).proposal.is_none());
}

fn raw_chat_work_refused(world: &mut World, run: &engine::Assignment) {
    let mut tracked = raw_leaf();
    tracked.tracked = Some(1);
    for (call, member) in [(91, raw_change()), (93, tracked)] {
        for (offset, name, tool) in [(0, "delegate", delegate(member.clone())), (1, "propose", propose(member))] {
            let expected = format!("{name}: task 1 would be work, which starts in a way; acme offers {STARTS}");
            check_error(world, run, call + offset, tool, &expected);
        }
    }
}

#[test]
fn chats_refuse_raw_work_but_delegate_and_propose_a_leaf() {
    let defaults = defaults();
    for template in CHATS {
        let mut world = signed_world(&defaults);
        worker(&mut world);
        let chat = chat(&world, &defaults, template);
        let run = assigned_chat(
            &mut world,
            90,
            PartyIntent::one(ApplicationScope::Project(PROJECT), Op::Create { batch: Batch::People(Box::new([chat])) }),
        );
        raw_chat_work_refused(&mut world, &run);
        let leaf = delegated(&mut world, &run, 95, delegate(raw_leaf()));
        assert!(live_task(&world, leaf).holdings.is_empty());
        let answer = world.scripted_call(&run, 96, propose(raw_leaf()));
        let CallAnswer::Proposed { proposal, .. } = answer else { panic!("{answer:?}") };
        let reply = client_act(
            &mut world,
            97,
            Op::DecideProposal {
                proposer: people::Proposer::Task(run.task),
                proposal,
                decision: people::ProposalDecision::Accept,
                running: None,
            },
        );
        assert!(
            matches!(
                reply,
                people::Reply::Outcome(people::Outcome::ProposalDecided {
                    choice: people::ProposalChoice::Accepted,
                    ..
                })
            ),
            "{reply:?}"
        );
        let children = &live_task(&world, run.task).delegates;
        assert_eq!(children.len(), 2);
        for &task in children {
            let row = live_task(&world, task);
            assert_eq!(row.work, 0);
            assert!(row.holdings.is_empty());
        }
        world.oracle_settle();
    }
}

#[test]
fn a_started_chats_charter_recipe_is_not_work() {
    let mut world = work::method_world(work::unadopted_with(&defaults()), &[]);
    name_project(&mut world);
    worker(&mut world);
    let answer = work::begin_chat(
        &mut world,
        90,
        engine::StartChat {
            project: PROJECT,
            words: WORDS.into(),
            budget: Some(tasks::TemplateBudget::Amount(SPEND)),
            deadline: None,
            llm: None,
            after: Box::new([]),
        },
    );
    let (task, _, _) = work::started(answer, b"chat");
    assert!(test_access::core(world.root.test_engine()).work(task).is_some());
    let run = assigned(&mut world, task);
    raw_chat_work_refused(&mut world, &run);
    world.oracle_settle();
}

#[test]
fn a_roles_raw_batch_and_start_refusals_name_its_granted_ways() {
    let mut world = signed_world(&defaults());
    worker(&mut world);
    let role = world.standing(PROJECT, TRIAGER, SPEND, b"Watch the project\n\nWays: change, milestone\n");
    let run = assigned_chat(&mut world, 90, role);
    for (call, name, tool) in [(91, "delegate", delegate(raw_change())), (92, "propose", propose(raw_change()))] {
        check_error(
            &mut world,
            &run,
            call,
            tool,
            &format!(
                "{name}: task 1 would be work, which starts in a way; acme offers {STARTS}; a standing role starts work with start; granted ways: change, milestone"
            ),
        );
    }
    let mut call = engine::ChangeCall::words(WORDS.into(), None);
    call.work.way = Some(b"goal".as_slice().into());
    check_error(
        &mut world,
        &run,
        93,
        Tool::Start { batch: Box::new([engine::StartCall { wake_mark: false, call, advisor: None, agree: None }]) },
        "way `goal` is not in the grant; granted ways: change, milestone; the standing role asks its person to decide or start the work",
    );
    world.oracle_settle();
}

#[test]
fn starts_in_stock_ways_keep_their_root_recipes() {
    let mut world = work::world();
    for (key, name) in [(151, b"change".as_slice()), (152, b"goal"), (153, b"milestone")] {
        let (task, _, _) = work::started(work::start(&mut world, key, work::call(Some(name))), name);
        let recipes = test_access::core(world.root.test_engine()).work(task).expect("kept recipes");
        let row = live_task(&world, task);
        assert_eq!(recipes.name.as_ref(), name);
        assert_eq!(row.work, task);
        assert!(row.recipe.as_deref().and_then(|name| recipes.named(name)).is_some());
    }
    world.oracle_settle();
}

#[test]
fn handing_in_code_keeps_the_way_at_every_door_and_raw_creation_still_refuses() {
    use crate::forge_routes::written;
    use temper_engine_domain::ways::work::WorkFrom;
    use temper_engine_domain_forge as forge;
    use temper_engine_domain_world::starting::application;

    // Three changes beside the person's and chat's refs.
    let mut world = written::write_world(&[], Some(12));
    name_project(&mut world);
    let mut raw = leaf(&world);
    raw.executor = people::TaskExecutor::Procedure { connector: FORGE, code: CHANGE_CODE };
    let before = tasks_made(&world);
    assert_eq!(
        client_act(&mut world, 150, Op::Create { batch: Batch::People(Box::new([raw])) }),
        people::Reply::Refused(people::Refusal::Recipe {
            words: format!("task 1 would be a root of work, which starts in a way; acme offers {STARTS}")
                .into_bytes()
                .into_boxed_slice(),
        }),
    );
    assert_eq!(tasks_made(&world), before);

    let branch = b"docs/person";
    let base = world.main_tip();
    work::push_source(&mut world, branch, base);
    let mut call = work::call(None);
    call.from = Some(WorkFrom { branch: branch.as_slice().into(), at: None });
    let (pushed, _, _) = work::started(work::start(&mut world, 151, call), b"land");

    worker(&mut world);
    let (chat, _, _) = work::started(work::begin_chat(&mut world, 152, work::copies::chat_request()), b"chat");
    let run = assigned(&mut world, chat);
    let offer = work::copies::offer_for_test(&mut world, &run, b"land", b"Fix the example");
    let accepted = application(
        &mut world,
        153,
        153,
        engine::Application::AcceptOffer(forge::AcceptOffer {
            project: PROJECT,
            task: chat,
            offer,
            budget: forge::OpenBudget::Amount(SPEND),
        }),
    );
    let engine::ApplicationAnswer::Adopt(forge::ApplicationOutcome::OfferLanding { task: accepted }) = accepted else {
        panic!("chat offer: {accepted:?}");
    };

    let saved = written::open(&written::apply(&mut world, 154, &written::first()));
    for (task, source_parameter) in [(pushed, 19), (accepted, 19), (saved, 24)] {
        let recipes = test_access::core(world.root.test_engine()).work(task).expect("kept recipes");
        let row = live_task(&world, task);
        assert_eq!(recipes.name.as_ref(), b"land");
        assert_eq!(row.work, task);
        assert_eq!(row.recipe.as_deref(), Some(b"land".as_slice()));
        assert!(recipes.named(b"land").is_some());
        assert!(row.spec.parameters.iter().any(|value| matches!(value,
            tasks::Parameter::Bytes { name, .. } if *name == source_parameter
        )));
    }
    world.close();
}

#[test]
fn root_work_refusals_list_delegate_exits_taking_diff() {
    let mut world = work::delegate_diff_ways(work::unadopted_with(&defaults()), work::DELEGATE_DIFF_OFFER);
    name_project(&mut world);
    let mut raw = leaf(&world);
    raw.executor = people::TaskExecutor::Procedure { connector: FORGE, code: CHANGE_CODE };
    assert_eq!(
        client_act(&mut world, 151, Op::Create { batch: Batch::People(Box::new([raw])) }),
        people::Reply::Refused(people::Refusal::Recipe {
            words: b"task 1 would be a root of work, which starts in a way; acme offers goal, milestone"
                .as_slice()
                .into(),
        }),
    );
    world.close();
}

#[test]
fn a_role_defaults_to_a_granted_delegate_exit_taking_diff() {
    let mut world = work::delegate_diff_ways(work::unadopted_with(&defaults()), work::DELEGATE_DIFF_OFFER);
    worker(&mut world);
    let role = world.standing(PROJECT, TRIAGER, SPEND, b"Watch the project\n\nWays: land, goal, milestone\n");
    let run = assigned_chat(&mut world, 90, role);
    let call = engine::ChangeCall::words(WORDS.into(), None);
    let tool =
        Tool::Start { batch: Box::new([engine::StartCall { wake_mark: false, call, advisor: None, agree: None }]) };
    let task = delegated(&mut world, &run, 91, tool);
    let recipes = test_access::core(world.root.test_engine()).work(task).expect("the work's recipes");
    assert_eq!(recipes.name.as_ref(), b"goal");
    assert!(world.store.change(task).is_none());
    world.close();
}

#[test]
fn a_project_without_a_startable_way_names_its_own_offers() {
    let mut world = work::method_world(
        work::unadopted_with(&defaults()),
        &[
            (b".temper/ways.toml", b"offer = ['land']\n"),
            (b".temper/ways/land.toml", temper_protocol_temper_dir::STOCK_LAND.text),
        ],
    );
    name_project(&mut world);
    for (key, way, why) in [
        (151, None, "no default way in acme; it offers land"),
        (152, Some(b"fast".as_slice()), "way `fast` isn't offered in acme; it offers land"),
        (153, Some(b"land".as_slice()), "way `land` lands code you hand in: give --from BRANCH"),
    ] {
        work::exact_refusal(work::start(&mut world, key, work::call(way)), why);
    }
    // With this writable home, the otherwise bare agent takes an implicit branch holding.
    let agent = leaf(&world);
    let reply = client_act(&mut world, 154, Op::Create { batch: Batch::People(Box::new([agent])) });
    assert_eq!(
        reply,
        people::Reply::Refused(people::Refusal::Recipe {
            words: b"task 1 would be a root of work, which starts in a way; acme offers land".as_slice().into(),
        })
    );
    world.oracle_settle();
}

#[test]
fn a_coordinators_raw_delegate_is_still_checked_along_its_way_edge() {
    const WAY: &[u8] = br"
headline = 'Coordinate'
start = 'outer'
[tasks.outer]
executor = { agent = 'goal' }
tracked = true
holds = ['branch']
delegates = { read = {} }
[tasks.read]
executor = { agent = 'goal' }
tracked = true
";
    let mut world = work::method_world(
        work::unadopted_with(&defaults()),
        &[
            (b".temper/ways.toml", b"offer = ['coordinate']\n"),
            (b".temper/ways/coordinate.toml", WAY),
            (b".temper/charters/goal.md", b"+++\nsettings = 'goal'\n+++\nPlan and delegate.\n"),
        ],
    );
    worker(&mut world);
    let mut call = work::call(Some(b"coordinate"));
    call.values.budget = Some(tasks::TemplateBudget::Amount(SPEND));
    let (task, _, _) = work::started(work::start(&mut world, 90, call), b"coordinate");
    let run = assigned(&mut world, task);
    let recipes = test_access::core(world.root.test_engine()).work(task).expect("coordinator's recipes");
    let recipe = recipes.named(b"read").expect("delegated recipe");
    let mut member = raw_leaf();
    member.executor = live_task(&world, task).executor();
    member.charter = recipe.charter_ref(&recipes.name);
    member.recipe = Some(recipe.name.clone());
    member.contract = recipe.template.contract.clone();
    member.flags = recipe.template.flags;
    member.label = recipe.template.label;
    member.tracked = recipe.template.tracked;
    member.authority.budget.spend = 10_000;
    let child = delegated(&mut world, &run, 91, delegate(member));
    let row = live_task(&world, child);
    assert_eq!(
        (row.work, row.requester, row.recipe.as_deref()),
        (task, tasks::Party::Task(task), Some(b"read".as_slice()))
    );
    world.oracle_settle();
}
