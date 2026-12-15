//! Proposals walk past tasks whose lifetime allotment has been exceeded.
use jig_core_world::fixtures::{PARTY, PROJECT, ask, ask_as, inbox_objects, live_row, member, second_party};
use jig_core_world::stories::offers::member_configuration;
use jig_core_world::world::{Setup, World, fixture};
use jig_domain_authority as authority;
use jig_domain_contract::{ops, requests::ApplicationScope};
use jig_domain_core::{self as core, documents::InboxObject, reads};
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use jig_test_domain as root;
use jig_test_profile::fixtures::people_member;
use skein_lib::{ReplyTo, Token};
use smith_channel::Record;

const CHARTER: u32 = 1;
const MILESTONE: u64 = 2; // The initial chat is task one.
const GOAL: u64 = 3; // The first delegate of the gathering.
const BATCH_DECISIONS: authority::Proposals = authority::Proposals(1); // The Batch bit in Proposals.
const AGENT: tasks::Executor = tasks::Executor::Agent { charter: CHARTER };
const REQUEST: u64 = 9001;
const FIRST_PROPOSAL: u32 = 1;
const SECOND_PROPOSAL: u32 = 2;
const WORK_SPEND: u64 = 20;
const GOAL_SPEND: u64 = 60; // Room to fund two pieces of work and a run.
const MILESTONE_SPEND: u64 = GOAL_SPEND + WORK_SPEND;
const MILESTONE_SLOTS: u32 = 2; // A goal with one future delegate, and then a second goal before that delegate is made.

fn configuration(seed: u64, decides: authority::Proposals) -> root::Config {
    const TREE_SLOTS: u32 = 8; // Room for the deepest story's gathering and six descendants.
    const DEPTH: u32 = 5; // Authority also counts the party's creation of the gathering.
    let mut config = member_configuration(seed);
    let kinds = Box::new([authority::Executor::Charter(CHARTER), authority::Executor::Procedure(core::GATHERING)]);
    let delegation = authority::Delegation { kinds, tasks: TREE_SLOTS, depth: DEPTH };
    config.core.defaults.rules.ceiling.delegation = delegation.clone();
    let policy = &mut config.core.seed_projects[0].policy.policy;
    policy.ceiling.delegation = delegation.clone();
    for role in &mut policy.roles {
        role.authority.delegation = delegation.clone();
        if role.number == people::Role::Member.number() {
            role.decides = decides;
        }
    }
    config
}

fn world(seed: u64, decides: authority::Proposals, slots: u32) -> World {
    world_with_batch(seed, decides, slots, 1)
}

fn world_with_batch(seed: u64, decides: authority::Proposals, slots: u32, batch: u32) -> World {
    const CALL_RECORDS: u32 = 3; // Two proposals and the goal's decision.
    let (_, mut limits) = fixture(seed, false);
    let config = configuration(seed, decides);
    let delegation = &config.core.defaults.rules.ceiling.delegation;
    limits.engine.tasks.tasks = delegation.tasks;
    limits.engine.tasks.project_tasks = delegation.tasks;
    limits.engine.tasks.tree_tasks = delegation.tasks;
    limits.engine.tasks.depth = delegation.depth;
    limits.engine.tasks.delegates = MILESTONE_SLOTS;
    limits.engine.authority.roles =
        u32::try_from(config.core.seed_projects[0].policy.policy.roles.len()).expect("roles");
    limits.engine.fleet.slots = slots;
    limits.engine.fleet.attempts = slots + 1; // Room for the running slots and one closing attempt.
    limits.engine.views.runs = limits.engine.fleet.attempts;
    limits.engine.call_records = CALL_RECORDS;
    limits.engine.tasks.batch = batch;
    limits.engine.authority.batch = batch;
    jig_core_world::peers::journal(&mut limits);
    let mut world = World::new(Setup { seed, configuration: Some(config), limits, ..Setup::default() });
    act(
        &mut world,
        30,
        ops::Op::SetRoles { holdings: Box::new([people::Holding { person: PARTY, role: people::Role::Member }]) },
    );
    world.reads = Some(jig_core_world::reads::Parties::new(world.store.applied));
    world
}

