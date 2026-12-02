//! Open failures and their intended outcomes (jig/docs/design/domain/testing-fakes.md, 1.3).
use jig_core_world::{
    fixtures::{ask, ask_as, delegate, finish_chat, goal, live_row, member, second_party},
    world::{Setup, World},
};
use jig_domain_contract::ops;
use jig_domain_core as core;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use jig_test_domain as root;
use jig_test_profile::fixtures::{Goal, people_member, person_unchanged};
use skein_lib::{Duration, ReplyTo, Token, Wall};

const PACE: Duration = Duration::from_secs(30 * 60); // holdings.md, 6
const SEED: u64 = 43_431_577;
const PROJECT: u32 = 1;
const QUESTION: &[u8] = b"May I proceed?\nMore detail.";

fn running(world: &World, task: u64) -> (u64, u64) {
    *world.assignments.iter().rev().find(|(number, _)| *number == task).expect("task assigned")
}

fn park(world: &mut World, run: (u64, u64), read: Option<u64>) {
    if read.is_some() {
        world.send(root::Event::Turn {
            channel: Token::new(7),
            task: run.0,
            attempt: run.1,
            turn: 1,
            cumulative: 0,
            read,
            transcript: b"read the question".as_slice().into(),
            opens_window: true,
            refused: Box::new([]),
        });
    }
    world.send(root::Event::Answer {
        channel: Token::new(7),
        task: run.0,
        attempt: run.1,
        cumulative: 0,
        end: tasks::End::Parked,
        read,
        refused: Box::new([]),
    });
}

fn made(world: &World) -> u64 {
    let Some(people::Reply::Outcome(people::Outcome::Created { first, last, .. })) = world.people_answers.last() else {
        panic!("goal created: {:?}", world.people_answers.last())
    };
    assert_eq!(first, last);
    *first
}

fn park_reminder(world: &mut World, prior: (u64, u64), question: u64, previous_entry: u64) -> ((u64, u64), u64) {
    let next = world.assignment();
    let next_run = (next.task, next.attempt);
    assert_eq!(next_run.0, prior.0);
    assert!(next_run.1 > prior.1, "the reminder wakes a fresh run");
    let [reminder] = next.messages.as_ref() else { panic!("one holding reminder") };
    assert_eq!(reminder.kind, tasks::MessageKind::QuestionReminder { question });
    assert!(reminder.number > previous_entry);
    assert_eq!(live_row(world, next_run.0).tries(), tasks::Tries::NONE);
    let number = reminder.number;
    park(world, next_run, Some(number));
    assert_eq!(live_row(world, next_run.0).phase, tasks::Phase::Active(tasks::Active::Idle));
    (next_run, number)
}

