//! Standing roles' raw batches and amendments at the host call boundary.
use super::*;
use jig_domain_core::test_access;
use temper_engine_domain_world::fixtures::{report_delegate, task_amendment};

fn leaf() -> engine::Delegate {
    let mut member = report_delegate(b"Read the examples", Box::new([]));
    member.authority.tools = tasks::Tools(0);
    member
}

fn tracked() -> engine::Delegate {
    let mut member = leaf();
    member.tracked = Some(1);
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

fn person_task(person: u64) -> engine::Delegate {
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
    let mut world = proposing_world();
    // A read-only home gives the raw agent no implicit branch holding.
    fake::grant(&mut world.fake, b"org/repo", 1, raw::Permission::Read);
    fake::grant(&mut world.fake, b"org/repo", 2, raw::Permission::Read);
    let mut world = method_world(world, super::super::METHOD);
    let home = world.root.project_home(PROJECT).expect("adopted home");
    assert!(!home.kinds.push, "read-only home");
    let revision = world.root.project_temper_revision(PROJECT).expect("read home revision");
    assert!(revision.files.iter().any(|file| file.path.as_ref() == WAY_FILE), "{:?}", revision.files);
    worker(&mut world);
    let role = role(&mut world);
    assert_eq!(live_task(&world, role.task).flags.ended_by, tasks::EndedBy::Standing);
    let tasks::Party::Person(person) = live_task(&world, role.task).requester else { panic!("role's person") };
    let person_member = person_task(person);
    let leaf = leaf();
    let mut delegating = leaf.clone();
    delegating.authority.delegation =
        tasks::Delegation { kinds: Box::new([tasks::AuthorityExecutor::Charter(1)]), tasks: 1, depth: 1 };
    let mut change = leaf.clone();
    change.executor = tasks::Executor::Procedure { connector: 1, code: 2 };
    for (call, member) in [(91, tracked()), (93, delegating), (95, change)] {
        let batch = Box::new([person_member.clone(), member]);
        let words = b"a standing role makes work with change and goal";
        refused_tool(&mut world, &role, call, raw(batch.clone()), words);
        refused_tool(&mut world, &role, call + 1, propose(engine::ProposedAction::Batch(batch)), words);
        assert!(live_task(&world, role.task).proposal.is_none(), "the call made no proposal");
    }

    let task = delegated(&mut world, &role, 97, raw(Box::new([person_member])));
    assert_eq!(live_task(&world, task).executor(), tasks::Executor::Person(tasks::PersonAddress::Person(person)));
    let task = delegated(&mut world, &role, 98, raw(Box::new([leaf])));
    assert!(live_task(&world, task).holdings.is_empty());
    assert!(test_access::core(world.root.test_engine()).work(task).is_none());
    let mut edit = task_amendment(None, None, b"Choose the model for this plain task");
    edit.llm = Some(llm_choice(0));
    apply(&mut world, &role, 99, task, edit.clone());
    assert_eq!(live_task(&world, task).llm().cloned(), edit.llm);
    world.oracle_settle();
}

#[test]
fn a_role_without_ways_can_delegate_the_same_tracked_agent() {
    let mut world = world();
    worker(&mut world);
    let role = role(&mut world);
    let task = delegated(&mut world, &role, 91, raw(Box::new([tracked()])));
    let row = live_task(&world, task);
    assert_eq!(row.requester, tasks::Party::Task(role.task));
    assert_eq!(row.tracked, Some(1));
    world.oracle_settle();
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
