//! Escalations and question pass-up in a gathering's tree (jig/docs/design/domain/tasks/proposals.md, 3).
use jig_core_world::{
    faults::plan_fixture,
    fixtures::{PROJECT, ask_as, inbox_objects, live_row, member, second_party},
    world::{Setup, World},
};
use jig_domain_authority as authority;
use jig_domain_contract::{ops, requests::ApplicationScope};
use jig_domain_core::{self as core, documents::InboxObject, reads::Group};
use jig_domain_people as people;
use jig_domain_tasks::{self as tasks, EscalationHolder as Holder};
use jig_test_domain as root;
use jig_test_profile::fixtures::people_member;
use skein_lib::{Duration, ReplyTo, Token, Wall};

const CHARTER: u32 = 1;
const PROCEDURE: u32 = 1;
const EXECUTOR_KINDS: u32 = 3; // Agent, fixture procedure, and gathering.
const MEMBER: people::Role = people::Role::Member;
const FINAL_ROLE: u32 = people::Role::Owner.number();
const CHANNEL: Token = Token::new(7);
const ESCALATIONS: authority::Proposals = authority::Proposals(16);
const TREE_TASKS: u32 = 5; // Gathering, goal, exhausted delegate, and two tasks beneath it.
const LIVE_TASKS: u32 = TREE_TASKS + 1; // The fixture's initial chat also lives.
const TREE_DEPTH: u32 = 3; // Gathering to goal to delegate to leaf.
const EXHAUSTED_ALLOTMENT: u32 = 1; // The second child needs a party's acceptance.
const SPENT_GATHERING_ALLOTMENT: u32 = 1 + EXHAUSTED_ALLOTMENT;
const GOAL_ALLOTMENT: u32 = 1 + EXHAUSTED_ALLOTMENT + 1; // The intermediary and both its children.
const GATHERING_ALLOTMENT: u32 = 1 + GOAL_ALLOTMENT;
const MEMBER_BUDGET: u64 = 100;
const OWNER_FUNDED: u64 = MEMBER_BUDGET + 1; // Only the owner covers this batch.
const GOAL_BUDGET: u64 = 60;
const DELEGATE_BUDGET: u64 = 30;
const CHILD_BUDGET: u64 = 10;
const HOUR: u64 = 3600;
// The stock question and party figures from jig-test-profile.
const QUESTION_SPAN: Duration = Duration::from_secs(2 * HOUR);
const PARTY_SPAN: Duration = Duration::from_secs(8 * HOUR);
const ESCALATION_STALL: Duration = Duration::from_secs(HOUR);
const QUESTION: &[u8] = b"May I proceed?";

fn configuration(seed: u64, decides: authority::Proposals) -> (root::Config, root::Limits) {
    let (mut config, mut limits) = plan_fixture(seed);
    limits.engine.tasks.tasks = LIVE_TASKS;
    limits.engine.tasks.project_tasks = LIVE_TASKS;
    limits.engine.tasks.tree_tasks = TREE_TASKS;
    limits.engine.tasks.depth = TREE_DEPTH;
    limits.engine.tasks.escalation_stall = ESCALATION_STALL;
    limits.engine.people.sign_in_lifetime = Duration::from_secs(24 * HOUR); // Beyond all three question intervals.
    limits.engine.fleet.slots = LIVE_TASKS;
    limits.engine.fleet.attempts = LIVE_TASKS;
    limits.engine.views.runs = LIVE_TASKS;
    limits.engine.brief.briefs = LIVE_TASKS;
    limits.engine.authority.roles = 2; // The requesting member and final owner role.
    limits.engine.authority.executors = EXECUTOR_KINDS;
    limits.engine.tasks.executor_kinds = EXECUTOR_KINDS;
    limits.engine.documents.executors = EXECUTOR_KINDS;
    let ceiling = &mut config.core.defaults.rules.ceiling.delegation;
    ceiling.kinds = Box::new([
        authority::Executor::Charter(CHARTER),
        authority::Executor::Procedure(PROCEDURE),
        authority::Executor::Procedure(core::GATHERING),
    ]);
    ceiling.tasks = TREE_TASKS;
    ceiling.depth = TREE_DEPTH + 1; // The party admits the gathering and its full depth.
    let policy = &mut config.core.seed_projects[0].policy.policy;
    policy.ceiling.delegation.clone_from(ceiling);
    let mut member = policy.roles[0].clone();
    member.number = MEMBER.number();
    member.authority.delegation.clone_from(ceiling);
    member.authority.budget.spend = MEMBER_BUDGET;
    member.decides = decides;
    policy.roles = Box::new([policy.roles[0].clone(), member]);
    jig_core_world::peers::journal(&mut limits);
    (config, limits)
}

