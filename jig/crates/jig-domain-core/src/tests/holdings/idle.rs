//! A connector's idle bound is evaluated by jig's wall timer, not by connector polling.
use super::{
    Core, CoreEvent, Env, Limits, Output, ReplyTo, Time, Timer, Token, Wall, contract, fire, fixtures, new_row,
    send_task, step, tasks, tree_core_with_write_hold,
};
use crate::{Record, Write, engine::Request};
use contract::{Connector, Up, resources};
use skein_lib::{Duration, Queue};

const TASK: u64 = 1;
const OWNER: tasks::Party = tasks::Party::Person(1);
const FUNDER: tasks::Funder = tasks::Funder::Period { project: 1, period: 1 };
const CONNECTOR: Connector = Connector(2);
const SINCE: u64 = 125;
const SPAN: u64 = 259_200;
const AT: u64 = SINCE + SPAN;
const WORDS: &[u8] = b"release it to keep it, or cancel it to close it.";

pub(super) fn wall(seconds: u64) -> Wall {
    Wall::from_nanos(Duration::from_secs(seconds).as_nanos())
}

pub(super) fn at(limits: &Limits, seconds: u64) -> Env<Limits> {
    Env { limits: *limits, now: Time::from_nanos(wall(seconds).as_nanos()), wall: wall(seconds) }
}

fn bound(span: u64, words: &[u8]) -> resources::IdleBound {
    resources::IdleBound { span: Duration::from_secs(span), words: words.into() }
}

pub(super) fn reply() -> ReplyTo {
    ReplyTo::new(Token::new(1))
}

pub(super) fn task(core: &mut Core, env: &Env<Limits>, event: tasks::Event) -> Queue<Output> {
    step(core, env, CoreEvent::Tasks(event))
}

fn set(
    core: &mut Core,
    env: &Env<Limits>,
    from: Connector,
    resource: &resources::Name,
    value: Option<resources::IdleBound>,
) -> Queue<Output> {
    crate::routing::step_connector(
        core,
        env,
        from,
        Up::Resources(resources::Up::IdleBound { task: TASK, resource: resource.clone(), bound: value }),
    )
}

fn pair(initial: Option<resources::IdleBound>) -> (Core, Limits, resources::Name) {
    let (mut core, limits) = tree_core_with_write_hold();
    core.lifecycle.set_opened_for_test(true);
    let resource = resources::Name { connector: CONNECTOR.0, path: Box::new([b"held".as_slice().into()]) };
    send_task(
        &mut core,
        &limits,
        tasks::Event::Resource {
            name: resource.clone(),
            hold: tasks::HoldKind::Exclusive { taken: tasks::Taken::Waits },
        },
    );
    send_task(
        &mut core,
        &limits,
        tasks::Event::ResourceAccess { project: 1, name: resource.clone(), access: tasks::ResourceAccess::Writable },
    );
    let mut row = new_row(&core, TASK, FUNDER, None);
    row.flags.conversation = true;
    row.holdings = Box::new([resources::Holding::Write { resource: resource.clone(), kind: 1, idle_bound: initial }]);
    fixtures::make_batch(&mut core, &limits, OWNER, Box::new([row]));
    assert_eq!(core.tasks.holder(&resource), Some(TASK));
    claim(&mut core, &at(&limits, SINCE - 1), 1);
    park(&mut core, &at(&limits, SINCE), 1);
    (core, limits, resource)
}

pub(super) fn claim(core: &mut Core, env: &Env<Limits>, attempt: u64) {
    drop(task(core, env, tasks::Event::Prepare { reply_to: reply(), task: TASK }));
    drop(task(
        core,
        env,
        tasks::Event::Claim {
            task: TASK,
            attempt,
            resumed: false,
            budget: 10,
            reply_to: reply(),
            session_end: None,
            fresh: None,
            account: None,
            reasons: tasks::Reasons::FIRST,
            offered: tasks::Reasons::ALL,
            writes: Box::new([]),
            sources: None,
        },
    ));
    drop(task(core, env, tasks::Event::Started { task: TASK, attempt }));
    assert_eq!(phase(core), &tasks::Phase::Active(tasks::Active::Running { attempt }));
}

pub(super) fn park(core: &mut Core, env: &Env<Limits>, attempt: u64) {
    drop(task(
        core,
        env,
        tasks::Event::Activation {
            reads_project: false,
            reply_to: reply(),
            task: TASK,
            attempt,
            end: tasks::End::Parked,
            saved: None,
            cause: tasks::Cause::Unpriced,
            stopped: jig_domain_tasks::RunStop::empty(),
        },
    ));
    assert_eq!(phase(core), &tasks::Phase::Active(tasks::Active::Idle));
    let row = core.tasks.task(TASK).unwrap();
    assert_eq!(row.phase_since, env.wall);
    assert!(row.run().unwrap().open_attempt.is_none());
}