fn intent(op: ops::Op) -> people::PartyIntent {
    people::PartyIntent::one(ApplicationScope::Project(PROJECT), op)
}

fn act(world: &mut World, key: u8, op: ops::Op) {
    ask(world, key, intent(op));
}

fn milestone(world: &mut World, spend: u64, slots: u32, depth: u32) {
    start_milestone(world, spend, slots, depth, 0);
}

fn start_milestone(world: &mut World, spend: u64, slots: u32, depth: u32, tools: u64) {
    let mut row = people_member(b"milestone", spend);
    row.executor = people::TaskExecutor::Procedure { connector: core::RECURRING, code: core::GATHERING };
    row.flags.ended_by = people::EndedBy::Requester;
    row.authority.tools = core::ToolFamilies::JIG.propose.0 | core::ToolFamilies::JIG.decide.0 | tools;
    row.authority.delegation = delegation(slots, depth);
    act(world, 31, ops::Op::Create { batch: ops::Batch::People(Box::new([row])) });
    let Some(people::Reply::Outcome(people::Outcome::Created { .. })) = world.people_answers.last() else {
        panic!("milestone not created: {:?}", world.people_answers);
    };
}

fn delegation(tasks: u32, depth: u32) -> people::Delegation {
    people::Delegation { kinds: Box::new([people::Executor::Charter(CHARTER)]), tasks, depth }
}

fn goal(words: &[u8], spend: u64, slots: u32, depth: u32) -> people::Member {
    let mut row = people_member(words, spend);
    row.authority.tools = core::ToolFamilies::JIG.propose.0 | core::ToolFamilies::JIG.decide.0;
    row.authority.delegation = delegation(slots, depth);
    row
}

fn delegate(world: &mut World, key: u8, task: u64, row: people::Member) {
    act(world, key, ops::Op::Delegate { task, batch: Box::new([row]) });
    let Some(people::Reply::Outcome(people::Outcome::Created { .. })) = world.people_answers.last() else {
        panic!("delegate under task {task}: {:?}", world.people_answers.last());
    };
}

fn spent_milestone(seed: u64, decides: authority::Proposals) -> (World, u64, u64) {
    let mut world = world(seed, decides, 1);
    let requester = world.sign_in.expect("milestone requester");
    milestone(&mut world, MILESTONE_SPEND, MILESTONE_SLOTS, 2);
    delegate(&mut world, 32, MILESTONE, goal(b"goal", GOAL_SPEND, 1, 1));
    delegate(&mut world, 33, MILESTONE, people_member(b"second goal", WORK_SPEND));
    jig_core_world::fixtures::finish_chat(&mut world, 0, b""); // Give the worker to the first goal.
    let owner = second_party(&mut world, b"project-owner", people::Role::Owner);
    let work = propose(&mut world, GOAL, FIRST_PROPOSAL, WORK_SPEND, false);
    // The person funds another descendant without drawing on the milestone's authority.
    let funder = if decides == BATCH_DECISIONS { requester } else { owner };
    ask_as(&mut world, funder, 34, intent(accept(GOAL, work)));
    (world, requester, owner)
}

fn accept(task: u64, proposal: u64) -> ops::Op {
    ops::Op::DecideProposal {
        proposer: people::Proposer::Task(task),
        proposal,
        decision: people::ProposalDecision::Accept,
        running: None,
    }
}

fn propose(world: &mut World, task: u64, completion: u32, spend: u64, as_holder: bool) -> u64 {
    let mut child = member(world, AGENT, b"proposed work");
    child.authority = live_row(world, task).authority.clone();
    child.authority.tools = tasks::Tools(0);
    child.authority.budget.spend = spend;
    child.authority.delegation = tasks::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 };
    run_act(
        world,
        task,
        completion,
        ops::Op::Propose {
            proposed: ops::Proposed::Batch(ops::Batch::Tasks(Box::new([child]))),
            reason: b"fund more work".as_slice().into(),
            as_holder,
        },
    );
    let Some((_, _, core::CallPart::Proposed { proposal, .. })) = world.answers.last() else {
        panic!("batch proposed: {:?}; party answers: {:?}", world.answers.last(), world.people_answers);
    };
    *proposal
}

