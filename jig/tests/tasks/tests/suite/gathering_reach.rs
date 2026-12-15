//! Steering through a live gathering (jig/docs/design/domain/tasks/gatherings.md, 6).
use super::{child, finish, gathering, recipe, work};
use crate::questions::message;
use jig_domain_tasks::{self as t, Event, Funder, Party, Refusal};
use jig_tasks_world::{LIMITS, PERSON, PERSON_PARTY, Reply, World, response, task};
use skein_lib::{Duration, Wall};

const C: u64 = 1;
const G: u64 = 2;
const A: u64 = 3;
const B: u64 = 4;
const D: u64 = 5;
const X: u64 = 6;
const MEASURED: u64 = 7;
const D_CHILD: u64 = 8;
const C2: u64 = 9;
const ASKER: u64 = 10;
const WAITER: u64 = 11;
const PROJECT: u32 = 1;
const STEER: Party = Party::Task(C);
const JOIN: &[u8] = b"join";
const WORD: u64 = 101;
const QUESTION: u64 = 102;
const ANSWER: u64 = 103;
const CONDITION: u64 = 104;
const AMENDMENT: u64 = 105;
const WIDENED: u64 = 50;
const WHY: &[u8] = b"wait for the report";

fn budget(member: &mut t::New, amount: u64) {
    member.authority.budget.spend = amount;
    member.numbers.budget = amount;
}

fn subordinate(number: u64, parent: u64, amount: u64, depth: u32) -> t::New {
    let mut member = child(number);
    member.funder = Funder::Task(parent);
    budget(&mut member, amount);
    member.authority.delegation.depth = depth;
    member
}

fn joined(number: u64) -> t::New {
    let mut member = subordinate(number, G, 20, 1);
    member.recipe = Some(JOIN.into());
    member
}

fn procedure(number: u64, parent: u64) -> t::New {
    let mut member = subordinate(number, parent, 5, 0);
    member.executor = t::Executor::Procedure { connector: 1, code: 1 };
    member
}

fn world() -> World {
    let mut world = World::new(942, t::Limits { result_bytes: 64, references: 1, ..LIMITS });
    world.carve_pool(0, 1_000);
    let mut conversation = task(C, &[]);
    conversation.flags.ended_by = t::EndedBy::Requester;
    conversation.flags.conversation = true;
    budget(&mut conversation, 20);
    assert_eq!(world.make(PERSON_PARTY, vec![conversation]), Reply::Made(vec![C]));

    let mut root = gathering();
    root.number = G;
    root.funder = Funder::Pool { project: PROJECT, person: PERSON, period: 0 };
    root.authority.delegation.depth = 2;
    let mut start = recipe(b"start", &root);
    start.gathers = Some(JOIN.into());
    work(&mut root, b"collect", Box::new([start, recipe(JOIN, &joined(A))]));
    assert_eq!(world.make_with_maker(STEER, Some(PERSON), vec![root]), Reply::Made(vec![G]));
    assert_eq!(world.make(Party::Task(G), vec![joined(A), joined(B), joined(D)]), Reply::Made(vec![A, B, D]));
    assert_eq!(world.make(Party::Task(A), vec![procedure(X, A)]), Reply::Made(vec![X]));
    world
}

fn introduce(world: &mut World, by: u64, left: u64, right: u64) -> Reply {
    response(world, |reply_to| Event::Introduce { reply_to, by, left, right })
}

fn held_question(world: &mut World, holder: u64) {
    assert_eq!(world.make(Party::Task(holder), vec![subordinate(ASKER, holder, 5, 0)]), Reply::Made(vec![ASKER]));
    world.claim_task(holder);
    world.claim_task(ASKER);
    assert_eq!(message(world, Party::Task(ASKER), holder, QUESTION, t::MessageKind::Question), Reply::Done);
}

fn defer(world: &mut World, holder: u64, target: u64) -> Reply {
    let at = world.env.wall;
    response(world, |reply_to| Event::Defer {
        reply_to,
        project: PROJECT,
        task: holder,
        attempt: u32::try_from(holder).expect("scripted attempt"),
        asker: ASKER,
        question: QUESTION,
        until: t::DeferUntil::Task { task: target },
        words: WHY.into(),
        at,
        bound: Some(Wall::from_nanos(Duration::from_secs(8 * 60 * 60).as_nanos())),
        subscription: Some(CONDITION),
        reads_project: false,
    })
}

fn refused_defer(world: &mut World, holder: u64, target: u64) {
    let reply = defer(world, holder, target);
    let Reply::Refused(problem) = reply else { panic!("expected a refusal for {target}, got {reply:?}") };
    assert_eq!(problem.deferral_check(), Some(t::DeferralRefusal::TaskNotWork { task: target }));
    assert!(world.record(holder).subscriptions.is_empty());
}

