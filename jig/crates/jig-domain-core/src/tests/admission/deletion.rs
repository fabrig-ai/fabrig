//! Core deletion decisions and kept-step recovery (jig/docs/design/domain/people/acts.md, 2).
use crate::engine::application;
use crate::engine::{Peer, Request};
use jig_domain_contract::{ops::Op, requests::ApplicationScope};

use crate::engine::store as engine_store;
use crate::tests::new_core;
use crate::tests::*;
use jig_domain_contract as contract;

fn core() -> (Core, Limits) {
    core_with_configured_connectors(&[1, 2])
}

fn core_with_configured_connectors(connectors: &[u16]) -> (Core, Limits) {
    let limits = limits();
    let mut configured = config(41);
    configured.connectors = Box::from(connectors);
    let mut core = core_with_config(configured, &limits);
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits.tasks };
    let mut out = Queue::uncapped();
    tasks::step(&mut core.tasks, &env, tasks::Event::Check, &mut out);
    tasks::step(&mut core.tasks, &env, tasks::Event::Restored, &mut out);
    (core, limits)
}

// These tests observe cancellation while the connector's close operation is still pending.
fn closing_core() -> (Core, Limits) {
    tree_core_with_kinds(Box::new([declared_write()]), Box::new([]))
}

fn closing_tree() -> (Core, Limits) {
    let (core, limits) = closing_core();
    (make_tree_in(core, &limits), limits)
}

fn environment(limits: &Limits) -> Env<Limits> {
    Env { now: Time::ZERO, wall: Wall::EPOCH, limits: *limits }
}

fn begin(core: &mut Core, limits: &Limits, project: u32, grace: Option<Duration>) -> (Queue<Work>, Queue<Output>) {
    let mut work = Queue::uncapped();
    let mut out = Queue::uncapped();
    deletion::begin(core, &environment(limits), &mut work, &mut out, Token::new(90), project, grace).unwrap();
    (work, out)
}

fn outcome(core: &Core, mut work: Queue<Work>) -> people::Outcome {
    let Some(Work::People(people::Event::Decided { request, outcome })) = work.pop() else {
        panic!("one deletion answer")
    };
    assert_eq!(core.flights.people_request(request).unwrap_or(request), Token::new(90));
    assert!(work.is_empty());
    outcome
}

fn collect(mut out: Queue<Output>) -> Box<[Output]> {
    let mut requests = List::with_capacity(out.len());
    while let Some(request) = out.pop() {
        requests.push(request).unwrap();
    }
    requests.into_boxed()
}

fn removed_policy(request: &Output) -> bool {
    match request {
        Output::Port(Request::AskApplication(_)) => unreachable!("this fixture does not judge party acts"),
        Output::Port(Request::Write(Write::Erase(Key::People(people::Key::Policy(1))))) => true,
        Output::Port(
            Request::Write(_) | Request::Ask(..) | Request::AskDecided(..) | Request::Held(_) | Request::Now(_),
        )
        | Output::Host(_) => false,
    }
}

fn contains_policy(requests: &[Output]) -> bool {
    for request in requests {
        if removed_policy(request) {
            return true;
        }
    }
    false
}

fn closing(core: &Core, task: u64) -> bool {
    match core.tasks.task(task).unwrap().phase {
        tasks::Phase::Closing(_) | tasks::Phase::Ended(_) => true,
        tasks::Phase::Waiting | tasks::Phase::Active(_) | tasks::Phase::Held { .. } => false,
    }
}

fn only_decided(out: Queue<Output>) {
    assert!(out.is_empty());
}

fn released_connectors(requests: &[Output]) -> Box<[u16]> {
    let mut connectors = List::uncapped();
    for request in requests {
        if let Output::Port(Request::Ask(
            contract::Connector(connector),
            contract::Ask::Lifecycle(contract::lifecycle::Ask::ReleaseProject { project }),
        )) = request
        {
            assert_eq!(*project, 1);
            connectors.push(*connector).unwrap();
        }
    }
    connectors.into_boxed()
}

fn project_act(project: u32, op: Op) -> people::DeploymentIntent {
    people::DeploymentIntent { scope: ApplicationScope::Project(project), op }
}

#[test]
fn removing_a_project_closes_it_and_answers_in_one_decision() {
    let (mut core, limits) = closing_tree();
    let mut work = Queue::uncapped();
    let mut out = Queue::uncapped();
    crate::routing::party::deployment_acts::route(
        &mut core,
        &environment(&limits),
        &mut work,
        &mut out,
        Token::new(90),
        project_act(1, Op::RemoveProject { grace: None }),
    );
    assert_eq!(outcome(&core, work), people::Outcome::ProjectRemoved { project: 1 });
    assert!(!core.open_project(1));
    assert!(!core.projects.numbers().as_slice().contains(&1));
    assert!(core.project_name(1).is_none());
    assert!(core.authority.policy(1).is_some());
    for number in 1..=4 {
        assert!(closing(&core, number));
    }
}

