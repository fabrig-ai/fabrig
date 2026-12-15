use jig_domain_tasks::{
    self as tasks, Active, Amendment, Cancel, Class, Closing, End, Ending, Event, Hold, Key, Operation, Party, Phase,
    Refusal, Release, Stage, Status, Stored, TaskResult, Was,
};
use jig_tasks_world::{LIMITS, PERSON, PERSON_PARTY, Reply, World, response, task};
use skein_lib::List;

const KEPT: u64 = 1;
const DEPENDENCY: u64 = 2;
const SEED: u64 = 870;
// One amendment followed by one release.
const PAIR: u32 = 2;

fn amendment(world: &World, release: bool) -> Amendment {
    Amendment {
        wake_mark: None,
        cadence: None,
        name: None,
        tracked: None,
        addressed: None,
        instructions: None,
        release: release.then_some(world.record(KEPT).revisions.hold),
        spec: None,
        wake: None,
        dependencies: Some(Box::new([DEPENDENCY])),
        authority: None,
        llm: None,
        reason: Box::new([]),
    }
}

fn pair() -> World {
    let mut world = World::new(SEED, LIMITS);
    world.make(PERSON_PARTY, vec![task(KEPT, &[]), task(DEPENDENCY, &[])]);
    world
}

fn keep(world: &mut World, release: bool) -> Reply {
    amend(world, amendment(world, release))
}

fn amend(world: &mut World, amendment: Amendment) -> Reply {
    let message = world.record(KEPT).last_message + 1;
    response(world, |reply_to| Event::Amend {
        reads_project: false,
        operation: tasks::Amend { funder: None, task: KEPT, message, stop_run: false, amendment: Box::new(amendment) },
        places: Box::new([]),
        reply_to,
        by: PERSON_PARTY,
    })
}

fn unclaimable(world: &mut World) {
    assert_eq!(world.record(KEPT).phase, Phase::Active(Active::Idle));
    assert!(!world.activations.contains(&KEPT));
    assert!(!world.runs.contains_key(&KEPT));
    let attempt = world.record(KEPT).attempt + 1;
    assert!(matches!(response(world, |reply_to| Event::Claim { sources: None,
            fresh: None,
            session_end: None, offered: jig_domain_tasks::Reasons::ALL, reasons: jig_domain_tasks::Reasons::FIRST,
        reply_to, task: KEPT, attempt, resumed: false, budget: 1, account: None, writes: Box::new([]),
    }), Reply::Refused(problem) if problem.why == Refusal::State));
}

#[test]
fn a_kept_agents_retry_alarm_leaves_it_idle_without_a_claim() {
    let mut world = pair();
    world.claim_task(KEPT);
    world.terminal(KEPT, End::Failed(Class::Transient));
    keep(&mut world, false);
    world.advance();
    unclaimable(&mut world);
}

#[test]
fn a_held_kept_agent_releases_idle_without_a_claim() {
    let mut world = pair();
    world.send(Event::HoldTask { task: KEPT, why: Hold::Budget });
    keep(&mut world, false);
    world.activations.clear();
    release(&mut world);
    unclaimable(&mut world);
}

fn release(world: &mut World) -> Reply {
    response(world, |reply_to| Event::Release {
        reply_to,
        by: PERSON_PARTY,
        operation: Release { task: KEPT, revision: None, again: None, message: None },
    })
}

#[test]
fn an_amendment_adding_a_dependency_and_releasing_keeps_the_agent_idle() {
    let mut world = pair();
    world.send(Event::HoldTask { task: KEPT, why: Hold::Budget });
    world.activations.clear();
    assert_eq!(keep(&mut world, true), Reply::Done);
    assert_eq!(world.record(KEPT).waiting_on.as_ref(), [DEPENDENCY]);
    unclaimable(&mut world);
}