fn amend(world: &mut World, by: Party, target: u64, after: Option<&[u64]>, spend: Option<u64>) -> Reply {
    let authority = spend.map(|spend| {
        let mut authority = world.record(target).authority.clone();
        authority.budget.spend = spend;
        authority
    });
    let message = world.record(target).last_message.max(AMENDMENT) + 1;
    response(world, |reply_to| Event::Amend {
        reply_to,
        by,
        reads_project: false,
        places: Box::new([]),
        operation: t::Amend {
            task: target,
            message,
            stop_run: false,
            funder: None,
            amendment: Box::new(t::Amendment {
                cadence: None,
                name: None,
                tracked: None,
                addressed: None,
                release: None,
                instructions: None,
                spec: None,
                wake: None,
                wake_mark: None,
                dependencies: after.map(Into::into),
                authority,
                llm: None,
                reason: WHY.into(),
            }),
        },
    })
}

fn release(world: &mut World, by: Party, target: u64) -> Reply {
    let revision = world.record(target).revisions.hold;
    response(world, |reply_to| Event::Release {
        reply_to,
        by,
        operation: t::Release { task: target, revision: Some(revision), again: None, message: None },
    })
}

fn measure(world: &mut World, by: Party, task: u64) -> Reply {
    response(world, |reply_to| Event::Measure { reply_to, by, task })
}

fn cancel_by(world: &mut World, by: Party, task: u64) -> Reply {
    response(world, |reply_to| Event::Cancel {
        reply_to,
        by,
        operation: t::Cancel { task, reason: WHY.into(), grace: None, message: None },
    })
}

fn refused(reply: Reply, why: Refusal) {
    let Reply::Refused(problem) = reply else { panic!("expected {why:?}, got {reply:?}") };
    assert_eq!(problem.why, why);
}

fn left(world: &World, task: u64) -> u64 {
    let t::Numbers { budget, spent, spent_below, reserved } = world.record(task).numbers;
    budget - spent - spent_below - reserved
}

#[test]
fn a_task_talks_to_and_introduces_its_gatherings_delegates_without_keeping_references() {
    let mut world = world();
    let refs = world.record(C).references.clone();
    assert_eq!(message(&mut world, STEER, A, WORD, t::MessageKind::Words), Reply::Done);
    assert!(world.record(A).inbox.iter().any(|word| word.number == WORD && word.from == STEER));
    assert_eq!(message(&mut world, STEER, A, QUESTION, t::MessageKind::Question), Reply::Done);
    assert_eq!(
        message(&mut world, Party::Task(A), C, ANSWER, t::MessageKind::Answer { question: QUESTION }),
        Reply::Done
    );
    assert!(world.record(C).inbox.iter().any(|word| word.number == ANSWER && word.from == Party::Task(A)));
    assert_eq!(introduce(&mut world, C, A, B), Reply::Done);
    assert_eq!(world.record(A).references.as_ref(), &[B]);
    assert_eq!(world.record(B).references.as_ref(), &[A]);
    assert_eq!(world.record(C).references, refs);
}

#[test]
fn a_task_defers_a_question_until_its_gatherings_delegate_ends() {
    let mut world = world();
    held_question(&mut world, C);
    assert_eq!(defer(&mut world, C, A), Reply::Done);
    assert_eq!(
        world.record(C).subscriptions.as_ref(),
        &[t::Subscription {
            number: CONDITION,
            kind: t::SubscriptionKind::Task { target: A, held: false, result: true },
        }]
    );
    assert_eq!(cancel_by(&mut world, Party::Task(A), X), Reply::Done);
    world.settle(X);
    finish(&mut world, A, t::TaskResult::Report { raised: Box::new([]), words: b"done".as_slice().into() });
    let line = world.record(C).question_lines.iter().find(|line| line.message == QUESTION).expect("held question");
    let deferral = line.holding.as_ref().and_then(|holding| holding.deferral.as_ref()).expect("deferral");
    assert!(deferral.met.is_some());
    assert!(world.record(C).subscriptions.is_empty());
}

#[test]
fn a_task_batches_and_amends_waits_on_its_gatherings_delegates() {
    let mut world = world();
    let mut waiter = subordinate(WAITER, C, 5, 0);
    waiter.dependencies = Box::new([A]);
    assert_eq!(world.make(STEER, vec![waiter]), Reply::Made(vec![WAITER]));
    assert_eq!(world.record(WAITER).waiting_on.as_ref(), &[A]);
    assert_eq!(amend(&mut world, STEER, B, Some(&[A]), None), Reply::Done);
    assert_eq!(world.record(B).waiting_on.as_ref(), &[A]);
    assert!(world.records.values().any(|row| matches!(row,
        t::Stored::History(history) if history.task == B && history.by == STEER && history.change == t::Change::Amended)));
}

#[test]
fn a_task_uses_its_gatherings_budget_to_widen_a_delegate() {
    let mut world = world();
    let before = left(&world, G);
    let caller = world.record(C).numbers;
    let budget = world.record(A).numbers.budget;
    assert!(WIDENED > caller.budget);
    assert_eq!(amend(&mut world, STEER, A, None, Some(WIDENED)), Reply::Done);
    assert_eq!(world.record(A).funder, Funder::Task(G));
    assert_eq!(world.record(A).numbers.budget, WIDENED);
    assert_eq!(left(&world, G), before - (WIDENED - budget));
    assert_eq!(world.record(C).numbers, caller);
    let beyond = WIDENED + left(&world, G) + 1;
    assert_eq!(
        amend(&mut world, STEER, A, None, Some(beyond)),
        Reply::Refused(t::Problem::new(Some(A), Refusal::Funding))
    );
    assert_eq!(world.record(A).numbers.budget, WIDENED);
    assert!(world.records.values().any(|row| matches!(row,
        t::Stored::History(history) if history.task == A && history.by == STEER && history.change == t::Change::Amended)));
}