#[test]
fn an_owners_ask_removes_it_and_a_members_is_refused() {
    for role in [people::Role::Owner, people::Role::Member] {
        let (mut core, limits) = core();
        let mut child = Queue::uncapped();
        child.push(people::Request::Route {
            request: Token::new(90),
            person: 1,
            project: 1,
            role: Some(role),
            intent: Box::new(jig_domain_people::PartyIntent::one(
                ApplicationScope::Project(1),
                Op::RemoveProject { grace: None },
            )),
            models: Box::new([]),
        });
        let mut work = Queue::uncapped();
        let _requests = crate::routing::party::people::tag_people(&mut core, &environment(&limits), child, &mut work);
        if role == people::Role::Owner {
            assert_eq!(outcome(&core, work), people::Outcome::ProjectRemoved { project: 1 });
            assert!(!core.open_project(1));
        } else {
            assert_eq!(outcome(&core, work), people::Outcome::refused(people::Refusal::Role { held: Some(role) }));
            assert!(core.open_project(1));
        }
    }
}

fn owner_remove(core: &mut Core, limits: &Limits) -> people::Outcome {
    let mut child = Queue::uncapped();
    child.push(people::Request::Route {
        request: Token::new(90),
        person: 1,
        project: 1,
        role: Some(people::Role::Owner),
        intent: Box::new(jig_domain_people::PartyIntent::one(
            ApplicationScope::Project(1),
            Op::RemoveProject { grace: None },
        )),
        models: Box::new([]),
    });
    let mut work = Queue::uncapped();
    let requests = crate::routing::party::people::tag_people(core, &environment(limits), child, &mut work);
    let answer = outcome(core, work);
    if let people::Outcome::Refused(_) = answer {
        assert!(requests.is_empty(), "refusal writes no deletion");
    }
    answer
}

#[test]
fn an_owner_cannot_remove_a_live_chat() {
    let (mut core, limits) = core();
    make_task(&mut core, &limits, 12);
    let before = core.tasks.task(12).unwrap().clone();
    let answer = owner_remove(&mut core, &limits);
    assert_eq!(answer, people::Outcome::refused(people::Refusal::LiveTasks { tasks: Box::new([12]), more: 0 }));
    assert!(core.open_project(1));
    let Document::Frame(frame) = make(&core, &limits, 1, &Subject::Frame { party: 1 }, &window(), Wall::EPOCH).unwrap()
    else {
        panic!("frame")
    };
    assert_eq!(frame.projects.get(0).unwrap().project, 1);
    assert!(core.people.deletions().is_empty());
    assert!(!core.projects.deletions().contains(1));
    assert_eq!(core.tasks.task(12), Some(&before));
}

#[test]
fn an_owners_refusal_names_only_live_roots_lowest_first() {
    let (mut core, limits) = conversation_tree();
    let mut rows = List::uncapped();
    for number in [4, 3, 2, 1] {
        let mut row = core.tasks.task(number).unwrap().clone();
        row.number = if number == 1 { 12 } else { number + 14 };
        row.root = 12;
        if number == 1 {
            row.delegates = Box::new([16, 17, 18]);
        } else {
            row.requester = tasks::Party::Task(12);
            row.funder = tasks::Funder::Task(12);
        }
        rows.push(row).unwrap();
    }
    let mut goal = core.tasks.task(1).unwrap().clone();
    goal.number = 15;
    goal.root = 15;
    goal.delegates = Box::new([]);
    goal.flags.conversation = false;
    goal.tracked = Some(1);
    rows.push(goal).unwrap();
    fixtures::restore(&mut core, &limits, rows.into_boxed());
    assert_eq!(
        owner_remove(&mut core, &limits),
        people::Outcome::refused(people::Refusal::LiveTasks { tasks: Box::new([12, 15]), more: 0 })
    );
    assert!(core.open_project(1));
    for number in [12, 15, 16, 17, 18] {
        assert!(!closing(&core, number));
    }
}