fn run_act(world: &mut World, task: u64, completion: u32, op: ops::Op) {
    let attempt = live_row(world, task).attempt;
    world.send(world.run_act(
        core::CallKey { task, attempt, completion, position: 0 },
        ReplyTo::new(Token::new(REQUEST)),
        op,
        None,
    ));
}

fn goal_proposal(number: u64) -> InboxObject {
    InboxObject::Proposal { proposer: people::Proposer::Task(GOAL), number }
}

fn pending(world: &World, task: u64) -> tasks::ProposalState {
    live_row(world, task).proposal.as_ref().expect("the stored proposal").state.clone()
}

#[test]
fn a_spent_milestone_routes_its_goals_proposal_to_its_requester() {
    const NO_PROPOSALS: &[InboxObject] = &[];
    let (mut world, requester, owner) = spent_milestone(427, BATCH_DECISIONS);
    let proposal = propose(&mut world, GOAL, SECOND_PROPOSAL, WORK_SPEND, false);
    assert_pending_holder(&world, GOAL, tasks::ProposalHolder::Person(PARTY));
    assert_eq!(inbox_objects(&mut world, requester, reads::Group::Proposals), [goal_proposal(proposal)]);
    assert_eq!(inbox_objects(&mut world, owner, reads::Group::Proposals), NO_PROPOSALS);
}

fn turn_budgets_off(world: &mut World, key: u8) {
    let budgets = core::settings::Budgets::Off;
    ask(world, key, people::PartyIntent::one(ApplicationScope::Deployment, ops::Op::SetBudgets { budgets }));
    assert_eq!(world.people_answers.last(), Some(&people::Reply::Outcome(people::Outcome::BudgetsSet { budgets })));
}

#[test]
fn budgets_off_returns_a_proposal_to_the_nearer_unfunded_holder() {
    const INTERMEDIATE: u64 = 4;
    const PROPOSER: u64 = 5;
    let mut world = world(428, BATCH_DECISIONS, 4);
    milestone(&mut world, 100, 7, 4);
    delegate(&mut world, 32, MILESTONE, goal(b"goal", 100, 6, 3));
    delegate(&mut world, 33, GOAL, goal(b"intermediate", 40, 3, 2));
    delegate(&mut world, 34, INTERMEDIATE, goal(b"proposer", 10, 1, 1));
    delegate(&mut world, 35, INTERMEDIATE, people_member(b"other child", 10));
    propose(&mut world, PROPOSER, FIRST_PROPOSAL, 10, true);
    assert_pending_holder(&world, PROPOSER, tasks::ProposalHolder::Task(GOAL));
    turn_budgets_off(&mut world, 47);
    assert_pending_holder(&world, PROPOSER, tasks::ProposalHolder::Task(INTERMEDIATE));
}

