//! The public timer route preserves the ordinary decision journal boundary.
#![expect(clippy::disallowed_macros, reason = "unit tests build fixtures and inspect selected child events")]
use crate::engine::{Peer, Request};
use crate::tests::new_core;
use crate::tests::*;
use skein_lib::{Journal, Released};

pub(in crate::tests) fn timer_core(answers: bool) -> (Core, Env<Limits>) {
    let mut limits = limits();
    limits.people.sign_ins = 3;
    let mut core = new_core(config(41), &limits).expect("fixture core configuration");
    core.people.start_restore(Wall::EPOCH);
    let mut deployment = core.counters.deployment();
    deployment.people = 1;
    deployment.sign_ins = 11;
    core.counters = Counters::new(deployment);
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    let identity = people::Identity {
        key: people::IdentityKey { provider: 0, subject: Box::new([1]) },
        login: Box::from(&b"owner"[..]),
        name: Box::from(&b"A Person"[..]),
    };
    let mut rows = vec![people::Stored::Person { number: 1, identity }];
    for number in [10, 11] {
        rows.push(people::Stored::SignIn {
            number,
            person: 1,
            expires: Wall::from_nanos(limits.people.sign_in_lifetime.as_nanos()),
        });
    }
    if answers {
        for id in [1, 2] {
            rows.push(people::Stored::Answer {
                models: Box::new([]),
                key: people::RequestKey { person: 1, key: [id; 16] },
                intent: Box::new(jig_domain_people::PartyIntent::one(
                    jig_domain_contract::requests::ApplicationScope::Project(1),
                    ops::Op::Stop { task: 1, reason: Box::from(b"Parking the task".as_slice()) },
                )),
                outcome: people::Outcome::Stopped { task: 1 },
                at: Wall::EPOCH,
            });
        }
    }
    for record in rows {
        drop(step(&mut core, &env, CoreEvent::People(people::Event::Restore { record })));
    }
    finish_people(&mut core.people, &env.with(env.limits.people));
    assert!(core.people.ready());
    (core, env)
}

fn accept(journal: &mut Journal<Write, Peer>, requests: Queue<Output>) -> u32 {
    let mut out = requests;
    let mut decision = journal.decide();
    let mut writes = 0_u32;
    while let Some(request) = out.pop() {
        match request {
            Output::Port(Request::AskApplication(_)) => unreachable!("this fixture does not judge party acts"),
            Output::Port(Request::Write(write)) => {
                decision.push_write(write);
                writes = writes.checked_add(1).unwrap();
            }
            Output::Port(Request::Held(held)) => decision.push_held(held),
            Output::Port(Request::Ask(..) | Request::AskDecided(..) | Request::Now(_)) | Output::Host(_) => {
                panic!("timer/reply must not escape the journal")
            }
        }
    }
    journal.accept(decision);
    writes
}

fn journal() -> Journal<Write, Peer> {
    Journal::uncapped(4, 0)
}

#[test]
fn people_timer_expires_signins_durably_and_later_replies_wait_for_that_commit() {
    let (mut core, mut env) = timer_core(false);
    let due = Time::ZERO.saturating_add(env.limits.people.sign_in_lifetime);
    assert_eq!(core.people.next_deadline(), Some(due));
    let future = fire(&mut core, &env, Timer::People);
    assert!(future.is_empty());

    assert_eq!(core.people.next_deadline(), Some(due));
    env.now = due;
    env.wall = Wall::from_nanos(due.as_nanos());
    let mut journal = journal();
    assert_eq!(accept(&mut journal, fire(&mut core, &env, Timer::People)), 1);
    let mut commit = journal.commit().unwrap();
    assert_eq!(commit.writes.len(), 1);
    let Some(Write::Erase(Key::People(people::Key::SignIn(10)))) = commit.writes.pop() else {
        panic!("expired signin erase")
    };
    assert!(core.people.is_due(env.now), "the second expiration remains for a later bounded fire");
    let reply = step(
        &mut core,
        &env,
        CoreEvent::Act {
            act: Box::new(ops::Act::one(
                ops::Actor::Party { reply: ReplyTo::new(Token::new(50)), sign_in: 10, key: [5; 16] },
                jig_domain_contract::requests::ApplicationScope::Project(1),
                ops::Op::Stop { task: 1, reason: Box::from(b"Parking the task".as_slice()) },
            )),
            carrying: None,
            models: Box::new([]),
        },
    );
    assert_eq!(accept(&mut journal, reply), 0);
    assert!(journal.commit().is_none());
    let mut released = Queue::with_capacity(4);
    assert_eq!(journal.release(&mut released), Released::None);
    journal.committed(commit.number);
    assert_eq!(journal.release(&mut released), Released::Some);
    assert_eq!(released.len(), 1);
    let held = released.pop().unwrap();
    let Peer::Party(crate::engine::party::Out::Reply { reply: people::Reply::SignedOut, .. }) = held else {
        panic!("expired session reply")
    };
}

#[test]
fn people_timer_erases_retained_answers_then_signins_one_decision_at_a_time() {
    let (mut core, mut env) = timer_core(true);
    env.now = Time::ZERO.saturating_add(env.limits.people.request_retention);
    env.wall = Wall::from_nanos(env.now.as_nanos());
    let expected = [
        people::Key::Answer(people::RequestKey { person: 1, key: [1; 16] }),
        people::Key::Answer(people::RequestKey { person: 1, key: [2; 16] }),
        people::Key::SignIn(10),
        people::Key::SignIn(11),
    ];
    let mut journal = journal();
    for key in expected {
        assert!(core.people.is_due(env.now));
        let out = fire(&mut core, &env, Timer::People);
        assert_eq!(out.len(), 1, "one bounded erase");
        assert_eq!(accept(&mut journal, out), 1);
        let mut commit = journal.commit().unwrap();
        assert_eq!(commit.writes.len(), 1);
        let Some(Write::Erase(Key::People(erased))) = commit.writes.pop() else { panic!("typed timer erase") };
        assert_eq!(erased, key);
        let mut released = Queue::with_capacity(4);
        assert_eq!(journal.release(&mut released), Released::None);
        journal.committed(commit.number);
        assert_eq!(journal.release(&mut released), Released::None);
        assert!(released.is_empty());
    }
    assert_eq!(core.people.next_deadline(), None);
    for timer in [Timer::People, Timer::Tasks, Timer::Fleet, Timer::Brief, Timer::Account] {
        let out = fire(&mut core, &env, timer);
        assert!(out.is_empty(), "empty owners remain separately dispatchable: {timer:?}");
    }
}