struct Scenario {
    world: World,
    owner_sign_in: u64,
    member_sign_in: u64,
    member: u64,
    key: u8,
}

impl Scenario {
    fn new(seed: u64, decides: authority::Proposals) -> Self {
        let (config, limits) = configuration(seed, decides);
        let mut world = World::new(Setup { seed, configuration: Some(config), limits, ..Setup::default() });
        let owner_sign_in = world.sign_in.expect("owner signed in");
        let member_sign_in = second_party(&mut world, b"milestone requester", MEMBER);
        let member = world
            .people_answers
            .iter()
            .find_map(|answer| match answer {
                people::Reply::SignedIn { sign_in, person, .. } if *sign_in == member_sign_in => Some(*person),
                _ => None,
            })
            .expect("member identity");
        world.reads = Some(jig_core_world::reads::Parties::new(world.store.applied));
        Self { world, owner_sign_in, member_sign_in, member, key: 110 }
    }

    fn make(&mut self, beneath: Option<u64>, member: people::Member) -> u64 {
        self.key += 1;
        let batch = Box::new([member]);
        let op = match beneath {
            Some(task) => ops::Op::Delegate { task, batch },
            None => ops::Op::Create { batch: ops::Batch::People(batch) },
        };
        party_call(&mut self.world, self.member_sign_in, self.key, op);
        let Some(people::Reply::Outcome(people::Outcome::Created { first, .. })) = self.world.people_answers.last()
        else {
            panic!("task beneath {beneath:?} refused: {:?}", self.world.people_answers.last());
        };
        *first
    }

    fn milestone(&mut self, allotment: u32, depth: u32) -> u64 {
        let mut gathering = agent(b"Gather the goals", MEMBER_BUDGET, allotment, depth);
        gathering.executor = people::TaskExecutor::Procedure { connector: core::RECURRING, code: core::GATHERING };
        gathering.flags.ended_by = people::EndedBy::Requester;
        self.make(None, gathering)
    }

    fn exhaust(&mut self, task: u64) -> [u64; 2] {
        self.make(Some(task), leaf());
        let mut funded = member(&self.world, tasks::Executor::Agent { charter: CHARTER }, b"Additional work");
        funded.authority = live_row(&self.world, task).authority.clone();
        funded.authority.delegation = tasks::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 };
        funded.authority.budget.spend = OWNER_FUNDED;
        // Acceptance supplies the owner's authority but leaves the child in this tree.
        run_call(
            &mut self.world,
            task,
            ops::Op::Propose {
                proposed: ops::Proposed::Batch(ops::Batch::Tasks(Box::new([funded]))),
                reason: b"Fund the additional work".as_slice().into(),
                as_holder: false,
            },
        );
        let Some((_, _, core::CallPart::Proposed { proposal, .. })) = self.world.answers.last() else {
            panic!("batch proposal: {:?}", self.world.answers.last());
        };
        let proposal = *proposal;
        self.key += 1;
        party_call(
            &mut self.world,
            self.owner_sign_in,
            self.key,
            ops::Op::DecideProposal {
                proposer: people::Proposer::Task(task),
                proposal,
                decision: people::ProposalDecision::Accept,
                running: None,
            },
        );
        let [first, funded] = live_row(&self.world, task).delegates.as_ref() else {
            panic!("accepted second child: {:?}", self.world.people_answers.last());
        };
        [*first, *funded]
    }

    fn hold(&mut self, task: u64) {
        let (task, attempt) = run_for(&self.world, task);
        self.world.send(root::Event::Answer {
            channel: CHANNEL,
            task,
            attempt,
            cumulative: 0,
            end: tasks::End::Exceeded(tasks::Exceeded { bound: tasks::Bound::Reasoning, value: 2048 }),
            read: None,
            refused: Box::new([]),
        });
    }

    fn spent_milestone(&mut self) -> (u64, [u64; 2]) {
        let milestone = self.milestone(SPENT_GATHERING_ALLOTMENT, 2);
        let goal = self.make(Some(milestone), goal(EXHAUSTED_ALLOTMENT, 1));
        (milestone, self.exhaust(goal))
    }

    fn under_spent_delegate(&mut self) -> (u64, u64, u64) {
        let milestone = self.milestone(GATHERING_ALLOTMENT, TREE_DEPTH);
        let goal = self.make(Some(milestone), goal(GOAL_ALLOTMENT, TREE_DEPTH - 1));
        let ancestor = self.make(Some(goal), agent(b"Intermediate delegate", DELEGATE_BUDGET, EXHAUSTED_ALLOTMENT, 1));
        let [child, _] = self.exhaust(ancestor);
        (goal, ancestor, child)
    }

    fn enable_member_escalations(&mut self) {
        let role = self.world.domain.core().authority.role(PROJECT, MEMBER.number()).expect("member role");
        let role = people::PolicyRole {
            number: role.number,
            authority: core::authority_to_people(&role.authority).expect("member authority"),
            period_spend: role.period_spend,
            requests: role.requests.0,
            decides: ESCALATIONS.0,
        };
        self.key += 1;
        party_call(
            &mut self.world,
            self.owner_sign_in,
            self.key,
            ops::Op::ChangePolicy { change: people::PolicyChange::Role(role) },
        );
        assert_eq!(
            self.world.people_answers.last(),
            Some(&people::Reply::Outcome(people::Outcome::PolicyChanged { project: PROJECT }))
        );
    }
}