#[test]
fn a_compound_amendment_then_release_keeps_the_agent_idle() {
    let mut world = pair();
    world.send(Event::HoldTask { task: KEPT, why: Hold::Budget });
    world.activations.clear();
    let mut operations = List::with_capacity(PAIR);
    operations
        .push(Operation::Amend(tasks::Amend {
            funder: None,
            task: KEPT,
            message: 1,
            stop_run: false,
            amendment: Box::new(amendment(&world, false)),
        }))
        .expect("amendment fixture");
    operations
        .push(Operation::Release(Release { task: KEPT, revision: None, again: None, message: None }))
        .expect("release fixture");
    assert_eq!(
        response(&mut world, |reply_to| Event::Compound {
            reply_to,
            by: PERSON_PARTY,
            project: 1,
            operations,
            period: 0,
            pool_budget: 1_000,
            period_budget: 10_000,
        }),
        Reply::Done
    );
    unclaimable(&mut world);
}

fn kept_running() -> World {
    let mut world = pair();
    world.claim_fresh(KEPT);
    keep(&mut world, false);
    world
}

fn finish_failed(world: &mut World, task: u64) {
    world.terminal(
        task,
        End::Finished { result: TaskResult::Failure { reason: Box::from(&b"failed"[..]) }, cancel_delegates: false },
    );
}

fn cancel(world: &mut World, task: u64) {
    response(world, |reply_to| Event::Cancel {
        reply_to,
        by: PERSON_PARTY,
        operation: Cancel { task, reason: Box::new([]), grace: None, message: None },
    });
}

fn end_dependency(world: &mut World, how: Status) {
    match how {
        Status::Cancelled => cancel(world, DEPENDENCY),
        Status::Failed => {
            world.claim_fresh(DEPENDENCY);
            finish_failed(world, DEPENDENCY);
        }
        Status::Done => panic!("the dependency ends unsuccessfully"),
    }
    world.settle(DEPENDENCY);
}

fn result() -> TaskResult {
    TaskResult::Report { raised: Box::new([]), words: Box::from(&b"finished"[..]) }
}

fn held_finish(how: Status) -> World {
    let mut world = kept_running();
    end_dependency(&mut world, how);
    // The dependency hold stops the still-live run, but its successful terminal can arrive first.
    world.terminal(KEPT, End::Finished { result: result(), cancel_delegates: false });
    world
}

#[test]
fn releasing_a_saved_success_reholds_it_at_a_fresh_revision() {
    for how in [Status::Cancelled, Status::Failed] {
        let mut world = held_finish(how);
        let revision = world.record(KEPT).revisions.hold;
        assert_eq!(release(&mut world), Reply::Done);
        let row = world.record(KEPT);
        assert_eq!(
            row.phase,
            Phase::Held {
                was: Was::Closing(Closing { stage: Stage::Delegates, ending: Ending::Done(result()) }),
                why: Hold::Dependency(DEPENDENCY),
                source: None,
            }
        );
        assert_eq!(row.revisions.hold, revision + 1);
        assert!(!world.closing.contains(&KEPT));
        assert!(!world.results.contains_key(&KEPT));
    }
}

#[test]
fn dropping_the_cancelled_dependency_lets_release_settle_the_saved_success() {
    let mut world = held_finish(Status::Cancelled);
    let mut remove = amendment(&world, false);
    remove.dependencies = Some(Box::new([]));
    assert_eq!(amend(&mut world, remove), Reply::Done);
    assert_eq!(release(&mut world), Reply::Done);
    world.settle(KEPT);
    assert_eq!(world.results.get(&KEPT), Some(&Ending::Done(result())));
}

#[test]
fn releasing_a_saved_cancellation_settles_despite_the_failed_dependency() {
    let mut world = kept_running();
    cancel(&mut world, KEPT);
    world.send(Event::HoldTask { task: KEPT, why: Hold::Budget });
    world.terminal(KEPT, End::Parked);
    end_dependency(&mut world, Status::Failed);
    assert_eq!(release(&mut world), Reply::Done);
    world.settle(KEPT);
    assert!(matches!(world.results.get(&KEPT), Some(Ending::Cancelled { .. })));
}