pub(super) fn phase(core: &Core) -> &tasks::Phase {
    &core.tasks.task(TASK).unwrap().phase
}

fn assert_idle(core: &mut Core, limits: &Limits, seconds: u64) {
    assert!(fire(core, &at(limits, seconds), Timer::WaitBounds).is_empty());
    assert_eq!(phase(core), &tasks::Phase::Active(tasks::Active::Idle));
}

fn assert_held(core: &mut Core, limits: &Limits, seconds: u64, words: &[u8]) {
    assert!(!fire(core, &at(limits, seconds), Timer::WaitBounds).is_empty());
    let tasks::Phase::Held { why: tasks::Hold::Waited, source: Some(source), .. } = phase(core) else {
        panic!("expected an idle hold, got {:?}", phase(core));
    };
    assert_eq!(**source, tasks::HoldSource::Account { connector: CONNECTOR.0, entry: None, words: words.into() });
}

const FIRST_WORDS: &[u8] = b"Idle since 1970-01-01T00:02Z: release it to keep it, or cancel it to close it.";

#[test]
fn a_write_holding_holds_at_its_idle_bound() {
    let (mut core, limits, _) = pair(Some(bound(SPAN, WORDS)));
    assert_idle(&mut core, &limits, AT - 1);
    assert_held(&mut core, &limits, AT, FIRST_WORDS);
}

#[test]
fn the_persons_release_starts_a_new_idle_span() {
    let (mut core, limits, _) = pair(Some(bound(SPAN, WORDS)));
    assert_held(&mut core, &limits, AT, FIRST_WORDS);
    let release = AT + 1;
    drop(task(
        &mut core,
        &at(&limits, release),
        tasks::Event::Release {
            reply_to: reply(),
            by: OWNER,
            operation: tasks::Release { task: TASK, revision: None, again: None, message: None },
        },
    ));
    assert_idle(&mut core, &limits, release);
    assert_idle(&mut core, &limits, release + SPAN - 1);
    assert_held(
        &mut core,
        &limits,
        release + SPAN,
        b"Idle since 1970-01-04T00:02Z: release it to keep it, or cancel it to close it.",
    );
}

#[test]
fn a_standing_bound_can_move_or_be_removed_only_by_its_connector() {
    let (mut core, limits, resource) = pair(Some(bound(SPAN, WORDS)));
    let change = at(&limits, AT - 2);
    let later = bound(SPAN + 4, b"new words.");
    assert!(!set(&mut core, &change, CONNECTOR, &resource, Some(later.clone())).is_empty());
    assert!(set(&mut core, &change, CONNECTOR, &resource, Some(later)).is_empty());
    assert!(set(&mut core, &change, Connector(1), &resource, None).is_empty());
    assert_idle(&mut core, &limits, AT);
    assert_held(&mut core, &limits, AT + 4, b"Idle since 1970-01-01T00:02Z: new words.");

    let (mut core, limits, resource) = pair(Some(bound(SPAN, WORDS)));
    assert!(!set(&mut core, &change, CONNECTOR, &resource, None).is_empty());
    assert_idle(&mut core, &limits, AT);
}

fn send_words(core: &mut Core, env: &Env<Limits>) {
    drop(task(
        core,
        env,
        tasks::Event::Message {
            reply_to: reply(),
            project: 1,
            operation: tasks::Message {
                task: TASK,
                word: tasks::Word {
                    forced: false,
                    each: false,
                    number: 9,
                    from: OWNER,
                    kind: tasks::MessageKind::Words,
                    words: b"a new request".as_slice().into(),
                    at: env.wall,
                    hits: 1,
                    eligible: false,
                    passed: None,
                },
            },
        },
    ));
    let row = core.tasks.task(TASK).unwrap();
    assert_eq!(row.last_activity, env.wall);
    assert_eq!(row.inbox.len(), 1);
}

#[test]
fn unread_words_disqualify_an_idle_task_even_after_the_span_elapses() {
    let (mut core, limits, _) = pair(Some(bound(SPAN, WORDS)));
    let arrived = AT - 1;
    send_words(&mut core, &at(&limits, arrived));
    let mut row = Box::new(core.tasks.task(TASK).unwrap().clone());
    // Restored fixture: the task has parked without taking those words.
    row.phase = tasks::Phase::Active(tasks::Active::Idle);
    let mut restored = restart(&core, &limits, row);
    assert_idle(&mut restored, &limits, AT);
    assert_idle(&mut restored, &limits, arrived + SPAN);
}