#[test]
fn an_owners_refusal_bounds_the_named_live_roots() {
    let (mut core, mut limits) = core();
    make_task(&mut core, &limits, 12);
    let original = core.tasks.task(12).unwrap().clone();
    limits.tasks.tasks = 40;
    limits.tasks.project_tasks = 40;
    let mut rows = List::uncapped();
    for number in (1..=34).rev() {
        let mut row = original.clone();
        row.number = number;
        row.root = number;
        rows.push(row).unwrap();
    }
    fixtures::restore(&mut core, &limits, rows.into_boxed());
    let answer = owner_remove(&mut core, &limits);
    let mut expected = List::with_capacity(people::NAMED_TASKS);
    for number in 1..=u64::from(people::NAMED_TASKS) {
        expected.push(number).unwrap();
    }
    assert_eq!(answer, people::Outcome::refused(people::Refusal::LiveTasks { tasks: expected.into_boxed(), more: 2 }));
    assert!(core.open_project(1));
}

#[test]
fn a_closing_chat_is_live_until_it_has_ended() {
    let (mut core, limits) = core();
    make_task(&mut core, &limits, 12);
    send_task(
        &mut core,
        &limits,
        tasks::Event::Cancel {
            reply_to: ReplyTo::new(Token::new(1)),
            by: tasks::Party::Person(1),
            operation: tasks::Cancel { task: 12, reason: Box::new([]), grace: None, message: None },
        },
    );
    assert!(closing(&core, 12));
    assert_eq!(
        owner_remove(&mut core, &limits),
        people::Outcome::refused(people::Refusal::LiveTasks { tasks: Box::new([12]), more: 0 })
    );
    send_task(&mut core, &limits, tasks::Event::EffectsSettled { task: 12 });
    send_task(&mut core, &limits, tasks::Event::Settled { task: 12 });
    assert!(core.tasks.task(12).is_none());
    assert_eq!(owner_remove(&mut core, &limits), people::Outcome::ProjectRemoved { project: 1 });
}

#[test]
fn a_chat_finishing_under_a_grace_is_live() {
    let (mut core, limits) = conversation_tree();
    send_task(
        &mut core,
        &limits,
        tasks::Event::Cancel {
            reply_to: ReplyTo::new(Token::new(1)),
            by: tasks::Party::Person(1),
            operation: tasks::Cancel { task: CHAT, reason: Box::new([]), grace: Some(GRACE), message: Some(1) },
        },
    );
    assert!(core.tasks.task(CHAT).unwrap().grace.is_some());
    assert_eq!(
        owner_remove(&mut core, &limits),
        people::Outcome::refused(people::Refusal::LiveTasks { tasks: Box::new([1]), more: 0 })
    );
    assert!(core.open_project(1));
}

#[test]
fn an_owners_grace_at_the_bound_is_admitted_and_kept() {
    let (mut core, limits) = core();
    let mut child = Queue::uncapped();
    child.push(people::Request::Route {
        request: Token::new(90),
        person: 1,
        project: 1,
        role: Some(people::Role::Owner),
        intent: Box::new(jig_domain_people::PartyIntent::one(
            ApplicationScope::Project(1),
            Op::RemoveProject { grace: Some(limits.tasks.grace) },
        )),
        models: Box::new([]),
    });
    let mut work = Queue::uncapped();
    let _requests = crate::routing::party::people::tag_people(&mut core, &environment(&limits), child, &mut work);
    assert_eq!(outcome(&core, work), people::Outcome::ProjectRemoved { project: 1 });
    assert!(!core.open_project(1));
    assert_eq!(core.people.deletions().get(&1).unwrap().grace, Some(limits.tasks.grace));
}

#[test]
fn a_grace_past_the_bound_is_refused_and_nothing_is_deleted() {
    for owner in [false, true] {
        let (mut core, limits) = if owner { core() } else { make_tree() };
        let grace = Some(Duration::from_nanos(limits.tasks.grace.as_nanos() + 1));
        let mut work = Queue::uncapped();
        let mut out = Queue::uncapped();
        if owner {
            let mut child = Queue::uncapped();
            child.push(people::Request::Route {
                request: Token::new(90),
                person: 1,
                project: 1,
                role: Some(people::Role::Owner),
                intent: Box::new(jig_domain_people::PartyIntent::one(
                    ApplicationScope::Project(1),
                    Op::RemoveProject { grace },
                )),
                models: Box::new([]),
            });
            out = crate::routing::party::people::tag_people(&mut core, &environment(&limits), child, &mut work);
        } else {
            crate::routing::party::deployment_acts::route(
                &mut core,
                &environment(&limits),
                &mut work,
                &mut out,
                Token::new(90),
                project_act(1, Op::RemoveProject { grace }),
            );
        }
        assert_eq!(
            outcome(&core, work),
            people::Outcome::refused(people::Refusal::Limit { which: people::LimitKind::Grace })
        );
        assert!(core.open_project(1));
        assert!(!core.projects.deletions().contains(1));
        assert!(core.people.deletions().is_empty());
        assert!(out.is_empty());
        if !owner {
            for number in 1..=4 {
                assert!(!closing(&core, number));
            }
        }
    }
}