#[test]
fn budgets_off_claims_both_delegates_beyond_their_parents_budget() {
    let mut world = world_with_batch(428, BATCH_DECISIONS, 4, 2);
    start_milestone(&mut world, GOAL_SPEND, MILESTONE_SLOTS + 1, 3, core::ToolFamilies::JIG.delegate.0);
    let mut creator = goal(b"goal", GOAL_SPEND, MILESTONE_SLOTS, 2);
    creator.authority.tools |= core::ToolFamilies::JIG.delegate.0;
    delegate(&mut world, 32, MILESTONE, creator);
    let parent = live_row(&world, GOAL);
    let before = parent.numbers;
    assert!(matches!(parent.phase, tasks::Phase::Active(tasks::Active::Running { .. })));
    turn_budgets_off(&mut world, 47);
    let mut first = member(&world, AGENT, b"first concurrent delegate");
    first.authority = live_row(&world, GOAL).authority.clone();
    first.authority.budget.spend = GOAL_SPEND + 1;
    first.authority.delegation = tasks::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 };
    let mut second = first.clone();
    second.spec.words = b"second concurrent delegate".as_slice().into();
    run_act(&mut world, GOAL, FIRST_PROPOSAL, ops::Op::Create { batch: ops::Batch::Tasks(Box::new([first, second])) });
    let parent = live_row(&world, GOAL);
    assert_eq!(parent.delegates.len(), 2, "{:?}", world.answers.last());
    assert_eq!(parent.numbers.budget, before.budget);
    assert_eq!(parent.numbers.reserved, before.reserved + 2 * (GOAL_SPEND + 1));
    assert_eq!(core::documents::budget_from_row(parent).left, 0);
    let children = parent.delegates.to_vec();
    for &task in &children {
        let row = live_row(&world, task);
        assert_eq!((row.funder, row.numbers.budget), (tasks::Funder::Task(GOAL), GOAL_SPEND + 1));
        assert!(world.assignments.contains(&(task, row.attempt)));
        assert!(matches!(row.phase, tasks::Phase::Active(tasks::Active::Running { .. })));
    }
    let budgets = core::settings::Budgets::On;
    ask(&mut world, 48, people::PartyIntent::one(ApplicationScope::Deployment, ops::Op::SetBudgets { budgets }));
    assert_eq!(world.people_answers.last(), Some(&people::Reply::Outcome(people::Outcome::BudgetsSet { budgets })));
    let before_close = live_row(&world, MILESTONE).numbers;
    let expense = GOAL_SPEND + 2;
    for task in children {
        finish_run(&mut world, task, expense);
    }
    let parent = live_row(&world, GOAL);
    assert_eq!(parent.numbers.spent_below, expense * 2);
    assert_eq!(parent.numbers.reserved, before.reserved);
    finish_run(&mut world, GOAL, 4);
    let after_close = live_row(&world, MILESTONE).numbers;
    assert_eq!(after_close.reserved, before_close.reserved - GOAL_SPEND);
    assert_eq!(after_close.spent_below, before_close.spent_below + expense * 2 + 4);
}

fn finish_run(world: &mut World, task: u64, cumulative: u64) {
    let attempt = live_row(world, task).attempt;
    world.send(root::Event::Answer {
        read: None,
        refused: Box::new([]),
        channel: Token::new(7),
        task,
        attempt,
        cumulative,
        end: tasks::End::Finished {
            result: tasks::TaskResult::Report { raised: Box::new([]), words: b"done".as_slice().into() },
            cancel_delegates: false,
        },
    });
}

#[test]
fn budgets_off_accepts_a_batch_beyond_the_accepters_pool() {
    let (mut world, requester, _) = spent_milestone(427, BATCH_DECISIONS);
    world.sign_in = Some(requester);
    turn_budgets_off(&mut world, 47);
    let (funder, before) = world.domain.core().person_pool(PROJECT, PARTY);
    let spend = before.budget + 1;
    let proposal = propose(&mut world, GOAL, SECOND_PROPOSAL, spend, false);
    let row = live_row(&world, GOAL).proposal.as_ref().expect("pending proposal");
    let tasks::ProposalAction::Batch(batch) = &row.action else { panic!("proposed batch") };
    let made = batch[0].number;
    act(&mut world, 48, accept(GOAL, proposal));
    assert_eq!((live_row(&world, made).funder, live_row(&world, made).numbers.budget), (funder, spend));
    assert_eq!(
        world.domain.core().tasks.funding(funder).expect("accepters pool").numbers.reserved,
        before.reserved + spend
    );
}

