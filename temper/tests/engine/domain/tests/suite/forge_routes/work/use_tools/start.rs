//! The start tool uses the role's grant or the calling task's held recipe edges.
use super::*;
use engine::StartCall;

fn start_call(call: ChangeCall) -> StartCall {
    StartCall { wake_mark: false, call, advisor: None, agree: None }
}

fn start_one(call: StartCall) -> Tool {
    Tool::Start { batch: Box::new([call]) }
}

#[test]
fn start_can_delegate_with_nothing_to_share_when_budgets_are_off() {
    let (mut world, run) = crate::forge_routes::change_tool::short_running_goal();
    let tool = start_one(start_recipe(Some(b"report")));
    let answer = world.scripted_call(&run, 93, tool.clone());
    assert!(
        matches!(answer, engine::CallAnswer::DelegationRefused(ref problem) if problem.why == tasks::Refusal::Funding),
        "{answer:?}"
    );

    crate::forge_routes::budgets_off(&mut world, 94);
    crate::forge_routes::change_tool::reserve_with_report(&mut world, &run, 95, 1);
    let numbers = live_task(&world, run.task).numbers;
    assert!(numbers.reserved + numbers.spent + numbers.spent_below > numbers.budget);
    let task = delegated(&mut world, &run, 96, tool);
    let row = live_task(&world, task);
    assert_eq!(row.requester, tasks::Party::Task(run.task));
    assert_eq!(row.numbers.budget, 0);
    world.close();
}

#[test]
fn a_marked_start_result_wakes_the_parked_goal_before_its_last_change() {
    use crate::forge_routes::{goal_closer, landing, park_after_turn};
    let (mut world, goal, branch) = goal_closer::goal_world(false, true);
    let input = smith_domain_run::HostInput::attested(
        br#"{"batch":[
        {"words":"Unmarked change"},{"words":"Marked change","wake":true},{"words":"Still running"}
    ]}"#
        .as_slice()
        .into(),
    )
    .unwrap();
    let name = smith_domain_run::CallName { activation: goal.attempt, completion: 1, position: 0 };
    let temper_engine_smith::Decoded::Call(call) = temper_engine_smith::call(name, b"start", &input).unwrap() else {
        panic!("start needs admission")
    };
    let engine::CallAnswer::Delegated(made) = world.scripted_call(&goal, 91, call.tool) else {
        panic!("goal starts all three changes")
    };
    let [unmarked, marked, sibling] = made.as_ref() else { panic!("three changes") };
    let (unmarked, marked, sibling) = (unmarked.task, marked.task, sibling.task);
    assert!(!live_task(&world, unmarked).wake_mark);
    assert!(live_task(&world, marked).wake_mark);
    assert!(!live_task(&world, sibling).wake_mark);
    let first = goal_closer::producer_for(&mut world, unmarked);
    let second = goal_closer::producer_for(&mut world, marked);
    let turns = live_task(&world, goal.task).turn();
    park_after_turn(&mut world, &goal, None, turns);
    world.until(Until::Ready);
    assert!(matches!(live_task(&world, goal.task).phase, tasks::Phase::Active(tasks::Active::Idle)));
    let after_parking = world.assigned.len();
    goal_closer::produce(&mut world, unmarked, &branch, &first, b"unmarked", b"Unmarked result");
    world.until(Until::Ready);
    assert!(matches!(landing::task_row(&world, unmarked).unwrap().phase, tasks::Phase::Ended(tasks::Ending::Done(_))));
    assert!(world.assigned[after_parking..].iter().all(|run| run.task != goal.task));
    assert!(matches!(live_task(&world, goal.task).phase, tasks::Phase::Active(tasks::Active::Idle)));
    goal_closer::produce(&mut world, marked, &branch, &second, b"marked", b"Marked result");
    world.until(Until::Ready);
    assert!(matches!(landing::task_row(&world, marked).unwrap().phase, tasks::Phase::Ended(tasks::Ending::Done(_))));
    assert!(!matches!(live_task(&world, sibling).phase, tasks::Phase::Ended(_)));
    let woken =
        world.assigned[after_parking..].iter().find(|run| run.task == goal.task).expect("marked result wakes goal");
    assert!(
        woken.messages.iter().any(|message| matches!(message.kind, tasks::MessageKind::Result(_))
            && message.from == tasks::Party::Task(marked))
    );
    world.close();
}