#[test]
fn a_deletion_keeps_its_grace_through_each_step() {
    let (mut core, limits) = core();
    let grace = Some(limits.tasks.grace);
    let _started = begin(&mut core, &limits, 1, grace);
    assert_eq!(core.people.deletions().get(&1).unwrap().grace, grace);
    let mut out = Queue::uncapped();
    deletion::tasks_erased(&mut core, &environment(&limits), &mut out, 1);
    assert_eq!(core.people.deletions().get(&1).unwrap().step, people::DeletionStep::Rows);
    assert_eq!(core.people.deletions().get(&1).unwrap().grace, grace);
    let _settled = settle_notes(&mut core, &limits, out);
    assert_eq!(core.people.deletions().get(&1).unwrap().step, people::DeletionStep::Release);
    assert_eq!(core.people.deletions().get(&1).unwrap().grace, grace);
}

const CHAT: u64 = 1;
const DELEGATES: [u64; 3] = [2, 3, 4];
const PLAIN_ROOT: u64 = 5;
const CHAT_GROUP: u32 = 4; // The conversation and its three delegates.
const GRACE: Duration = Duration::from_secs(5);

fn conversation_tree() -> (Core, Limits) {
    let (mut core, mut limits) = closing_tree();
    limits.people.operations = CHAT_GROUP + 1; // Room for the chat group and the plain root.
    restore_conversation(&mut core, &limits, CHAT);
    (core, limits)
}

fn restore_conversation(core: &mut Core, limits: &Limits, chat: u64) {
    let mut rows = List::with_capacity(limits.tasks.tasks);
    for task in core.tasks.view_tasks() {
        let mut row = core.tasks.task(task.number).unwrap().clone();
        if task.number == chat {
            row.flags.conversation = true;
            row.flags.ended_by = tasks::EndedBy::Requester;
            row.phase = tasks::Phase::Active(tasks::Active::Running { attempt: 1 });
        }
        rows.push(row).unwrap();
    }
    let ledger = *core.tasks.funding(tasks::Funder::Period { project: 1, period: 1 }).unwrap();
    core.tasks = fixtures::fresh_tasks(core, limits);
    send_task(core, limits, tasks::Event::Restore { record: tasks::Stored::Ledger(ledger) });
    for row in rows.into_boxed() {
        send_task(core, limits, tasks::Event::Restore { record: tasks::Stored::Live(Box::new(row)) });
    }
    send_task(core, limits, tasks::Event::Check);
    send_task(core, limits, tasks::Event::Restored);
}

fn assert_chat_grace(core: &Core, grace: Duration) {
    let row = core.tasks.task(CHAT).unwrap();
    assert!(!closing(core, CHAT));
    let finish = row.grace.as_ref().expect("conversation asked to finish");
    assert_eq!(finish.until, Wall::from_nanos(grace.as_nanos()));
    assert_eq!(finish.by, tasks::Party::Deployment { project: 1 });
    assert!(finish.reason.is_empty());
    assert_ne!(finish.message, 0);
    for delegate in DELEGATES {
        assert!(closing(core, delegate));
    }
}

fn add_plain_root(core: &mut Core, limits: &Limits) {
    let root = new_row(core, PLAIN_ROOT, tasks::Funder::Period { project: 1, period: 1 }, None);
    fixtures::make_batch(core, limits, tasks::Party::Person(1), Box::new([root]));
}

#[test]
fn a_deleted_projects_conversation_is_asked_to_finish_within_the_grace() {
    let (mut core, limits) = conversation_tree();
    add_plain_root(&mut core, &limits);
    let _started = begin(&mut core, &limits, 1, Some(GRACE));
    assert_chat_grace(&core, GRACE);
    assert!(closing(&core, PLAIN_ROOT));
    assert!(core.tasks.task(PLAIN_ROOT).unwrap().grace.is_none());
}

#[test]
fn a_root_finishing_under_a_grace_is_not_asked_again() {
    let (mut core, limits) = conversation_tree();
    let _started = begin(&mut core, &limits, 1, Some(GRACE));
    let messages = core.counters.deployment.messages;
    let resumed = resume_fleet(&mut core, &environment(&limits));
    assert!(resumed.is_empty());
    assert_eq!(core.counters.deployment.messages, messages);
    assert_chat_grace(&core, GRACE);
}

fn resume_graced(core: &mut Core, limits: &Limits, grace: Duration) {
    deletion::restore_project(core, 1, people::DeletionStep::Tasks, Some(grace));
    core.lifecycle.script_mut().place_in_phase(crate::start::Phase::Open);
    let closed = resume_fleet(core, &environment(limits));
    assert!(closed.is_empty());
    assert!(core.tasks.task(CHAT).unwrap().grace.is_none());
    let mut out = Queue::uncapped();
    let crate::start::Action::Idle = core.start_done(&environment(limits), crate::start::Phase::Open, &mut out) else {
        panic!("open completes the start")
    };
    let _opened = resume_fleet(core, &environment(limits));
}

