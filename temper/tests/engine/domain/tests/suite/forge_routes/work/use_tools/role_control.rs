//! Standing roles' raw batches and amendments at the host call boundary.
use super::*;
use jig_domain_core::test_access;
use temper_engine_domain_translate::CHANGE_CODE;
use temper_engine_domain_world::fixtures::{report_delegate, task_amendment};

const FORGE_CONNECTOR: u16 = 1;
const IMPLEMENTER: u32 = 2;
const PROJECTS_WITHOUT_WAYS: [fn() -> World; 2] = [read_only_stock, no_home];

fn leaf() -> engine::Delegate {
    let mut member = report_delegate(b"Read the examples", Box::new([]));
    member.executor = tasks::Executor::Agent { charter: IMPLEMENTER };
    member.authority.tools = tasks::Tools(0);
    member
}

fn tracked() -> engine::Delegate {
    let mut member = leaf();
    member.tracked = Some(1);
    member
}

fn raw_change() -> engine::Delegate {
    let mut member = leaf();
    member.executor = tasks::Executor::Procedure { connector: FORGE_CONNECTOR, code: CHANGE_CODE };
    member
}

fn proposing_world() -> World {
    let mut defaults = goal_branch::stock_defaults();
    let propose = core::ToolFamilies::JIG.propose.0;
    defaults.rules.ceiling.tools.0 |= propose;
    let policy = &mut defaults.policies.get_mut(&PROJECT).expect("stock project").policy;
    policy.ceiling.tools.0 |= propose;
    policy.roles[0].authority.tools.0 |= propose;
    unadopted_with(&defaults)
}

fn read_only(mut world: World) -> World {
    // A read-only home gives the raw agent no implicit branch holding.
    fake::grant(&mut world.fake, b"org/repo", 1, raw::Permission::Read);
    fake::grant(&mut world.fake, b"org/repo", 2, raw::Permission::Read);
    world
}

fn read_only_stock() -> World {
    adopted(read_only(proposing_world()))
}

fn no_home() -> World {
    let mut world = proposing_world();
    world.declare_settings_kinds();
    world.sign_in();
    world
}

fn batch_role(world: &mut World) -> engine::Assignment {
    worker(world);
    role(world)
}

fn person_task(world: &World, role: &engine::Assignment) -> engine::Delegate {
    let tasks::Party::Person(person) = live_task(world, role.task).requester else { panic!("role's person") };
    let mut member = report_delegate(b"May I continue?", Box::new([]));
    member.executor = tasks::Executor::Person(tasks::PersonAddress::Person(person));
    member.contract = tasks::Contract::Report { words: tasks::REPORT_FLOOR };
    member.authority.tools = tasks::Tools(0);
    member
}

fn raw(batch: Box<[engine::Delegate]>) -> Tool {
    Tool::Delegate { batch }
}

fn propose(action: engine::ProposedAction) -> Tool {
    Tool::Propose { action, reason: b"Please decide".as_slice().into(), as_holder: false }
}

fn refuse_batch(
    world: &mut World,
    role: &engine::Assignment,
    call: u64,
    batch: Box<[engine::Delegate]>,
    ways: &str,
    grant: &str,
) {
    for (number, name, tool) in
        [(call, "delegate", raw(batch.clone())), (call + 1, "propose", propose(engine::ProposedAction::Batch(batch)))]
    {
        let words = format!(
            "{name}: task 2 would be work, which starts in a way; Project 1 offers {ways}; a standing role starts work with start; {grant}"
        );
        refused_tool(world, role, number, tool, words.as_bytes());
        assert_eq!(world.call_errors.last().expect("raw work refused").text.as_ref(), words.as_bytes());
    }
    assert!(live_task(world, role.task).proposal.is_none(), "the call made no proposal");
}

fn make_person_and_leaf(world: &mut World, role: &engine::Assignment, call: u64) -> u64 {
    let person = person_task(world, role);
    let executor = person.executor;
    let task = delegated(world, role, call, raw(Box::new([person])));
    assert_eq!(live_task(world, task).executor(), executor);
    let task = delegated(world, role, call + 1, raw(Box::new([leaf()])));
    assert!(live_task(world, task).holdings.is_empty());
    assert!(test_access::core(world.root.test_engine()).work(task).is_none());
    task
}

fn amend(world: &World, target: u64, amendment: tasks::Amendment) -> Tool {
    Tool::Amend { target, revision: live_task(world, target).revisions.spec, keep_parameters: true, amendment }
}

fn apply(world: &mut World, role: &engine::Assignment, call: u64, target: u64, edit: tasks::Amendment) {
    let tool = amend(world, target, edit);
    let answer = world.scripted_call(role, call, tool);
    assert!(matches!(answer, engine::CallAnswer::Amended { task, .. } if task == target), "{answer:?}");
}