#[test]
fn a_v26_message_deferral_reaches_jigs_instant_refusal() {
    use temper_engine_domain_world::host_tool::forge_host_tool_for_contract;
    let (mut world, goal) = nested_with(EDGES, None);
    let child = delegated(&mut world, &goal, 91, start_one(start_recipe(Some(b"survey"))));
    let asker = assigned(&mut world, child);
    let engine::CallAnswer::Sent { message, .. } = world.scripted_call(
        &asker,
        92,
        Tool::Message {
            target: goal.task,
            form: engine::MessageForm::Question,
            words: b"What next?".as_slice().into(),
        },
    ) else {
        panic!("the goal holds its delegate's question")
    };
    world.scripted_read_inbox(&goal);
    let input = format!(
        r#"{{"target":{child},"form":"defer","question":{message},"words":"Waiting.","until":{{"at":18446744073709551615}}}}"#
    );
    let (words, error) = forge_host_tool_for_contract(&mut world, &goal, 20, b"message", input.as_bytes(), 26);
    assert!(error);
    assert_eq!(words.as_ref(), b"Refused: until at: a deferral waits for an answer or a task's end, never a time");
    world.close();
}

fn start_way(work: RoleWork) -> StartCall {
    start_call(ChangeCall { work, ..ChangeCall::words(WORDS.into(), None) })
}

fn start_recipe(recipe: Option<&[u8]>) -> StartCall {
    start_call(ChangeCall { recipe: recipe.map(Box::from), ..ChangeCall::words(WORDS.into(), None) })
}

#[test]
fn start_uses_the_grant_default_and_checks_role_values() {
    let mut world = granted_world(b"grind");
    let role = role_with(
        &mut world,
        151,
        190_000,
        b"Watch\n\nWays: goal, change\nMay set: ci, priority, deadline, producer\n",
    );
    let none = role_with(&mut world, 152, 60_000, b"Watch without a grant");
    let value_role =
        role_with(&mut world, 153, 170_000, b"Watch\n\nWays: goal, change\nMay set: ci, priority, deadline\n");
    for (number, way, expected) in [
        (91, Some(b"goal".as_slice()), b"goal".as_slice()),
        (92, Some(b"change".as_slice()), b"change".as_slice()),
        (93, None, b"goal".as_slice()),
    ] {
        let work = RoleWork { way: way.map(Box::from), ..RoleWork::default() };
        let task = delegated(&mut world, &role, number, start_one(start_way(work)));
        assert_role_work(&world, role.task, task, expected);
    }

    let mut wrong = start_way(named_way(b"goal"));
    wrong.call.producer = Some(2);
    role_refused(
        &mut world,
        &role,
        94,
        start_one(wrong),
        b"producer: way `goal` starts with an agent; only a change takes a producer",
    );
    role_refused(
        &mut world,
        &none,
        97,
        start_one(start_way(named_way(b"goal"))),
        b"way: this standing role has no grant",
    );
    let default = delegated(&mut world, &none, 98, start_one(start_way(RoleWork::default())));
    assert_role_work(&world, none.task, default, b"grind");

    let priority = 17;
    let deadline = Duration::from_secs(300);
    let ask = RoleWork { priority: Some(priority), deadline: Some(deadline), ..named_way(b"goal") };
    let at = jig_domain_core::authority::deadline_after(world.env.wall, deadline);
    let task = delegated(&mut world, &value_role, 99, start_one(start_way(ask)));
    assert_role_work(&world, value_role.task, task, b"goal");
    let row = live_task(&world, task);
    assert_eq!(row.tracked, Some(priority));
    assert_eq!(row.authority.budget.deadline, Some(at));
    let at = jig_domain_core::authority::deadline_after(world.env.wall, deadline);
    let values =
        RoleWork { ci: Some(false), priority: Some(priority), deadline: Some(deadline), ..named_way(b"change") };
    let task = delegated(&mut world, &value_role, 101, start_one(start_way(values)));
    assert_role_work(&world, value_role.task, task, b"change");
    let change = live_task(&world, task);
    assert_eq!(change.authority.budget.deadline, Some(at));
    let parameters = &change.spec.parameters;
    let terms = temper_protocol_temper_dir::read_change(bytes_parameter(parameters, forge_top::WAY_CHANGE)).unwrap();
    assert!(!terms.landing.ci);
    assert_eq!(terms.priority, Some(priority));
    for (number, work, why) in [
        (102, RoleWork { ci: Some(true), ..RoleWork::default() }, b"ci: the grant does not give this value".as_slice()),
        (
            103,
            RoleWork { priority: Some(priority), ..RoleWork::default() },
            b"priority: the grant does not give this value",
        ),
        (
            104,
            RoleWork { deadline: Some(deadline), ..RoleWork::default() },
            b"deadline: the grant does not give this value",
        ),
    ] {
        role_refused(&mut world, &none, number, start_one(start_way(work)), why);
    }
    let mut into = start_way(RoleWork::default());
    into.call.work.into = Some(812);
    for (number, input, why) in [
        (105, into, b"into: adding to task 812's work is its person's; ask your person to add it with `temper ctl work start --into 812`".as_slice()),
        (106, start_recipe(Some(b"fix")), b"recipe: a standing role is in no work; omit recipe and use way"),
        (107, StartCall { advisor: Some(true), ..start_recipe(None) }, b"advisor: a standing role is in no work; omit advisor and use way"),
        (108, StartCall { agree: Some(true), ..start_recipe(None) }, b"agree: a standing role is in no work; omit agree and use way"),
    ] {
        refused_tool(&mut world, &value_role, number, start_one(input), why);
        if number == 105 {
            assert_eq!(world.call_errors.last().unwrap().text.as_ref(), why);
        }
    }
    world.oracle_settle();
}

