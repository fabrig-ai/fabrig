//! The account, not the task's executor, owns a connector's task hold notices.

use super::*;
use crate::test_access;
use crate::tests::{make_tree, new_row, step_core_for_test, tree_core_with_write_hold};
use resources::{HoldFence, TaskHoldRefusal};

const TARGET: u64 = 2;
const OWNER_PARTY: tasks::Party = tasks::Party::Person(PERSON);
const DEPLOYMENT: tasks::Party = tasks::Party::Deployment { project: PROJECT };
const REPLY: Token = Token::new(u64::MAX);
const WORDS: &[u8] = b"the account has no room";
const NEW_WORDS: &[u8] = b"the account still has no room";
const WHY: tasks::Hold = tasks::Hold::ResourceUnavailable;
const PLACED: u64 = 1;

fn world() -> (Engine, Env<Limits>) {
    let (core, limits) = make_tree();
    (Engine::from_core(core), Env { limits, now: Time::ZERO, wall: Wall::EPOCH })
}

fn own_procedure() -> (Engine, Env<Limits>) {
    let (mut core, limits) = tree_core_with_write_hold();
    let mut member = new_row(&core, TARGET, tasks::Funder::Period { project: PROJECT, period: 1 }, None);
    member.executor = tasks::Executor::Procedure { connector: DECLARER.0, code: 1 };
    fixtures::make_batch(&mut core, &limits, OWNER_PARTY, Box::new([member]));
    assert_eq!(
        core.tasks.task(TARGET).unwrap().executor(),
        tasks::Executor::Procedure { connector: DECLARER.0, code: 1 }
    );
    (Engine::from_core(core), Env { limits, now: Time::ZERO, wall: Wall::EPOCH })
}

fn connector(engine: &mut Engine, env: &Env<Limits>, up: Up) -> Queue<Request> {
    let mut out = Queue::uncapped();
    engine::step(engine, env, Event::Connector(DECLARER, up), &mut out);
    out
}

fn hold(engine: &mut Engine, env: &Env<Limits>, fence: Option<HoldFence>, words: &[u8]) -> Queue<Request> {
    connector(
        engine,
        env,
        Up::Resources(resources::Up::Hold {
            task: TARGET,
            why: WHY,
            source: Some(Box::new(tasks::HoldSource::Account {
                connector: DECLARER.0,
                entry: None,
                words: words.into(),
            })),
            fence,
        }),
    )
}

fn control(engine: &mut Engine, env: &Env<Limits>, by: tasks::Party, control: procedures::Control) -> Queue<Request> {
    connector(engine, env, Up::Procedures(procedures::Up::Control { reply: ReplyTo::new(REPLY), by, control }))
}

fn release(revision: Option<u64>) -> procedures::Control {
    procedures::Control::Release(procedures::Release { task: TARGET, revision, again: None, message: None })
}

fn task_event(engine: &mut Engine, env: &Env<Limits>, event: tasks::Event) -> Queue<Request> {
    let mut out = Queue::uncapped();
    step_core_for_test(engine, env, CoreEvent::Tasks(event), &mut out);
    out
}

fn place(engine: &mut Engine, env: &Env<Limits>) -> Queue<Request> {
    task_event(
        engine,
        env,
        tasks::Event::Place {
            reply_to: ReplyTo::new(REPLY),
            hold: tasks::PlacedHold {
                number: PLACED,
                project: PROJECT,
                owner: tasks::Owner::Party { person: PERSON },
                scope: tasks::Scope::Subtree { task: TARGET },
                mode: tasks::Mode::Stop,
                reason: b"party stopped work".as_slice().into(),
                revision: 1,
                placed_at: 0,
                lifted: false,
                exempt: Box::new([]),
            },
        },
    )
}

fn notices(out: &Queue<Request>, expected: &[resources::Ask]) {
    let mut expected = expected.iter();
    for request in out {
        if let Request::Ask(
            connector,
            contract::Ask::Resources(ask @ (resources::Ask::TaskHold { .. } | resources::Ask::TaskHoldRefused { .. })),
        ) = request
        {
            assert_eq!(*connector, DECLARER);
            assert_eq!(expected.next(), Some(ask), "account hold notice in this decision");
        }
    }
    assert_eq!(expected.next(), None, "missing account hold notice");
}

fn notice(revision: u64, words: Option<&[u8]>) -> resources::Ask {
    resources::Ask::TaskHold {
        task: TARGET,
        project: PROJECT,
        revision,
        held: match words {
            Some(words) => Some(resources::TaskHold { why: WHY, entry: None, words: words.into() }),
            None => None,
        },
    }
}

fn held(engine: &mut Engine, env: &Env<Limits>, fence: Option<HoldFence>, words: &[u8]) -> u64 {
    let out = hold(engine, env, fence, words);
    let row = test_access::core(engine).tasks.task(TARGET).expect("task held");
    let tasks::Phase::Held { why: WHY, .. } = row.phase else {
        panic!("expected standing account hold: {:?}", row.phase)
    };
    notices(&out, &[notice(row.revisions.hold, Some(words))]);
    row.revisions.hold
}

#[test]
fn account_hold_begins_and_moves_once_even_on_the_connectors_own_procedure() {
    let (mut engine, env) = own_procedure();
    let revision = held(&mut engine, &env, None, WORDS);
    let next = held(&mut engine, &env, Some(HoldFence::Revision(revision)), NEW_WORDS);
    assert!(next > revision);
    let replay = hold(&mut engine, &env, Some(HoldFence::Revision(next)), NEW_WORDS);
    notices(&replay, &[]);
    assert_eq!(test_access::core(&engine).tasks.task(TARGET).unwrap().revisions.hold, next);
}