#[test]
fn a_turn_and_a_park_begin_a_new_span() {
    let (mut core, limits, _) = pair(Some(bound(SPAN, WORDS)));
    let env = at(&limits, AT - 1);
    send_words(&mut core, &env);
    claim(&mut core, &env, 2);
    drop(task(
        &mut core,
        &env,
        tasks::Event::Turn {
            reply_to: reply(),
            task: TASK,
            attempt: 2,
            turn: 1,
            read: Some(9),
            refused: Box::new([]),
            offered: Some(9),
            outstanding: Box::new([9]),
            holding_offers: Box::new([]),
            cumulative: 0,
        },
    ));
    assert!(core.tasks.task(TASK).unwrap().inbox.is_empty());
    assert_eq!(core.inspection_wait_bound(TASK), None);
    assert!(fire(&mut core, &at(&limits, AT), Timer::WaitBounds).is_empty());
    assert_eq!(phase(&core), &tasks::Phase::Active(tasks::Active::Running { attempt: 2 }));
    let parked = AT + 60;
    park(&mut core, &at(&limits, parked), 2);
    assert_idle(&mut core, &limits, parked + SPAN - 1);
    assert_held(
        &mut core,
        &limits,
        parked + SPAN,
        b"Idle since 1970-01-04T00:03Z: release it to keep it, or cancel it to close it.",
    );
}

#[test]
fn a_placement_before_the_bound_cancels_its_alarm() {
    let (mut core, limits, _) = pair(Some(bound(SPAN, WORDS)));
    drop(task(
        &mut core,
        &at(&limits, AT - 1),
        tasks::Event::Place {
            reply_to: reply(),
            hold: tasks::PlacedHold {
                number: 12,
                project: 1,
                owner: tasks::Owner::Party { person: 1 },
                mode: tasks::Mode::Stop,
                scope: tasks::Scope::Subtree { task: TASK },
                reason: b"please stop".as_slice().into(),
                placed_at: 0,
                revision: 1,
                exempt: Box::new([]),
                lifted: false,
            },
        },
    ));
    assert_eq!(core.inspection_wait_bound(TASK), None);
    assert!(fire(&mut core, &at(&limits, AT), Timer::WaitBounds).is_empty());
    let tasks::Phase::Held { why: tasks::Hold::Placed { hold: 12 }, .. } = phase(&core) else {
        panic!("the placement stands: {:?}", phase(&core));
    };
}

fn saved_task(mut out: Queue<Output>) -> Box<tasks::TaskRecord> {
    while let Some(output) = out.pop() {
        if let Output::Port(Request::Write(Write::Save(Record::Tasks(tasks::Stored::Live(row))))) = output {
            return row;
        }
    }
    panic!("idle bound writes its task row")
}

fn restart(core: &Core, limits: &Limits, row: Box<tasks::TaskRecord>) -> Core {
    let (mut restored, _) = tree_core_with_write_hold();
    restored.tasks = fixtures::fresh_tasks(&restored, limits);
    let ledger = *core.tasks.funding(FUNDER).unwrap();
    for record in [tasks::Stored::Ledger(ledger), tasks::Stored::Live(row)] {
        send_task(&mut restored, limits, tasks::Event::Restore { record });
    }
    send_task(&mut restored, limits, tasks::Event::Check);
    assert!(restored.tasks.checked(), "{:?}", restored.tasks.restore_failure());
    send_task(&mut restored, limits, tasks::Event::Restored);
    restored.lifecycle.set_opened_for_test(true);
    crate::runs::waits::alarm::restore(&mut restored);
    restored
}

#[test]
fn an_idle_holding_bound_is_restored_from_its_saved_task_row() {
    let (mut core, limits, resource) = pair(None);
    let out = set(&mut core, &at(&limits, SINCE + 4), CONNECTOR, &resource, Some(bound(SPAN, WORDS)));
    let mut restored = restart(&core, &limits, saved_task(out));
    assert_eq!(restored.inspection_wait_bound(TASK), Some(at(&limits, AT).now));
    assert_idle(&mut restored, &limits, AT - 1);
    assert_held(&mut restored, &limits, AT, FIRST_WORDS);
}

#[test]
fn later_activity_is_the_start_of_the_idle_span() {
    let (core, limits, _) = pair(Some(bound(SPAN, WORDS)));
    let mut row = Box::new(core.tasks.task(TASK).unwrap().clone());
    // The phase stayed Idle when the last words were handled.
    row.last_activity = wall(SINCE + 60);
    let mut restored = restart(&core, &limits, row);
    assert_idle(&mut restored, &limits, AT + 59);
    assert_held(
        &mut restored,
        &limits,
        AT + 60,
        b"Idle since 1970-01-01T00:03Z: release it to keep it, or cancel it to close it.",
    );
}