fn leaf() -> people::Member {
    agent(b"Child waiting for a decision", CHILD_BUDGET, 0, 0)
}

fn goal(allotment: u32, depth: u32) -> people::Member {
    agent(b"Collect the work", GOAL_BUDGET, allotment, depth)
}

fn agent(words: &[u8], spend: u64, allotment: u32, depth: u32) -> people::Member {
    let mut member = people_member(words, spend);
    member.authority.tools = core::ToolFamilies::JIG.message.0 | core::ToolFamilies::JIG.propose.0;
    if allotment != 0 {
        member.authority.delegation =
            people::Delegation { kinds: Box::new([people::Executor::Charter(CHARTER)]), tasks: allotment, depth };
    }
    member
}

fn run_for(world: &World, task: u64) -> (u64, u64) {
    world.assignments.iter().rev().find(|run| run.0 == task).copied().expect("task has a run")
}

fn run_call(world: &mut World, task: u64, op: ops::Op) {
    let (task, attempt) = run_for(world, task);
    world.send(world.run_act(
        core::CallKey { task, attempt, completion: 1, position: 0 },
        ReplyTo::new(Token::new(9001)),
        op,
        None,
    ));
}

fn party_call(world: &mut World, sign_in: u64, key: u8, op: ops::Op) {
    ask_as(world, sign_in, key, people::PartyIntent::one(ApplicationScope::Project(PROJECT), op));
}

fn plus(at: Wall, span: Duration) -> Wall {
    Wall::from_nanos(at.as_nanos() + span.as_nanos())
}

pub(super) fn fire_at(world: &mut World, at: Wall) {
    let (now, wall) = world.clocks();
    world.fire_due(now.saturating_add(Duration::from_nanos(at.as_nanos() - wall.as_nanos())), at);
}

fn final_role() -> Holder {
    Holder::Role { project: PROJECT, role: FINAL_ROLE }
}

fn placement(world: &World, task: u64) -> (Holder, u64, u64, Wall) {
    let row = world.domain.core().tasks.task(task).expect("live held task");
    let tasks::Escalation::Waiting { holder, revision, entry, since, .. } = row.escalation else {
        panic!("task {task} has no waiting escalation");
    };
    (holder, revision, entry, since)
}

#[test]
fn a_spent_milestone_passes_a_hold_to_its_requester() {
    let mut scenario = Scenario::new(17_260, ESCALATIONS);
    let (milestone, [child, _]) = scenario.spent_milestone();
    scenario.hold(child);

    let gathering = live_row(&scenario.world, milestone);
    assert_eq!(gathering.made - 1, SPENT_GATHERING_ALLOTMENT + 1);
    let (holder, revision, _, _) = placement(&scenario.world, child);
    assert_eq!(holder, Holder::Person(scenario.member));
    assert_eq!(
        inbox_objects(&mut scenario.world, scenario.member_sign_in, Group::Escalations),
        [InboxObject::Escalation { revision }]
    );
    assert_eq!(inbox_objects(&mut scenario.world, scenario.owner_sign_in, Group::Escalations).as_slice(), &[]);
}

#[test]
fn a_direct_goals_delegate_waits_at_the_goal() {
    let mut scenario = Scenario::new(17_261, ESCALATIONS);
    let goal = scenario.make(None, goal(EXHAUSTED_ALLOTMENT, 1));
    let child = scenario.make(Some(goal), leaf());
    scenario.hold(child);

    assert_eq!(placement(&scenario.world, child).0, Holder::Task(goal));
}

#[test]
fn a_direct_goals_hold_waits_at_its_requester() {
    let mut scenario = Scenario::new(17_262, ESCALATIONS);
    let goal = scenario.make(None, goal(EXHAUSTED_ALLOTMENT, 1));
    scenario.hold(goal);

    assert_eq!(placement(&scenario.world, goal).0, Holder::Person(scenario.member));
}