#[test]
fn account_hold_ends_when_a_party_releases_it() {
    let (mut engine, env) = world();
    let revision = held(&mut engine, &env, None, WORDS);
    let out = control(&mut engine, &env, OWNER_PARTY, release(None));
    notices(&out, &[notice(revision, None)]);
    assert_eq!(test_access::core(&engine).tasks.task(TARGET).unwrap().phase, tasks::Phase::Active(tasks::Active::Due));
}

#[test]
fn account_hold_ends_when_a_hold_with_another_source_replaces_it() {
    let (mut engine, env) = world();
    let revision = held(&mut engine, &env, None, WORDS);
    let out = task_event(&mut engine, &env, tasks::Event::HoldTask { task: TARGET, why: tasks::Hold::Stopped });
    let row = test_access::core(&engine).tasks.task(TARGET).unwrap();
    let tasks::Phase::Held { why: tasks::Hold::Stopped, source: None, .. } = row.phase else {
        panic!("the new hold replaces the account's hold");
    };
    notices(&out, &[notice(revision, None)]);
}

#[test]
fn account_hold_ends_on_cancel() {
    let (mut engine, env) = world();
    let revision = held(&mut engine, &env, None, WORDS);
    let cancel = tasks::Cancel { task: TARGET, reason: b"cancel work".as_slice().into(), grace: None, message: None };
    let out = control(&mut engine, &env, OWNER_PARTY, procedures::Control::Cancel(cancel));
    notices(&out, &[notice(revision, None)]);
}

#[test]
fn account_hold_ends_on_failure() {
    let (mut engine, env) = world();
    let revision = held(&mut engine, &env, None, WORDS);
    let fail = procedures::Fail { task: TARGET, reason: b"fail work".as_slice().into() };
    let out = control(&mut engine, &env, DEPLOYMENT, procedures::Control::Fail(fail));
    notices(&out, &[notice(revision, None)]);
}

fn take_refused(engine: &mut Engine, env: &Env<Limits>, fence: HoldFence, why: TaskHoldRefusal) {
    let before = test_access::core(engine).tasks.task(TARGET).cloned();
    let out = hold(engine, env, Some(fence), b"the account would change the hold");
    notices(&out, &[resources::Ask::TaskHoldRefused { task: TARGET, why }]);
    assert_eq!(test_access::core(engine).tasks.task(TARGET), before.as_ref());
}

#[test]
fn account_hold_fence_refuses_a_placed_task() {
    let (mut engine, env) = world();
    drop(place(&mut engine, &env));
    let row = test_access::core(&engine).tasks.task(TARGET).unwrap();
    assert_eq!(row.placed, Some(PLACED));
    let revision = row.revisions.hold;
    take_refused(&mut engine, &env, HoldFence::Revision(revision), TaskHoldRefusal::Placed);
}

#[test]
fn account_hold_fence_refuses_a_moved_revision_or_unexpected_hold() {
    let (mut engine, env) = world();
    let revision = held(&mut engine, &env, Some(HoldFence::Unheld), WORDS);
    let next = held(&mut engine, &env, None, NEW_WORDS);
    assert!(next > revision);
    take_refused(&mut engine, &env, HoldFence::Revision(revision), TaskHoldRefusal::Stale);
    take_refused(&mut engine, &env, HoldFence::Unheld, TaskHoldRefusal::Stale);
}

#[test]
fn account_hold_fence_refuses_closed_work() {
    let (mut engine, env) = world();
    let fail = procedures::Fail { task: TARGET, reason: b"fail work".as_slice().into() };
    drop(control(&mut engine, &env, DEPLOYMENT, procedures::Control::Fail(fail)));
    take_refused(&mut engine, &env, HoldFence::Unheld, TaskHoldRefusal::Closed);
}

fn release_refused(out: &Queue<Request>, revision: u64) {
    let mut reply = None;
    for output in out {
        if let Request::Now(Peer::Application(application::Out::RequestRefused { request, problem })) = output {
            assert!(reply.replace((*request, problem.task, problem.why)).is_none(), "one control reply");
        }
    }
    assert_eq!(reply, Some((REPLY, Some(TARGET), tasks::Refusal::HoldRevision { revision })));
    notices(out, &[]);
}

#[test]
fn account_hold_fenced_release_lifts_only_the_standing_revision() {
    let (mut engine, env) = world();
    let revision = held(&mut engine, &env, None, WORDS);
    let out = control(&mut engine, &env, DEPLOYMENT, release(Some(revision)));
    notices(&out, &[notice(revision, None)]);
    assert_eq!(test_access::core(&engine).tasks.task(TARGET).unwrap().phase, tasks::Phase::Active(tasks::Active::Due));
    let replay = control(&mut engine, &env, DEPLOYMENT, release(Some(revision)));
    release_refused(&replay, 0);
}

#[test]
fn account_hold_fenced_release_cannot_lift_a_partys_later_hold() {
    let (mut engine, env) = world();
    let revision = held(&mut engine, &env, None, WORDS);
    drop(control(&mut engine, &env, OWNER_PARTY, release(None)));
    drop(place(&mut engine, &env));
    let before = test_access::core(&engine).tasks.task(TARGET).unwrap().clone();
    assert_eq!(before.placed, Some(PLACED));
    assert!(before.revisions.hold > revision);
    let out = control(&mut engine, &env, DEPLOYMENT, release(Some(revision)));
    release_refused(&out, before.revisions.hold);
    assert_eq!(test_access::core(&engine).tasks.task(TARGET), Some(&before));
}