/// P43: a watched child awaiting this coordinator's answer cannot wake it by
/// finishing. The coordinator gets a reminder at the park and every 30 minutes
/// until the child's question passes up at its bound, without a try spent.
#[test]
fn a_coordinator_watching_its_asker_is_woken() {
    let (mut configuration, mut limits) = jig_core_world::faults::plan_fixture(SEED);
    configuration.core.defaults.charters[0].policy.resume = false;
    limits.engine.tasks.inbox_bytes = 2048;
    let mut world = World::new(Setup { seed: SEED, configuration: Some(configuration), limits, ..Setup::default() });
    finish_chat(&mut world, 0, b"done");
    let create = goal(
        &world,
        PROJECT,
        b"coordinate the child".as_slice().into(),
        people::TaskExecutor::Agent { charter: 1 },
        Goal { budget: 100, ..Goal::default() },
    );
    ask(&mut world, 80, create);
    let coordinator = made(&world);
    let first = running(&world, coordinator);
    assert!(!world.assigned.as_ref().expect("coordinator assigned").run.policy.resume);
    let child = member(&world, tasks::Executor::Agent { charter: 1 }, b"ask before proceeding");
    let child = delegate(&mut world, first, 1, child);
    let subscription = tasks::Subscription {
        number: 980,
        kind: tasks::SubscriptionKind::Task { target: child, held: false, result: true },
    };
    world.send(jig_test_domain::test_support::drive(jig_test_domain::test_support::task_input(
        tasks::Event::Subscribe {
            reads_project: false,
            reply_to: ReplyTo::new(Token::new(980)),
            task: coordinator,
            subscription,
        },
    )));
    assert!(live_row(&world, coordinator).subscriptions.contains(&subscription));
    park(&mut world, first, None);
    assert_eq!(live_row(&world, coordinator).phase, tasks::Phase::Active(tasks::Active::Idle));
    let child_run = running(&world, child);
    world.send(world.run_act(
        core::CallKey { task: child, attempt: child_run.1, completion: 1, position: 0 },
        ReplyTo::new(Token::new(981)),
        ops::Op::Message { task: coordinator, kind: tasks::MessageKind::Question, words: QUESTION.into() },
        None,
    ));
    assert!(!live_row(&world, child).questions.is_empty(), "child question admitted: {:?}", world.answers);
    let question = live_row(&world, child).questions.first().expect("child asked its requester").number;
    park(&mut world, child_run, None);
    assert_eq!(live_row(&world, child).phase, tasks::Phase::Active(tasks::Active::Idle));
    let woken = running(&world, coordinator);
    assert_ne!(woken, first, "the question wakes the coordinator once");
    assert_eq!(live_row(&world, coordinator).due_reason, tasks::Why::Message { message: question });
    park(&mut world, woken, Some(question));

    let (mut last_run, mut last_entry) = park_reminder(&mut world, woken, question, question);

    let waits = world.domain.core().waits(child);
    let wait = waits.own.iter().find(|wait| wait.kind == core::WaitKind::Question).expect("child waits for its answer");
    let core::Bound::At { at: bound, then: core::AtBound::PassUp } = wait.bound else { panic!("question passes up") };
    let (mut now, wall) = world.clocks();
    let mut at = wall.as_nanos() + PACE.as_nanos();
    assert!(at < bound.as_nanos(), "P43 leaves time for paced reminders");
    while at < bound.as_nanos() {
        now = now.saturating_add(PACE);
        world.fire_due(now, Wall::from_nanos(at));
        (last_run, last_entry) = park_reminder(&mut world, last_run, question, last_entry);
        at += PACE.as_nanos();
    }
    let before = Wall::from_nanos(bound.as_nanos() - 1);
    let (now, wall) = world.clocks();
    let before_now = now.saturating_add(Duration::from_nanos(before.as_nanos() - wall.as_nanos()));
    world.fire_due(before_now, before);
    let row = live_row(&world, coordinator);
    assert_eq!(row.phase, tasks::Phase::Active(tasks::Active::Idle));
    assert_eq!(row.tries(), tasks::Tries::NONE);
    assert_eq!(running(&world, coordinator), last_run, "no extra run between the last paced reminder and the bound");
    let credit = live_row(&world, child).questions.first().expect("question remains open");
    assert_eq!(credit.number, question);
    assert!(credit.offer.is_none());

    world.fire_due(before_now.saturating_add(Duration::from_nanos(1)), bound);
    assert!(live_row(&world, child).questions[0].offer.is_some(), "the bound passes the question up");
    world.close();
}

// A goal can retain more per-task spend than its maker's present role. Create
// it as a maintainer, then narrow that party to member, without altering the
// existing goal. The owner has a smaller per-task bound too (40 versus 60).
fn retained_goal() -> (World, u64, u64, u64) {
    let (configuration, limits) = jig_core_world::peers::fixture(SEED, 0);
    let mut world = World::new(Setup { seed: SEED, configuration: Some(configuration), limits, ..Setup::default() });
    let owner = world.sign_in.expect("owner signed in");
    finish_chat(&mut world, 0, b"done");
    let maker = second_party(&mut world, b"goal-maker", people::Role::Maintainer);
    let mut member = people_member(b"finish before deadline", 60);
    member.authority.deadline = Some(Wall::from_nanos(1_000_000_000));
    member.label = jig_client_test_records::GOAL;
    member.tracked = Some(1);
    member.flags.listed = true;
    ask_as(
        &mut world,
        maker,
        81,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(PROJECT),
            jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(Box::new([member])) },
        ),
    );
    let task = made(&world);
    let tasks::Party::Person(person) = live_row(&world, task).requester else { panic!("party's goal") };
    ask_as(
        &mut world,
        owner,
        82,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(PROJECT),
            jig_domain_contract::ops::Op::SetRoles {
                holdings: Box::new([
                    people::Holding { person: 1, role: people::Role::Owner },
                    people::Holding { person, role: people::Role::Member },
                ]),
            },
        ),
    );
    assert_eq!(
        world.people_answers.last(),
        Some(&people::Reply::Outcome(people::Outcome::RolesSet { project: PROJECT }))
    );
    assert_eq!(live_row(&world, task).numbers.budget, 60);
    (world, owner, maker, task)
}

fn deadline_change(world: &World, task: u64, deadline: Wall) -> people::Amendment {
    let mut change = person_unchanged(b"more time");
    let mut authority = people_member(b"", live_row(world, task).authority.budget.spend).authority;
    authority.deadline = Some(deadline);
    change.authority = Some(authority);
    change
}

