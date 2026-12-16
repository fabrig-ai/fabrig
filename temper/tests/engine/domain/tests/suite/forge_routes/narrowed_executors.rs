//! Live tasks keep their stored kinds but compose within current ceilings (jig/docs/design/domain/authority.md, 6).
use super::catch_up;
use super::goal_branch::branch_tip;
use super::goal_closer::{close_job, finish_close, wait_ended, wait_landing};
use super::*;
use super::{goal_closes, goal_landing, milestones, reviews, work};
use jig_domain_core::settings as s;
use temper_engine_domain_forge_change::State;
use temper_engine_domain_world::kinds;

// Stock standing-role charter; the way's agent, producer and jobs do not use it.
const UNUSED: u32 = 13;
const AUTH_KIND: authority::Executor = authority::Executor::Charter(UNUSED);
const TASK_KIND: tasks::AuthorityExecutor = tasks::AuthorityExecutor::Charter(UNUSED);
const CHANNEL: Token = Token::new(7);
const MAIN: &[u8] = b"main";
const WAY: &[u8] = b"held";
const FILES: &[(&[u8], &[u8])] = &[
    (b".temper/ways.toml", b"offer = ['held', 'milestone']\n"),
    (b".temper/ways/milestone.toml", work::GATHER),
    (work::CHARTER, work::CHARTER_WORDS),
    (
        b".temper/ways/held.toml",
        br"
headline = 'Land the goal whole'
start = 'goal'
[tasks.goal]
executor = { agent = 'careful' }
contract = 'report'
tracked = true
holds = ['branch']
lands = 'whole'
into = 'base'
gates = []
landing = { ci = false, up_to_date = false }
delegates = { change = {}, report = {} }
[tasks.report]
executor = { agent = 'careful' }
[tasks.change]
executor = 'change'
into = 'parent'
producer = 'build'
gates = []
landing = { ci = false, up_to_date = false }
[tasks.build]
executor = { agent = 'careful' }
contract = 'change'
",
    ),
];

fn world() -> World {
    let defaults = super::goal_branch::stock_defaults();
    let limits = temper_engine_domain_world::forge_routes::box_limits();
    let mut world = World::configured_stock_limits_with(
        &defaults,
        &stock::box_model(),
        &limits,
        StoryLimits {
            close_kind: Some(true),
            merge_kind: true,
            goal_closer: true,
            settings_owner: Some(forge_top::user_key(1, 7)),
            landing_deployment: Some(Box::new([engine::LandingRule {
                sets: Box::new([]),
                connector: 1,
                kind: 4,
                enforce: true,
                pattern: authority::Pattern {
                    segments: Box::new([b"forge".as_slice().into()]),
                    last: authority::Last::Open(Box::new([])),
                },
                ci: false,
                up_to_date: false,
                pull_request: true,
                gates: Box::new([]),
                approvals: Box::new([]),
            }])),
            ..StoryLimits::default()
        },
    );
    world.fake_env.limits.limits.content_bytes = 2048;
    // The close tree holds the method, landing settings, main's new file and the close job's status.
    world.fake_env.limits.limits.files = u32::try_from(FILES.len() + 3).expect("close tree size");
    let mut world = work::method_world(world, FILES);
    let spend = jig_domain_core::test_access::core(world.root.test_engine()).authority.rules().maximum_run_spend;
    goal_closes::hello_goal_worker(
        &mut world,
        CHANNEL,
        0,
        spend,
        Box::new([protocol::merge_bound(), temper_engine_service_vocabulary::limits::close_bound()]),
    );
    world
}

fn without_unused(held: &mut authority::Authority) {
    held.delegation.kinds = held.delegation.kinds.iter().copied().filter(|kind| *kind != AUTH_KIND).collect();
}

fn narrow(world: &mut World) {
    let core = jig_domain_core::test_access::core(world.root.test_engine());
    let live = core.authority.policy(1).expect("live policy");
    let mut rules = core.authority.rules().clone();
    let mut policy = core.settings.current().policy(1).expect("configured policy").clone();
    policy.policy = live.clone();
    assert!(rules.ceiling.delegation.kinds.contains(&AUTH_KIND));
    assert!(policy.policy.ceiling.delegation.kinds.contains(&AUTH_KIND));
    assert!(policy.policy.roles[0].authority.delegation.kinds.contains(&AUTH_KIND));
    without_unused(&mut rules.ceiling);
    without_unused(&mut policy.policy.ceiling);
    for role in &mut policy.policy.roles {
        without_unused(&mut role.authority);
    }
    let prior = kinds::revision(&world.store.rows);
    world.send(kinds::change(
        world.signed_in.expect("deployment and project owner"),
        prior,
        94,
        Box::new([
            s::Item { setting: s::Setting::Rules, edit: s::Edit::Set(s::Value::Rules(Box::new(rules))) },
            s::Item { setting: s::Setting::Policy(1), edit: s::Edit::Set(s::Value::Policy(Box::new(policy.clone()))) },
            s::Item {
                setting: s::Setting::ProjectPolicy { project: 1 },
                edit: s::Edit::Set(s::Value::Policy(Box::new(policy))),
            },
        ]),
    ));
    world.until(Until::Ready);
    assert_eq!(kinds::revision(&world.store.rows), prior + 1, "{:?}", world.web_replies);
    let domain = &jig_domain_core::test_access::core(world.root.test_engine()).authority;
    assert!(!domain.rules().ceiling.delegation.kinds.contains(&AUTH_KIND));
    let live = domain.policy(1).expect("live policy");
    assert!(!live.ceiling.delegation.kinds.contains(&AUTH_KIND));
    assert!(live.roles.iter().all(|role| !role.authority.delegation.kinds.contains(&AUTH_KIND)));
}