#[test]
fn restored_due_and_preparing_kept_agents_resume_idle_without_claims() {
    for phase in [Active::Due, Active::Preparing] {
        let mut world = pair();
        keep(&mut world, false);
        let Some(Stored::Live(row)) = world.records.get_mut(&Key::Live(KEPT)) else { panic!("kept fixture") };
        row.phase = Phase::Active(phase);
        world.restart();
        unclaimable(&mut world);
    }
}

#[test]
fn a_restored_kept_backoff_keeps_its_alarm_and_then_becomes_idle() {
    let mut world = pair();
    world.claim_task(KEPT);
    world.terminal(KEPT, End::Failed(Class::Transient));
    keep(&mut world, false);
    let phase = world.record(KEPT).phase.clone();
    world.restart();
    assert_eq!(world.record(KEPT).phase, phase);
    world.advance();
    unclaimable(&mut world);
}

#[test]
fn an_escalation_release_reholds_a_circle_and_keeps_its_queue_place() {
    use jig_domain_tasks::{EscalationDecision, EscalationHolder, HoldKind, Holding, Name, ResourceKind, Taken};
    use skein_lib::Duration;
    const WAITER: u64 = 3;
    const LATER: u64 = 4;
    const ENTRY: u64 = 100;
    const PREREQUISITE: u64 = 5;
    let mut world = World::new(SEED, LIMITS);
    world.configure_holds(1, vec![ResourceKind { kind: 1, hold: HoldKind::Exclusive { taken: Taken::Waits } }]);
    let holding =
        Holding::Write { resource: Name { connector: 1, path: Box::new([Box::new([1])]) }, kind: 1, idle_bound: None };
    let mut holder = task(KEPT, &[]);
    holder.holdings = Box::new([holding.clone()]);
    world.make(PERSON_PARTY, vec![holder, task(DEPENDENCY, &[])]);
    let mut waiter = task(WAITER, &[PREREQUISITE]);
    waiter.holdings = Box::new([holding.clone()]);
    world.make(Party::Task(DEPENDENCY), vec![task(PREREQUISITE, &[]), waiter]);
    keep(&mut world, false);
    world.finish_task(PREREQUISITE);
    let place = world.record(WAITER).hold_wait_since;
    let revision = world.record(WAITER).escalation.revision();
    world.send(Event::RoutedEscalation {
        task: WAITER,
        revision,
        holder: EscalationHolder::Person(PERSON),
        entry: ENTRY,
    });
    let reply_to = world.to();
    world.stage(Event::DecideEscalation {
        reply_to,
        task: WAITER,
        revision,
        by: jig_domain_tasks::EscalationDecider::Person(PERSON),
        entry: None,
        decision: EscalationDecision::Release,
    });
    world.durable();
    // Crash after committing the decision and before delivering its reply.
    world.restart();
    assert!(matches!(world.record(WAITER).phase, Phase::Held { why: Hold::Circle, .. }));
    assert_eq!(world.record(WAITER).hold_wait_since, place);
    world.elapse(Duration::from_secs(1));
    let mut later = task(LATER, &[]);
    later.holdings = Box::new([holding]);
    world.make(PERSON_PARTY, vec![later]);
    let mut remove = amendment(&world, false);
    remove.dependencies = Some(Box::new([]));
    let message = world.record(KEPT).last_message + 1;
    response(&mut world, |reply_to| Event::Amend {
        reads_project: false,
        operation: tasks::Amend { funder: None, task: KEPT, message, stop_run: false, amendment: Box::new(remove) },
        places: Box::new([]),
        reply_to,
        by: PERSON_PARTY,
    });
    assert_eq!(world.record(WAITER).phase, Phase::Waiting);
    assert_eq!(world.record(WAITER).hold_wait_since, place);
    assert_eq!(world.record(WAITER).hold_bound_since, Some(world.env.wall));
    assert!(world.record(LATER).hold_wait_since > place);
    world.finish_task(KEPT);
    assert!(world.record(WAITER).holds_taken);
    assert!(!world.record(LATER).holds_taken);
}