#[test]
fn a_kept_deletion_resumes_with_its_grace() {
    let (mut core, limits) = conversation_tree();
    resume_graced(&mut core, &limits, GRACE);
    assert_chat_grace(&core, GRACE);
}

#[test]
fn a_kept_grace_past_a_lowered_bound_is_given_as_that_bound() {
    let (mut core, mut limits) = conversation_tree();
    limits.tasks.grace = GRACE;
    resume_graced(&mut core, &limits, Duration::from_nanos(GRACE.as_nanos() + 1));
    assert_chat_grace(&core, GRACE);
}

#[test]
fn a_full_compound_leaves_the_next_root_for_later() {
    let (mut core, mut limits) = conversation_tree();
    add_plain_root(&mut core, &limits);
    limits.people.operations = CHAT_GROUP;
    let _started = begin(&mut core, &limits, 1, Some(GRACE));
    assert_chat_grace(&core, GRACE);
    assert!(!closing(&core, PLAIN_ROOT));
    let _resumed = resume_fleet(&mut core, &environment(&limits));
    assert!(closing(&core, PLAIN_ROOT));
}

#[test]
fn a_conversation_group_waits_for_room_in_the_next_compound() {
    const NEXT_CHAT: u64 = 5;
    const NEXT_DELEGATE: u64 = 6;
    let (mut core, limits) = conversation_tree();
    let next = new_row(&core, NEXT_CHAT, tasks::Funder::Period { project: 1, period: 1 }, None);
    fixtures::make_batch(&mut core, &limits, tasks::Party::Person(1), Box::new([next]));
    let delegate = new_row(&core, NEXT_DELEGATE, tasks::Funder::Task(NEXT_CHAT), None);
    fixtures::make_batch(&mut core, &limits, tasks::Party::Task(NEXT_CHAT), Box::new([delegate]));
    restore_conversation(&mut core, &limits, NEXT_CHAT);
    // Five operations hold the first group of four, but cannot split the next group of two.
    let _started = begin(&mut core, &limits, 1, Some(GRACE));
    assert_chat_grace(&core, GRACE);
    assert!(core.tasks.task(NEXT_CHAT).unwrap().grace.is_none());
    assert!(!closing(&core, NEXT_CHAT));
    assert!(!closing(&core, NEXT_DELEGATE));
    let _resumed = resume_fleet(&mut core, &environment(&limits));
    assert!(core.tasks.task(NEXT_CHAT).unwrap().grace.is_some());
    assert!(closing(&core, NEXT_DELEGATE));
}

#[test]
fn a_deletion_restored_from_people_keeps_its_grace() {
    let (mut core, limits) = conversation_tree();
    let mut out = Queue::uncapped();
    people::step(
        &mut core.people,
        &Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits.people },
        people::Event::Deleting { project: 1, step: Some(people::DeletionStep::Tasks), grace: Some(GRACE) },
        &mut out,
    );
    assert!(deletion::restored(&mut core));
    let _resumed = resume_fleet(&mut core, &environment(&limits));
    assert_chat_grace(&core, GRACE);
}

#[test]
fn a_conversation_larger_than_the_compound_bound_is_cancelled_alone() {
    let (mut core, mut limits) = conversation_tree();
    add_plain_root(&mut core, &limits);
    limits.people.operations = 2; // Below the chat's group, with room for an unrelated root.
    let _started = begin(&mut core, &limits, 1, Some(GRACE));
    let row = core.tasks.task(CHAT).unwrap();
    assert!(!closing(&core, CHAT));
    assert!(row.grace.is_some());
    assert!(!closing(&core, PLAIN_ROOT));
    for delegate in DELEGATES {
        assert!(!closing(&core, delegate));
    }
}

#[test]
fn an_exhausted_message_counter_cancels_the_conversation_without_grace() {
    let (mut core, limits) = conversation_tree();
    core.counters.deployment.messages = u64::MAX;
    let _started = begin(&mut core, &limits, 1, Some(GRACE));
    assert!(closing(&core, CHAT));
    assert!(core.tasks.task(CHAT).unwrap().grace.is_none());
    for delegate in DELEGATES {
        assert!(closing(&core, delegate));
    }
}