fn holds_unused(world: &World, task: u64) -> bool {
    jig_domain_core::test_access::core(world.root.test_engine())
        .tasks
        .task(task)
        .expect("task")
        .authority
        .delegation
        .kinds
        .contains(&TASK_KIND)
}

fn explicit_delegate_refused(world: &mut World, goal: &engine::Assignment) {
    let made = live_task(world, goal.task).made;
    let mut delegate = held_report(world, goal.task, b"Ask for a stale executor");
    delegate.executor = tasks::Executor::Agent { charter: goal.charter };
    delegate.authority.tools = tasks::Tools(0);
    delegate.authority.delegation.kinds = Box::new([TASK_KIND]);
    let body =
        engine::Call { completion: 1, position: 2, tool: engine::Tool::Delegate { batch: Box::new([delegate]) } };
    let answer = world.scripted_call_at(goal, 95, body);
    assert!(matches!(answer, engine::CallAnswer::DelegationDenied { answer: authority::Answer::Refuse, .. }));
    let (text, error) =
        temper_engine_smith::answer_for_tool(&answer, b"delegate", 4096, temper_engine_smith::ForgeReadBounds::STOCK)
            .into_parts();
    assert!(error);
    let text = std::str::from_utf8(&text).expect("refusal words");
    assert!(text.contains("rules.ceiling.delegation.kinds"), "{text}");
    assert!(text.contains("project policy.ceiling.delegation.kinds"), "{text}");
    assert_eq!(live_task(world, goal.task).made, made, "refused as asked, not trimmed and admitted");
    assert!(holds_unused(world, goal.task));
}

#[test]
fn a_goal_catches_up_and_closes_after_its_ceilings_narrow() {
    let mut world = world();
    let mut call = work::call(Some(WAY));
    call.values.budget = Some(tasks::TemplateBudget::Amount(200_000));
    let (task, _, _) = work::started(work::start(&mut world, 92, call), WAY);
    let goal = reviews::next_assignment(&mut world, 0);
    assert_eq!(goal.task, task);
    let branch = format!("temper/{task}/g{task}");
    let branch = branch.as_bytes();
    world.until(Until::Ready);
    let head = branch_tip(&mut world, branch);
    assert!(holds_unused(&world, task));
    narrow(&mut world);
    assert!(holds_unused(&world, task));

    let base = fake::advance(&mut world.fake, &world.fake_env, b"org/repo", MAIN, b"main", b"main work", 1)
        .expect("main advanced");
    let catch = catch_up::catch_up(&mut world, &goal, base);
    assert!(!holds_unused(&world, catch));
    let job = catch_up::next_job(&mut world, catch);
    catch_up::check_job(&world, catch, &job, branch, head, base);
    // A catch-up adds main's work to the entire current goal tree.
    let tree = world.fake.object(head).expect("goal tree").tree.clone();
    let files: Vec<_> = tree.iter().map(|(path, content)| (path.as_ref(), content.as_ref())).collect();
    catch_up::push_merge_with_files(&mut world, super::merge_job::Writer::Job(CHANNEL, &job), head, base, &files);
    catch_up::finish_job(&mut world, &job, br#"{"left":[]}"#);
    catch_up::landed(&mut world, catch, branch, base);
    wait_ended(&mut world, catch);
    explicit_delegate_refused(&mut world, &goal);

    goal_landing::finish_run(
        &mut world,
        &goal,
        tasks::TaskResult::Report { raised: Box::new([]), words: b"Done".as_slice().into() },
    );
    let job = close_job(&mut world);
    let closer = live_task(&world, task).closer.expect("goal made its closer");
    let tasks::Party::Task(close) = live_task(&world, job.run.raw()).requester else { panic!("close change") };
    assert_eq!(live_task(&world, close).requester, tasks::Party::Task(closer));
    assert!(!holds_unused(&world, close));
    finish_close(&mut world, close, branch, &job);
    wait_ended(&mut world, close);
    let landing = wait_landing(&mut world, closer);
    assert!(!holds_unused(&world, landing));
    assert_eq!(goal_landing::row(&world, landing).base.as_ref(), MAIN);
    wait_ended(&mut world, closer);
    assert!(super::goal_closer::closer_row(&world, closer).expect("closer retained").done);
    let state = goal_landing::row(&world, landing).change.state;
    let (State::Landed { merge, .. } | State::Cleared { merge }) = state else { panic!("landing: {state:?}") };
    let main = branch_tip(&mut world, MAIN);
    assert_ne!(main, base);
    assert_eq!(translate::commit(main), merge, "the goal's landing is main's new tip");
    wait_ended(&mut world, task);
    assert!(matches!(goal_landing::ended(&world, task).unwrap().phase, tasks::Phase::Ended(tasks::Ending::Done(_))));
    world.close();
}

#[test]
fn a_live_milestone_takes_a_goal_after_its_ceilings_narrow() {
    let mut world = world();
    let milestone = milestones::milestone_with_budget(&mut world, 180, b"Ship the examples", 300_000);
    assert!(holds_unused(&world, milestone));
    narrow(&mut world);
    let goal = milestones::goal_with_budget(&mut world, 181, milestone, false, b"Polish the examples", 30_000);
    assert!(!holds_unused(&world, goal.task));
    assert!(holds_unused(&world, milestone));
    assert_eq!(live_task(&world, goal.task).requester, tasks::Party::Task(milestone));
    world.close();
}