const EDGES: &[u8] = br#"
headline = "Coordinate"
start = "outer"
[tasks.outer]
executor = { agent = "goal" }
tracked = true
holds = ["branch"]
delegates = { fix = {}, survey = {} }
[tasks.fix]
executor = "change"
into = "parent"
producer = "build"
[tasks.build]
executor = { agent = "implementer" }
contract = "change"
[tasks.survey]
executor = { agent = "careful" }
"#;

#[test]
fn a_starts_batch_warns_once_after_the_tasks() {
    let (mut world, run) = nested();
    let batch = [b"other".as_slice(), b"other"].map(|recipe| {
        let mut start = start_recipe(Some(recipe));
        start.call.questions_ignored = true;
        start
    });
    let result = world.scripted_call(&run, 91, Tool::Start { batch: Box::new(batch) });
    let engine::CallAnswer::Delegated(tasks) = result else { panic!("start batch: {result:?}") };
    assert_eq!(tasks.len(), 2);
    assert_eq!(
        world.call_notices.last().expect("start notice").as_ref(),
        b"Ignored questions: questions always go up."
    );
    for task in tasks {
        assert_eq!(questions::row(&world, task.task).questions.route, temper_engine_domain_forge_change::Route::Up);
    }
    world.oracle_settle();
}