#[test]
fn a_goal_accepts_a_proposal_past_a_spent_intermediate_task() {
    const ACTIVE_RUNS: u32 = 4; // Chat, goal, intermediate and proposer.
    const INTERMEDIATE: u64 = 4;
    const PROPOSER: u64 = 5;
    const INTERMEDIATE_SPEND: u64 = 40;
    const SMALL_SPEND: u64 = 10; // Two children and the run's half leave the intermediate no spare spend.
    const GOAL_SLOTS: u32 = 6; // Five births beneath the goal, including the final accepted work.
    const NESTED_SPEND: u64 = 100; // The goal's run reserves half; 40 funds the intermediate and 10 funds the final proposal.
    const PARTY_FUNDED_SPEND: u64 = 50; // Beyond the goal's spare spend after reserving for the intermediate.
    let mut world = world(428, BATCH_DECISIONS, ACTIVE_RUNS);
    milestone(&mut world, NESTED_SPEND, GOAL_SLOTS + 1, 4);
    delegate(&mut world, 32, MILESTONE, goal(b"goal", NESTED_SPEND, GOAL_SLOTS, 3));
    delegate(&mut world, 33, GOAL, goal(b"intermediate", INTERMEDIATE_SPEND, MILESTONE_SLOTS, 2));
    delegate(&mut world, 34, INTERMEDIATE, goal(b"proposer", SMALL_SPEND, 1, 1));
    delegate(&mut world, 35, INTERMEDIATE, people_member(b"other child", SMALL_SPEND));
    let work = propose(&mut world, PROPOSER, FIRST_PROPOSAL, PARTY_FUNDED_SPEND, false);
    act(&mut world, 36, accept(PROPOSER, work));
    // This batch asks the goal to make the work its own if it accepts.
    let proposal = propose(&mut world, PROPOSER, SECOND_PROPOSAL, SMALL_SPEND, true);
    assert_pending_holder(&world, PROPOSER, tasks::ProposalHolder::Task(GOAL));
    let row = live_row(&world, PROPOSER).proposal.as_ref().expect("pending proposal");
    let tasks::ProposalAction::Batch(batch) = &row.action else { panic!("proposed work") };
    let task = batch[0].number;
    accept_as_goal(&mut world, PROPOSER, proposal, SECOND_PROPOSAL);
    let row = live_row(&world, task);
    assert_eq!((row.requester, row.funder), (tasks::Party::Task(GOAL), tasks::Funder::Task(GOAL)));
}

fn accept_as_goal(world: &mut World, proposer: u64, proposal: u64, completion: u32) {
    let attempt = live_row(world, GOAL).attempt;
    let name = smith_channel::CallName { activation: attempt, completion, position: 0 };
    let encoded = name.encode(&smith_channel::CEILINGS).expect("fixed call name");
    let input = format!(r#"{{"kind":"proposal","proposer":{proposer},"proposal":{proposal},"decision":"accept"}}"#);
    world.relay_call_from(GOAL, attempt, &encoded, b"decide", input.as_bytes(), true);
    let Some((_, core::SettledCall { answer: core::SettledAnswer::Host { error: false, .. }, .. })) =
        world.host_answers.last()
    else {
        panic!("goal decides proposal {:?}: {:?}", pending(world, proposer), world.host_answers.last());
    };
}

fn assert_pending_holder(world: &World, task: u64, expected: tasks::ProposalHolder) {
    let state = pending(world, task);
    let tasks::ProposalState::Pending { holder, .. } = state else { panic!("pending proposal: {state:?}") };
    assert_eq!(holder, expected);
}

fn grant_batch_decisions(world: &mut World, owner: u64) {
    let number = people::Role::Member.number();
    let role = world.domain.core().authority.role(PROJECT, number).expect("member role");
    let role = people::PolicyRole {
        number,
        authority: core::authority_to_people(&role.authority).expect("bounded role"),
        period_spend: role.period_spend,
        requests: role.requests.0,
        decides: BATCH_DECISIONS.0,
    };
    ask_as(world, owner, 36, intent(ops::Op::ChangePolicy { change: people::PolicyChange::Role(role) }));
    let Some(people::Reply::Outcome(people::Outcome::PolicyChanged { .. })) = world.people_answers.last() else {
        panic!("grant batch decisions: {:?}", world.people_answers.last());
    };
}

#[test]
fn a_policy_held_proposal_stays_put_after_a_grant_and_restart() {
    const SEED: u64 = 429;
    const NO_DECISIONS: authority::Proposals = authority::Proposals(0);
    let (mut world, _, owner) = spent_milestone(SEED, NO_DECISIONS);
    let proposal = propose(&mut world, GOAL, SECOND_PROPOSAL, WORK_SPEND, false);
    assert_pending_holder(
        &world,
        GOAL,
        tasks::ProposalHolder::Policy { project: PROJECT, kind: tasks::ProposalKind::Batch },
    );
    let entry = pending(&world, GOAL);
    grant_batch_decisions(&mut world, owner);
    world.restart_with(configuration(SEED, NO_DECISIONS));
    assert_eq!(pending(&world, GOAL), entry);
    assert_eq!(inbox_objects(&mut world, owner, reads::Group::Proposals), [goal_proposal(proposal)]);
    assert!(!world.domain.core().inspection_proposal_has_further(GOAL, proposal));
}