#[test]
fn a_role_with_ways_refuses_whole_raw_work_batches_but_makes_person_tasks_and_leaves() {
    let mut world = method_world(read_only(proposing_world()), super::super::METHOD);
    let home = world.root.project_home(PROJECT).expect("adopted home");
    assert!(!home.kinds.push, "read-only home");
    let revision = world.root.project_temper_revision(PROJECT).expect("read home revision");
    assert!(revision.files.iter().any(|file| file.path.as_ref() == WAY_FILE), "{:?}", revision.files);
    worker(&mut world);
    let role = role_with(&mut world, 151, 190_000, b"Watch\n\nWays: deliver, give\n");
    assert_eq!(live_task(&world, role.task).flags.ended_by, tasks::EndedBy::Standing);
    let person = person_task(&world, &role);
    let mut delegating = leaf();
    delegating.authority.delegation =
        tasks::Delegation { kinds: Box::new([tasks::AuthorityExecutor::Charter(IMPLEMENTER)]), tasks: 1, depth: 1 };
    for (call, member) in [(91, tracked()), (93, delegating), (95, raw_change())] {
        let batch = Box::new([person.clone(), member]);
        refuse_batch(
            &mut world,
            &role,
            call,
            batch,
            "talk, give, grind, deliver, gather",
            "granted ways: deliver, give",
        );
    }

    let task = make_person_and_leaf(&mut world, &role, 97);
    let mut edit = task_amendment(None, None, b"Choose the model for this plain task");
    edit.llm = Some(llm_choice(0));
    apply(&mut world, &role, 99, task, edit.clone());
    assert_eq!(live_task(&world, task).llm().cloned(), edit.llm);
    world.oracle_settle();
}

#[test]
fn a_role_without_ways_refuses_raw_work_batches() {
    for project in PROJECTS_WITHOUT_WAYS {
        let mut world = project();
        let role = batch_role(&mut world);
        let person = person_task(&world, &role);
        for (call, member) in [(91, tracked()), (93, raw_change())] {
            let batch = Box::new([person.clone(), member]);
            refuse_batch(
                &mut world,
                &role,
                call,
                batch,
                "change, goal, milestone",
                "no grant; use the project's default way",
            );
        }
        world.oracle_settle();
    }
}

#[test]
fn a_role_without_ways_still_makes_person_tasks_and_leaves() {
    for project in PROJECTS_WITHOUT_WAYS {
        let mut world = project();
        let role = batch_role(&mut world);
        make_person_and_leaf(&mut world, &role, 91);
        world.oracle_settle();
    }
}

#[test]
fn a_role_amends_only_granted_way_values_and_can_propose_the_rest() {
    let mut world = method_world(proposing_world(), super::super::METHOD);
    worker(&mut world);
    let role = role_with(&mut world, 151, 190_000, b"Watch\n\nWays: deliver\nMay set: llm\n");
    let target = delegated(&mut world, &role, 91, role_goal(named_way(b"deliver")));
    assert_role_work(&world, role.task, target, b"deliver");
    let mut edit = task_amendment(None, None, b"Set the model for the next run");
    edit.llm = Some(llm_choice(0));
    apply(&mut world, &role, 92, target, edit.clone());
    assert_eq!(live_task(&world, target).llm().cloned(), edit.llm);

    let before = live_task(&world, target).clone();
    let mut priority = task_amendment(None, None, b"Move this work up");
    priority.tracked = Some(tasks::Tracking::Tracked { priority: before.tracked.expect("tracked goal") + 1 });
    let direct = amend(&world, target, priority.clone());
    refused_tool(&mut world, &role, 93, direct, b"priority: the standing role's grant");
    let words = &world.call_errors.last().expect("priority refusal").text;
    assert!(skein_lib::bytes::find(words, b"its person may set it or accept it proposed").is_some());
    assert_eq!(live_task(&world, target).tracked, before.tracked);

    let mut authority = before.authority.clone();
    authority.budget.deadline = Some(super::super::CEILING);
    let direct = amend(&world, target, task_amendment(None, Some(authority), b"Name a deadline"));
    refused_tool(&mut world, &role, 94, direct, b"deadline: the standing role's grant");
    assert_eq!(live_task(&world, target).authority.budget.deadline, before.authority.budget.deadline);

    let words = b"Read the second example instead";
    let mut edit = task_amendment(Some(words), Some(before.authority), b"Clarify the task");
    edit.tracked = before.tracked.map(|priority| tasks::Tracking::Tracked { priority });
    apply(&mut world, &role, 95, target, edit);
    let row = live_task(&world, target);
    assert_eq!(row.spec.words.as_ref(), words);
    let proposed =
        propose(engine::ProposedAction::Amend { task: target, revision: row.revisions.spec, amendment: priority });
    let answer = world.scripted_call(&role, 96, proposed);
    let engine::CallAnswer::Proposed { proposal, .. } = answer else { panic!("{answer:?}") };
    let caller = live_task(&world, role.task);
    let tasks::Party::Person(person) = caller.requester else { panic!("role's person") };
    let pending = caller.proposal.as_ref().expect("proposal waits");
    assert_eq!(pending.number, proposal);
    assert!(
        matches!(pending.state, tasks::ProposalState::Pending { holder: tasks::ProposalHolder::Person(holder), .. } if holder == person)
    );
    assert_eq!(live_task(&world, target).tracked, before.tracked);
    world.oracle_settle();
}

#[test]
fn a_role_without_a_grant_cannot_amend_a_way_tasks_llm() {
    let mut world = granted_world(b"grind");
    let role = role(&mut world);
    let target = delegated(&mut world, &role, 91, goal_tool(None, false));
    assert_role_work(&world, role.task, target, b"grind");
    let before = live_task(&world, target).llm().cloned();
    let mut edit = task_amendment(None, None, b"Set the model for the next run");
    edit.llm = Some(llm_choice(0));
    let tool = amend(&world, target, edit);
    refused_tool(&mut world, &role, 92, tool, b"llm: the standing role's grant");
    assert_eq!(live_task(&world, target).llm().cloned(), before);
    world.oracle_settle();
}
