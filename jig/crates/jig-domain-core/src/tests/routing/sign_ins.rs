//! A sign-in is named only by its own reply (`domain/people/README.md`, section 3).
use crate::engine::{Peer, Request};
use crate::tests::{fixtures::newcomer, routing::engine_timers::timer_core, *};

#[test]
fn a_sign_in_reply_names_the_sign_in_its_decision_saved() {
    let (mut core, env) = timer_core(false);
    let mut out = step(
        &mut core,
        &env,
        CoreEvent::Party(crate::engine::party::In::SignIn {
            until: None,
            held: None,
            reply_to: ReplyTo::new(Token::new(60)),
            identity: newcomer(),
        }),
    );
    let mut saved = None;
    let mut named = None;
    for _ in 0..out.len() {
        let request = out.pop().expect("output count");
        if let Output::Port(Request::Write(Write::Save(Record::People(people::Stored::SignIn { number, .. })))) =
            &request
        {
            saved = Some(*number);
        }
        if let Output::Port(Request::Held(held)) = request
            && let Peer::Party(crate::engine::party::Out::Reply {
                reply: people::Reply::SignedIn { sign_in, .. }, ..
            }) = held
        {
            named = Some(sign_in);
        }
    }
    assert!(saved.is_some(), "the decision saved one sign-in");
    assert_eq!(named, saved);
}

#[test]
fn a_sign_in_cap_reaches_peoples_save_and_reply() {
    let (mut core, env) = timer_core(false);
    let cap = Wall::from_nanos(1200);
    let mut out = step(
        &mut core,
        &env,
        CoreEvent::Party(crate::engine::party::In::SignIn {
            reply_to: ReplyTo::new(Token::new(64)),
            identity: newcomer(),
            held: None,
            until: Some(cap),
        }),
    );
    let mut saved = None;
    let mut answered = None;
    for _ in 0..out.len() {
        let request = out.pop().expect("output count");
        if let Output::Port(Request::Write(Write::Save(Record::People(people::Stored::SignIn { expires, .. })))) =
            &request
        {
            saved = Some(*expires);
        }
        if let Output::Port(Request::Held(held)) = request
            && let Peer::Party(crate::engine::party::Out::Reply {
                reply: people::Reply::SignedIn { expires, .. }, ..
            }) = held
        {
            answered = Some(expires);
        }
    }
    assert_eq!(saved, Some(cap));
    assert_eq!(answered, Some(cap));
}

#[test]
fn the_core_is_quiescent_once_a_sign_in_reply_has_left() {
    let (mut core, env) = timer_core(false);
    drop(step(
        &mut core,
        &env,
        CoreEvent::Party(crate::engine::party::In::SignIn {
            until: None,
            held: None,
            reply_to: ReplyTo::new(Token::new(61)),
            identity: newcomer(),
        }),
    ));
    let _committed = core.counters.next_commit();
    assert!(core.quiescent(true));
}

#[test]
fn a_replayed_live_sign_in_names_the_same_sign_in() {
    let (mut core, env) = timer_core(false);
    let identity = people::Identity {
        key: people::IdentityKey { provider: 0, subject: Box::new([1]) },
        login: Box::from(&b"owner"[..]),
        name: Box::from(&b"A Person"[..]),
    };
    let mut out = step(
        &mut core,
        &env,
        CoreEvent::People(people::Event::SignedIn {
            until: None,
            held: None,
            reply_to: ReplyTo::new(Token::new(62)),
            person: 1,
            sign_in: 10,
            identity,
            kind: people::Kind::Person,
        }),
    );
    let mut replayed = None;
    for _ in 0..out.len() {
        if let Output::Port(Request::Held(held)) = out.pop().expect("output count")
            && let Peer::Party(crate::engine::party::Out::Reply {
                reply: people::Reply::SignedIn { sign_in, .. }, ..
            }) = held
        {
            replayed = Some(sign_in);
        }
    }
    assert_eq!(replayed, Some(10));
}

#[test]
fn the_held_sign_in_reaches_people_untouched() {
    let (mut core, env) = timer_core(false);
    let identity = people::Identity {
        key: people::IdentityKey { provider: 0, subject: Box::new([1]) },
        login: Box::from(&b"owner"[..]),
        name: Box::from(&b"A Person"[..]),
    };
    let mut out = step(
        &mut core,
        &env,
        CoreEvent::Party(crate::engine::party::In::SignIn {
            until: None,
            reply_to: ReplyTo::new(Token::new(63)),
            identity,
            held: Some(10),
        }),
    );
    let mut answer = None;
    for _ in 0..out.len() {
        let request = out.pop().expect("output count");
        if let Output::Port(Request::Write(Write::Save(Record::People(people::Stored::SignIn { .. })))) = &request {
            panic!("reuse writes no sign-in");
        }
        if let Output::Port(Request::Held(held)) = request
            && let Peer::Party(crate::engine::party::Out::Reply { reply, .. }) = held
        {
            answer = Some(reply);
        }
    }
    assert_eq!(
        answer,
        Some(people::Reply::SignedIn {
            person: 1,
            sign_in: 10,
            expires: Wall::from_nanos(env.limits.people.sign_in_lifetime.as_nanos()),
        })
    );
}