#[test]
fn start_resolves_all_held_edges_before_admitting_its_mixed_batch() {
    let (mut world, run) = nested_with(EDGES, None);
    assert!(run.in_work);
    let fix = start_recipe(Some(b"fix"));
    let survey = start_recipe(Some(b"survey"));
    let mut wrong = survey.clone();
    wrong.call.producer = Some(1);
    let ambiguity = b"in way `nest`, name one of the recipes this task can start: fix, survey";
    for (number, tool, why) in [
        (91, start_one(start_recipe(None)), ambiguity.as_slice()),
        (92, start_one(start_recipe(Some(b"build"))), ambiguity),
        (
            93,
            Tool::Start { batch: Box::new([fix.clone(), wrong]) },
            b"producer: recipe `survey` is an agent; only a change takes producer",
        ),
        (
            94,
            start_one(StartCall { agree: Some(true), ..fix.clone() }),
            b"agree: recipe `fix` is a change; only an agent takes agree",
        ),
        (
            95,
            start_one(start_way(named_way(b"change"))),
            b"way: a standing role starts a way with this member; a person starts one with temper ctl",
        ),
        (96, start_one(StartCall { advisor: Some(true), ..survey.clone() }), b"an advisor is a leaf: omit recipe"),
    ] {
        refused_tool(&mut world, &run, number, tool, why);
    }
    let first = delegated(&mut world, &run, 97, start_one(fix.clone()));
    let second = delegated(&mut world, &run, 98, start_one(StartCall { agree: Some(true), ..survey.clone() }));
    assert_eq!(live_task(&world, first).recipe.as_deref(), Some(b"fix".as_slice()));
    let asked = live_task(&world, second);
    assert_eq!(asked.recipe.as_deref(), Some(b"survey".as_slice()));
    assert!(asked.spec.asks);
    assert!(asked.spec.words.ends_with(temper_client_protocol_wire::GOAL_AGREED));
    let answer = world.scripted_call(&run, 99, Tool::Start { batch: Box::new([fix, survey]) });
    let engine::CallAnswer::Delegated(tasks) = answer else { panic!("mixed batch: {answer:?}") };
    let [fix, survey] = tasks.as_ref() else { panic!("two tasks in call order") };
    let a = live_task(&world, fix.task);
    let b = live_task(&world, survey.task);
    assert_eq!(a.recipe.as_deref(), Some(b"fix".as_slice()));
    assert_eq!(b.recipe.as_deref(), Some(b"survey".as_slice()));
    let branch = run.workspace.repositories.first().expect("outer holds its branch").push.as_deref().expect("branch");
    assert_eq!(bytes_parameter(&a.spec.parameters, 2), branch);
    assert_eq!(a.numbers.budget, b.numbers.budget);
    let advisor = delegated(&mut world, &run, 100, start_one(StartCall { advisor: Some(true), ..start_recipe(None) }));
    let leaf = live_task(&world, advisor);
    assert_eq!(leaf.tracked, None);
    assert!(leaf.recipe.is_none());
    assert_eq!(leaf.authority.tools.0, jig_domain_core::ToolFamilies::JIG.read.0);
    assert_eq!(leaf.authority.delegation.depth, 0);
    assert!(leaf.authority.delegation.kinds.is_empty());
    world.oracle_settle();
}

#[test]
fn start_makes_a_person_recipe_and_refuses_a_run_without_a_way() {
    let person_way = String::from_utf8(EDGES.into())
        .unwrap()
        .replace("delegates = { fix = {}, survey = {} }", "delegates = { ask = {} }")
        + "\n[tasks.ask]\nexecutor = 'person'\n";
    let (mut world, run) = nested_with(person_way.as_bytes(), None);
    let person = delegated(&mut world, &run, 91, start_one(start_recipe(None)));
    assert_eq!(live_task(&world, person).recipe.as_deref(), Some(b"ask".as_slice()));
    assert!(matches!(live_task(&world, person).executor(), tasks::Executor::Person(_)));
    world.oracle_settle();

    let mut plain = super::world();
    worker(&mut plain);
    let role = role(&mut plain);
    let change = delegated(&mut plain, &role, 91, start_one(start_way(RoleWork::default())));
    assert_role_work(&plain, role.task, change, b"change");
    let default = delegated(&mut plain, &role, 92, goal_tool(None, false));
    assert_role_work(&plain, role.task, default, b"change");
    let (chat, _, _) = started(begin_chat(&mut plain, 152, copies::chat_request()), b"chat");
    let chat = assigned(&mut plain, chat);
    assert!(!chat.in_work);
    refused_tool(
        &mut plain,
        &chat,
        93,
        start_one(start_recipe(None)),
        b"start: this task is no standing role and has no work with a way",
    );
    plain.oracle_settle();
}