/// S15: the party that started a goal can extend its passed deadline. The goal
/// holds authority beyond its party's role because the role was narrowed after
/// the goal started. Today whole-authority admission refuses the unchanged
/// per-task spend, rather than judging the later deadline.
#[test]
#[ignore = "S15, open: provider failures (jig/docs/design/domain/testing-fakes.md, 1.3)"]
fn a_party_extends_its_goals_deadline() {
    let (mut world, _, maker, task) = retained_goal();
    let run = running(&world, task);
    world.await_timer(task);
    park(&mut world, run, None);
    world.advance(Duration::from_secs(2));
    assert!(matches!(live_row(&world, task).phase, tasks::Phase::Held { why: tasks::Hold::Deadline, .. }));
    let deadline = Wall::from_nanos(10_000_000_000);
    let amendment = deadline_change(&world, task, deadline);
    let row = live_row(&world, task);
    let (revision, hold) = (row.revisions.spec, row.revisions.hold);
    ask_as(
        &mut world,
        maker,
        83,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(PROJECT),
            jig_domain_contract::ops::Op::Amend {
                task,
                revision,
                change: jig_domain_contract::ops::Amending::People {
                    amendment: Box::new(amendment),
                    release: Some(hold),
                },
            },
        ),
    );
    assert_eq!(
        world.people_answers.last(),
        Some(&people::Reply::Outcome(people::Outcome::Amended { task, released: true })),
        "only the deadline widens; retained spend is not a new grant"
    );
    assert_eq!(live_row(&world, task).authority.budget.deadline, Some(deadline));
    assert!(matches!(live_row(&world, task).phase, tasks::Phase::Active(_)), "the goal goes on");
    assert_ne!(running(&world, task), run);
    world.close();
}

/// P77: an owner's deadline widening applies without a self-proposal. The goal
/// holds authority beyond its party's role because the role was narrowed after
/// the goal started, and beyond role 0's per-task spend too. A proposal reaching
/// that owner must be acceptable; today admission refuses the unchanged spend.
#[test]
#[ignore = "P77, open: provider failures (jig/docs/design/domain/testing-fakes.md, 1.3)"]
fn an_owners_widening_is_never_proposed_to_itself() {
    let (mut world, owner, maker, task) = retained_goal();
    let deadline = Wall::from_nanos(10_000_000_000);
    let amendment = deadline_change(&world, task, deadline);
    let revision = live_row(&world, task).revisions.spec;
    ask_as(
        &mut world,
        owner,
        83,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(PROJECT),
            jig_domain_contract::ops::Op::Amend {
                task,
                revision,
                change: jig_domain_contract::ops::Amending::People { amendment: Box::new(amendment), release: None },
            },
        ),
    );
    assert_eq!(
        world.people_answers.last(),
        Some(&people::Reply::Outcome(people::Outcome::Amended { task, released: false })),
        "an owner's widening must apply without proposing it to that same owner"
    );
    assert_eq!(live_row(&world, task).authority.budget.deadline, Some(deadline));
    let amendment = deadline_change(&world, task, Wall::from_nanos(20_000_000_000));
    let revision = live_row(&world, task).revisions.spec;
    ask_as(
        &mut world,
        maker,
        84,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(PROJECT),
            jig_domain_contract::ops::Op::Propose {
                reason: b"please extend".as_slice().into(),
                as_holder: false,
                proposed: jig_domain_contract::ops::Proposed::Amend { task, revision, amendment: Box::new(amendment) },
            },
        ),
    );
    let Some(people::Reply::Outcome(people::Outcome::Proposed { proposal, to: 0 })) =
        world.people_answers.last().cloned()
    else {
        panic!("proposal reaches the owner: {:?}", world.people_answers.last())
    };
    let tasks::Party::Person(person) = live_row(&world, task).requester else { panic!("party's goal") };
    ask_as(
        &mut world,
        owner,
        85,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(PROJECT),
            jig_domain_contract::ops::Op::DecideProposal {
                proposer: people::Proposer::Party(person),
                proposal,
                decision: people::ProposalDecision::Accept,
                running: None,
            },
        ),
    );
    assert!(
        matches!(
            world.people_answers.last(),
            Some(people::Reply::Outcome(people::Outcome::ProposalDecided {
                choice: people::ProposalChoice::Accepted,
                ..
            }))
        ),
        "a proposal reaches a role whose acceptance applies it: {:?}",
        world.people_answers.last()
    );
    assert_eq!(live_row(&world, task).authority.budget.deadline, Some(Wall::from_nanos(20_000_000_000)));
    world.close();
}