#[test]
fn removing_an_unknown_or_deleting_project_is_refused_unknown() {
    let (mut core, limits) = core();
    let _started = begin(&mut core, &limits, 1, None);
    for project in [1, 99] {
        let mut work = Queue::uncapped();
        let mut out = Queue::uncapped();
        crate::routing::party::deployment_acts::route(
            &mut core,
            &environment(&limits),
            &mut work,
            &mut out,
            Token::new(90),
            project_act(project, Op::RemoveProject { grace: None }),
        );
        assert_eq!(outcome(&core, work), people::Outcome::refused(people::Refusal::Unknown));
        assert!(out.is_empty());
    }
}

#[test]
fn live_roots_past_the_operation_bound_are_cancelled_next() {
    let (mut core, mut limits) = closing_core();
    limits.people.operations = 1;
    let first = new_row(&core, 1, tasks::Funder::Period { project: 1, period: 1 }, None);
    let second = new_row(&core, 2, tasks::Funder::Period { project: 1, period: 1 }, None);
    fixtures::make_batch(&mut core, &limits, tasks::Party::Person(1), Box::new([first, second]));
    let _started = begin(&mut core, &limits, 1, None);
    assert!(closing(&core, 1));
    assert!(!closing(&core, 2));
    let _resumed = resume_fleet(&mut core, &environment(&limits));
    assert!(closing(&core, 2));
}

#[test]
fn the_steps_run_in_order_and_the_row_goes_last() {
    let (mut core, limits) = core();
    let _started = begin(&mut core, &limits, 1, None);
    assert!(core.authority.policy(1).is_some());
    let mut out = Queue::uncapped();
    deletion::tasks_erased(&mut core, &environment(&limits), &mut out, 1);
    let requests = settle_notes(&mut core, &limits, out);
    assert!(contains_policy(&requests));
    let mut reports = 0_u32;
    for request in &requests {
        if let Output::Port(Request::Now(Peer::Application(application::Out::FundingPolicy {
            project,
            period_spend,
        }))) = request
        {
            assert_eq!((*project, *period_spend), (1, None));
            reports = reports.checked_add(1).expect("one report per erased policy");
        }
    }
    assert_eq!(reports, 1, "erasing the policy tells the application once");
    assert!(core.authority.policy(1).is_none());
    assert!(core.projects.permissions(1).is_none());
    assert!(core.projects.overrides(1).is_none());
    assert_eq!(released_connectors(&requests).as_ref(), &[1, 2]);
    // Completion is idempotent even when a connector repeats its acknowledgement.
    let _first = deletion::released(&mut core, &environment(&limits), 1, 1);
    assert!(core.projects.deletions().contains(1));
    let _duplicate = deletion::released(&mut core, &environment(&limits), 1, 1);
    let _last = deletion::released(&mut core, &environment(&limits), 2, 1);
    assert!(!core.projects.deletions().contains(1));
    assert!(!core.open_project(1));
}

#[test]
fn every_connector_is_asked_and_the_row_waits_for_all() {
    let (mut core, limits) = core();
    let _started = begin(&mut core, &limits, 1, None);
    let mut out = Queue::uncapped();
    deletion::tasks_erased(&mut core, &environment(&limits), &mut out, 1);
    assert_eq!(released_connectors(&settle_notes(&mut core, &limits, out)).as_ref(), &[1, 2]);
    let first = deletion::released(&mut core, &environment(&limits), 2, 1);
    assert!(first.is_empty());
    let unknown = deletion::released(&mut core, &environment(&limits), 99, 1);
    assert!(unknown.is_empty());
    let _last = deletion::released(&mut core, &environment(&limits), 1, 1);
    let repeated = deletion::released(&mut core, &environment(&limits), 1, 1);
    assert!(repeated.is_empty());
}

#[test]
fn close_and_adopt_on_a_closed_project_are_refused_unknown() {
    let (mut core, limits) = make_tree();
    let _started = begin(&mut core, &limits, 1, None);
    for act in [
        project_act(1, Op::Close { task: 1, grace: None, reason: Box::new([]) }),
        project_act(
            1,
            Op::Adopt {
                adoption: people::Adoption {
                    resource: people::ResourceName { connector: 1, path: Box::new([]) },
                    role: people::ResourceRole::Context,
                    options: Box::new([]),
                },
            },
        ),
    ] {
        let mut work = Queue::uncapped();
        let mut out = Queue::uncapped();
        crate::routing::party::deployment_acts::route(
            &mut core,
            &environment(&limits),
            &mut work,
            &mut out,
            Token::new(90),
            act,
        );
        assert_eq!(outcome(&core, work), people::Outcome::refused(people::Refusal::Unknown));
        assert!(out.is_empty());
    }
}