#[test]
fn a_spent_delegate_passes_a_hold_to_the_goal_above() {
    let mut scenario = Scenario::new(17_263, ESCALATIONS);
    let (goal, _, child) = scenario.under_spent_delegate();
    scenario.hold(child);

    assert_eq!(placement(&scenario.world, child).0, Holder::Task(goal));
}

fn question(world: &mut World, asker: u64, target: u64) -> u64 {
    run_call(
        world,
        asker,
        ops::Op::Message { task: target, kind: tasks::MessageKind::Question, words: QUESTION.into() },
    );
    let Some((_, _, core::CallPart::Sent { message, deferred: false, .. })) = world.answers.last() else {
        panic!("question: {:?}", world.answers.last());
    };
    *message
}

fn credit(world: &World, asker: u64, question: u64) -> &tasks::QuestionCredit {
    live_row(world, asker).questions.iter().find(|credit| credit.number == question).expect("open question")
}

fn task_inbox(world: &World, task: u64) -> Box<[tasks::Word]> {
    world.domain.core().tasks.run_context(task).expect("live task inbox").inbox
}

fn party_question(world: &mut World, asker: u64, question: u64, since: Wall, holder: Holder, sign_in: u64) {
    assert_eq!(
        credit(world, asker, question).offer,
        Some(tasks::QuestionOffer { holder, since, relay: None, holding: None, context: None })
    );
    assert_eq!(inbox_objects(world, sign_in, Group::Questions), [InboxObject::Question { message: question }]);
}

#[test]
fn a_question_passes_the_spent_ancestor_at_its_bound() {
    let mut scenario = Scenario::new(17_264, ESCALATIONS);
    let (goal, ancestor, asker) = scenario.under_spent_delegate();
    let world = &mut scenario.world;
    let (now, since) = world.clocks();
    world.set_clock(now, since);
    let question = question(world, asker, ancestor);

    let goal_at = plus(since, QUESTION_SPAN);
    fire_at(world, Wall::from_nanos(goal_at.as_nanos() - 1));
    let first = credit(world, asker, question);
    assert_eq!((first.answerer, &first.offer), (tasks::Party::Task(ancestor), &None));
    assert!(task_inbox(world, ancestor).iter().any(|word| word.number == question
        && word.kind == tasks::MessageKind::Question
        && word.from == tasks::Party::Task(asker)
        && word.words.as_ref() == QUESTION));

    fire_at(world, goal_at);
    let offer = credit(world, asker, question).offer.as_ref().expect("question offered onward");
    assert_eq!((offer.holder, offer.since), (Holder::Task(goal), goal_at));
    let relay = offer.relay.as_ref().expect("task's relay entry");
    assert!(task_inbox(world, goal).iter().any(|word| word.number == relay.entry
        && word.kind == tasks::MessageKind::PassedQuestion { question }
        && word.from == tasks::Party::Task(asker)
        && word.words.as_ref() == QUESTION));

    let person_at = plus(goal_at, QUESTION_SPAN);
    fire_at(world, person_at);
    party_question(world, asker, question, person_at, Holder::Person(scenario.member), scenario.member_sign_in);

    let role_at = plus(person_at, PARTY_SPAN);
    fire_at(world, role_at);
    party_question(world, asker, question, role_at, final_role(), scenario.owner_sign_in);
}

#[test]
fn the_role_keeps_its_hold_across_policy_change_and_restart() {
    const SEED: u64 = 17_265;
    const NO_ESCALATIONS: authority::Proposals = authority::Proposals(0);
    let mut scenario = Scenario::new(SEED, NO_ESCALATIONS);
    let (_, [first, later]) = scenario.spent_milestone();
    scenario.hold(first);
    let (_, revision, entry, since) = placement(&scenario.world, first);
    scenario.enable_member_escalations();
    scenario.world.restart_with(configuration(SEED, NO_ESCALATIONS).0);

    let world = &mut scenario.world;
    let expected = (final_role(), revision, entry, since);
    assert_eq!(placement(world, first), expected);
    let due = plus(since, ESCALATION_STALL);
    fire_at(world, due);
    assert_eq!(world.domain.core().inspection_wait_bound(first), None);
    assert_eq!(placement(world, first), expected);

    world.send(root::Event::CoreForTest(core::test_access::CoreEvent::Tasks(tasks::Event::HoldTask {
        task: later,
        why: tasks::Hold::Stopped,
    })));
    assert_eq!(placement(world, later).0, Holder::Person(scenario.member));
}