#[test]
fn a_task_releases_measures_and_cancels_its_gatherings_delegates() {
    let mut world = world();
    world.send(Event::HoldTask { task: A, why: t::Hold::Stopped });
    assert_eq!(release(&mut world, STEER, A), Reply::Done);
    assert!(matches!(world.record(A).phase, t::Phase::Active(_)));
    assert_eq!(world.make(Party::Task(G), vec![procedure(MEASURED, G)]), Reply::Made(vec![MEASURED]));
    world.send(Event::HoldTask { task: MEASURED, why: t::Hold::Procedure });
    assert_eq!(world.procedure_due(MEASURED), None);
    assert_eq!(measure(&mut world, STEER, MEASURED), Reply::Done);
    assert!(world.procedure_due(MEASURED).is_some());
    assert_eq!(world.make(Party::Task(D), vec![procedure(D_CHILD, D)]), Reply::Made(vec![D_CHILD]));
    assert_eq!(cancel_by(&mut world, STEER, D), Reply::Done);
    for task in [D_CHILD, D] {
        world.settle(task);
        assert!(matches!(world.results[&task], t::Ending::Cancelled { .. }));
    }
}

#[test]
fn steering_stops_at_a_gatherings_delegates_but_an_amended_wait_goes_deeper() {
    let mut world = world();
    held_question(&mut world, C);
    world.send(Event::HoldTask { task: X, why: t::Hold::Procedure });
    refused(message(&mut world, STEER, X, WORD, t::MessageKind::Words), Refusal::Reference);
    refused(introduce(&mut world, C, X, B), Refusal::Reference);
    refused_defer(&mut world, C, X);
    refused(amend(&mut world, STEER, X, Some(&[B]), None), Refusal::Reference);
    refused(release(&mut world, STEER, X), Refusal::Reference);
    refused(measure(&mut world, STEER, X), Refusal::Reference);
    refused(cancel_by(&mut world, STEER, X), Refusal::Reference);
    assert_eq!(amend(&mut world, STEER, B, Some(&[X]), None), Reply::Done);
    assert_eq!(world.record(B).waiting_on.as_ref(), &[X]);
}

#[test]
fn moving_a_live_gathering_to_the_party_ends_the_old_requesters_reach() {
    let mut world = world();
    held_question(&mut world, C);
    assert_eq!(message(&mut world, STEER, A, WORD, t::MessageKind::Words), Reply::Done);
    assert_eq!(
        response(&mut world, |reply_to| Event::Move {
            reply_to,
            operation: t::Move { task: G, reason: WHY.into() },
            person: PERSON,
            period: 0,
            pool_budget: 1_000,
            period_budget: 10_000,
        }),
        Reply::Done
    );
    assert_eq!(world.record(G).requester, PERSON_PARTY);
    assert_eq!(world.record(C).references.as_ref(), &[G]);
    refused(message(&mut world, STEER, A, ANSWER, t::MessageKind::Words), Refusal::Reference);
    refused_defer(&mut world, C, A);
}

#[test]
fn an_ended_gathering_no_longer_gives_reach_to_a_former_delegate() {
    let mut world = world();
    held_question(&mut world, C);
    assert_eq!(response(&mut world, |reply_to| Event::Conclude { reply_to, by: PERSON, task: G }), Reply::Done);
    assert_eq!(cancel_by(&mut world, STEER, D), Reply::Done, "concluding isn't ending");
    assert_eq!(cancel_by(&mut world, STEER, B), Reply::Done);
    assert_eq!(cancel_by(&mut world, Party::Task(A), X), Reply::Done);
    world.settle(X);
    finish(&mut world, A, t::TaskResult::Report { raised: Box::new([]), words: b"done".as_slice().into() });
    for task in [D, B, G] {
        world.settle(task);
    }
    assert!(matches!(world.results[&G], t::Ending::Done(_)));
    refused(message(&mut world, STEER, A, WORD, t::MessageKind::Words), Refusal::Unknown);
    refused_defer(&mut world, C, A);
}

#[test]
fn an_unrelated_task_cannot_act_through_someone_elses_gathering() {
    let mut world = world();
    assert_eq!(world.make(PERSON_PARTY, vec![task(C2, &[])]), Reply::Made(vec![C2]));
    held_question(&mut world, C2);
    let outside = Party::Task(C2);
    refused(message(&mut world, outside, A, WORD, t::MessageKind::Words), Refusal::Reference);
    refused_defer(&mut world, C2, A);
    refused(introduce(&mut world, C2, A, B), Refusal::Reference);
    refused(amend(&mut world, outside, A, Some(&[B]), None), Refusal::Reference);
    refused(cancel_by(&mut world, outside, A), Refusal::Reference);
}