#[test]
fn a_period_or_recurring_start_for_a_closed_project_decides_nothing() {
    let (mut core, limits) = core();
    let authority = new_row(&core, 1, tasks::Funder::Period { project: 1, period: 1 }, None).authority;
    let _started = begin(&mut core, &limits, 1, None);
    let out = step(
        &mut core,
        &environment(&limits),
        CoreEvent::Application(application::In::Period { project: 1, period: 2, budget: 1, next: None }),
    );
    only_decided(out);
    let out = step(
        &mut core,
        &environment(&limits),
        CoreEvent::Application(application::In::StartRecurring {
            project: 1,
            authority,
            template: tasks::RecurringTemplate { key: 1, batch: Box::new([]), overlap: tasks::RecurringOverlap::Skip },
        }),
    );
    only_decided(out);
    assert!(core.tasks.recurring_tasks(1).is_empty());
}

fn restored_projects() -> (Core, Limits) {
    let mut limits = limits();
    limits.authority.projects = 2;
    let mut config = config(41);
    let value = policy::snapshot(&config.seed_projects[0].policy.policy, &[], &[]).unwrap();
    config.seed_projects = Box::new([]);
    let mut core = new_core(config, &limits).unwrap();
    core.counters.deployment.projects = 2;
    let _start = core.start_begin(false, Wall::EPOCH);
    core.restore_core(CoreRecord::Deployment(core.counters.deployment()), &limits);
    assert!(core.restore_policy(&limits, 1, Box::from("Tally"), value.clone()));
    assert!(core.restore_policy(&limits, 2, Box::from("tally"), value));
    (core, limits)
}

#[test]
fn a_freed_name_restores_beside_its_new_holder() {
    let (mut core, limits) = restored_projects();
    // People projects the committed deletion row after the policy rows load.
    deletion::restore_project(&mut core, 1, people::DeletionStep::Tasks, None);
    let mut out = Queue::uncapped();
    let env = environment(&limits);
    let crate::start::Action::Step(crate::start::Phase::LoadInbox) =
        core.start_done(&env, crate::start::Phase::LoadCore, &mut out)
    else {
        panic!("loaded policies and deletions precede inbox")
    };
    assert_eq!(core.projects.numbers().as_slice(), &[2]);
    assert!(core.project_name(1).is_none());
    assert_eq!(core.project_name(2).unwrap(), "tally");
    assert!(!core.open_project(1));
    assert!(core.open_project(2));
}

#[test]
fn a_kept_deletion_resumes_at_its_tasks_step_after_open() {
    let (mut core, limits) = closing_tree();
    deletion::restore_project(&mut core, 1, people::DeletionStep::Tasks, None);
    core.lifecycle.script_mut().place_in_phase(crate::start::Phase::Open);
    let _closed = resume_fleet(&mut core, &environment(&limits));
    assert!(!closing(&core, 1));
    let mut out = Queue::uncapped();
    let crate::start::Action::Idle = core.start_done(&environment(&limits), crate::start::Phase::Open, &mut out) else {
        panic!("open completes the start")
    };
    let _opened = resume_fleet(&mut core, &environment(&limits));
    assert!(closing(&core, 1));
    assert!(core.authority.policy(1).is_some());
}

#[test]
fn a_kept_deletion_resumes_at_its_rows_step_after_open() {
    let (mut core, limits) = core();
    deletion::restore_project(&mut core, 1, people::DeletionStep::Rows, None);
    core.lifecycle.script_mut().place_in_phase(crate::start::Phase::Open);
    let closed = resume_fleet(&mut core, &environment(&limits));
    let closed = collect(closed);
    assert!(!contains_policy(&closed));
    assert!(released_connectors(&closed).is_empty());
    assert!(core.authority.policy(1).is_some());
    let mut out = Queue::uncapped();
    let crate::start::Action::Idle = core.start_done(&environment(&limits), crate::start::Phase::Open, &mut out) else {
        panic!("open completes the start")
    };
    let opened = resume_fleet(&mut core, &environment(&limits));
    assert!(contains_policy(&collect(opened)));
    assert!(core.authority.policy(1).is_none());
}

#[test]
fn a_kept_deletion_resumes_at_its_release_step_after_open() {
    let (mut core, limits) = core();
    deletion::restore_project(&mut core, 1, people::DeletionStep::Release, None);
    core.lifecycle.script_mut().place_in_phase(crate::start::Phase::Open);
    let closed = resume_fleet(&mut core, &environment(&limits));
    let closed = collect(closed);
    assert!(!contains_policy(&closed));
    assert!(released_connectors(&closed).is_empty());
    let mut out = Queue::uncapped();
    let crate::start::Action::Idle = core.start_done(&environment(&limits), crate::start::Phase::Open, &mut out) else {
        panic!("open completes the start")
    };
    let opened = resume_fleet(&mut core, &environment(&limits));
    assert_eq!(released_connectors(&collect(opened)).as_ref(), &[1, 2]);
    let again = resume_fleet(&mut core, &environment(&limits));
    assert!(released_connectors(&collect(again)).is_empty());
}

#[test]
fn the_load_and_link_start_checks_names_after_hiding_deletions() {
    for deleting in [false, true] {
        let (mut core, limits) = restored_projects();
        core.lifecycle.script_mut().place_in_phase(crate::start::Phase::LoadCore);
        if deleting {
            deletion::restore_project(&mut core, 1, people::DeletionStep::Tasks, None);
        }
        let mut out = Queue::uncapped();
        let action = core.start_done(&environment(&limits), crate::start::Phase::LoadCore, &mut out);
        if deleting {
            assert_eq!(core.start_phase(), Some(crate::start::Phase::LoadInbox));
            assert!(core.start_failure().is_none());
        } else {
            let crate::start::Action::Refused(crate::start::Failure::ProjectPolicy { project: 1 }) = action else {
                panic!("two open projects cannot share a name")
            };
        }
    }
}

#[test]
fn a_load_and_link_deletion_waits_until_open_completes() {
    let (mut core, limits) = core();
    deletion::restore_project(&mut core, 1, people::DeletionStep::Release, None);
    core.lifecycle.script_mut().place_in_phase(crate::start::Phase::Open);
    let closed = resume_fleet(&mut core, &environment(&limits));
    assert!(released_connectors(&collect(closed)).is_empty());
    let mut out = Queue::uncapped();
    let _opened = core.start_done(&environment(&limits), crate::start::Phase::Open, &mut out);
    let opened = resume_fleet(&mut core, &environment(&limits));
    assert_eq!(released_connectors(&collect(opened)).as_ref(), &[1, 2]);
}

fn settle_notes(core: &mut Core, limits: &Limits, mut pending: Queue<Output>) -> Box<[Output]> {
    let mut requests = List::uncapped();
    while let Some(request) = pending.pop() {
        if let Output::Port(Request::Held(held)) = &request
            && let Peer::Store(engine_store::Out::Load { load: owner, range: engine_store::Range::Notes(_) }) = held
        {
            let mut follow = crate::routing::step_store(core, &environment(limits), point_answer(*owner, None, false));
            while let Some(request) = follow.pop() {
                pending.push(request);
            }
        }
        requests.push(request).unwrap();
    }
    requests.into_boxed()
}

#[test]
fn a_deletion_without_connectors_finishes_after_its_notes() {
    let (mut core, limits) = core_with_configured_connectors(&[]);
    let _started = begin(&mut core, &limits, 1, None);
    let mut out = Queue::uncapped();
    deletion::tasks_erased(&mut core, &environment(&limits), &mut out, 1);
    let requests = settle_notes(&mut core, &limits, out);
    assert!(released_connectors(&requests).is_empty());
    assert!(!core.projects.deletions().contains(1));
}

#[test]
fn a_kept_deletion_advances_after_fleet_inputs_and_timers() {
    for timer in [false, true] {
        let (mut core, limits) = core();
        let _started = begin(&mut core, &limits, 1, None);
        let metered =
            crate::routing::step_store(&mut core, &environment(&limits), crate::engine::store::In::Fill { bytes: 1 });
        only_decided(metered);
        let requests = if timer {
            fire(&mut core, &environment(&limits), Timer::Tasks)
        } else {
            step(
                &mut core,
                &environment(&limits),
                CoreEvent::Fleet(fleet::Event::Acknowledge { run: Token::new(99), attempt: Token::new(1) }),
            )
        };
        let mut loads = 0_u32;
        for request in collect(requests) {
            if let Output::Port(Request::Held(held)) = request
                && let Peer::Store(engine_store::Out::Load { range: engine_store::Range::Read(range), .. }) = held
                && range.scope == crate::reads::Scope::TaskSummaries
            {
                loads += 1;
            }
        }
        assert_eq!(loads, 1, "a kept deletion resumes its ended-task walk, timer={timer}");
    }
}

#[test]
fn project_erasure_erases_its_newest_charter_set() {
    use crate::tests::project_charters::{erased, set};
    let (mut core, limits) = core();
    let env = environment(&limits);
    drop(step(
        &mut core,
        &env,
        CoreEvent::Application(application::In::Charters { set: set(1), followers: Box::new([]) }),
    ));
    assert_eq!(core.project_charters(1), 1);
    let (_answer, mut out) = begin(&mut core, &limits, 1, None);
    deletion::tasks_erased(&mut core, &env, &mut out, 1);
    assert!(erased(&out, 1));
    assert_eq!(core.project_charters(1), 0);
}
