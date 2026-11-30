//! The parties' port and public read continuations (jig/docs/design/domain/engine/peers.md, 1 and 6).

use super::{Engine, Event, Request, engine, environment, fixtures, fresh_engine, sign_in};
use crate::{Limits, PublicAnswer, PublicDocument, PublicRead, WatchRefusal, documents, reads};
use engine::{Class, Peer, Resume, party};
use jig_domain_contract::ops::{Act, Actor, Op};
use jig_domain_people as people;
use jig_domain_views as views;
use skein_lib::{Env, Queue, ReplyTo, Token};

const REPLY: Token = Token::new(61);
const WATCH: Token = Token::new(62);

fn step(engine: &mut Engine, env: &Env<Limits>, input: party::In, class: Class) -> Queue<Request> {
    let input = Event::Party(input);
    assert_eq!(engine::class(&input), class, "admission of {input:?}");
    let mut out = Queue::uncapped();
    engine::step(engine, env, input, &mut out);
    out
}

fn reply() -> ReplyTo {
    ReplyTo::new(REPLY)
}

#[test]
fn parties_keep_the_old_answers_and_marks() {
    let env = environment();
    let mut engine = fresh_engine(&env.limits);
    fixtures::open_core(&mut engine.core, &env);
    let mut signed = step(&mut engine, &env, sign_in(), Class::New);
    let Some(Request::Write(_)) = signed.pop() else { panic!("sign-in writes before release") };
    let mut session = None;
    for output in &signed {
        if let Request::Held(Peer::Party(party::Out::Reply {
            reply: people::Reply::SignedIn { sign_in, .. }, ..
        })) = output
        {
            session = Some(*sign_in);
        }
    }
    let sign_in = session.expect("the sign-in's reply is held on the parties' port");
    let mut out = step(&mut engine, &env, party::In::Whose { reply_to: reply(), sign_in }, Class::New);
    let Some(Request::Held(Peer::Party(party::Out::Reply { to, reply: people::Reply::Signer(Some(_)) }))) = out.pop()
    else {
        panic!("held Whose answer: {out:?}")
    };
    assert_eq!(to, reply());
    assert!(out.is_empty());

    let out = step(
        &mut engine,
        &env,
        party::In::Act {
            act: Box::new(Act::one(
                Actor::Party { reply: reply(), sign_in, key: [1; 16] },
                people::ApplicationScope::Own,
                Op::Message { task: 999, words: Box::new(*b"a"), kind: jig_domain_contract::ops::MessageKind::Words },
            )),
            carrying: None,
            models: Box::new([]),
        },
        Class::New,
    );
    held_reply(&out, false);

    let mut out = step(
        &mut engine,
        &env,
        party::In::Read {
            reader: reads::Reader::Party { reply: reply(), sign_in: 0 },
            read: reads::Read::Task { task: 999 },
        },
        Class::New,
    );
    let Some(Request::Held(Peer::Party(party::Out::Read {
        reply: to,
        answer: reads::Answer::None(reads::Why::SignedOut),
    }))) = out.pop()
    else {
        panic!("held missing read answer: {out:?}")
    };
    assert_eq!(to, reply());
    assert!(out.is_empty());

    let watch = || party::In::Watch {
        watcher: WATCH,
        sign_in,
        subject: documents::Watched::Frame,
        window: documents::Window { rows: 1, after: None },
    };
    let mut out = step(&mut engine, &env, watch(), Class::New);
    let Some(Request::Held(Peer::Party(party::Out::Delivery { watcher: WATCH, .. }))) = out.pop() else {
        panic!("held watch delivery: {out:?}")
    };
    assert!(out.is_empty());
    assert!(step(&mut engine, &env, party::In::Delivered { watcher: WATCH }, Class::Taken).is_empty());
    assert!(step(&mut engine, &env, party::In::StreamDelivered { watcher: WATCH }, Class::Taken).is_empty());
    let mut out = step(&mut engine, &env, party::In::Unwatch { watcher: WATCH }, Class::Taken);
    let Some(Request::Held(Peer::Party(party::Out::WatchEnded { watcher: WATCH, why: views::End::Unwatched }))) =
        out.pop()
    else {
        panic!("held end of watch: {out:?}")
    };
    assert!(out.is_empty());

    let out = step(&mut engine, &env, party::In::SignOut { reply_to: reply(), sign_in }, Class::New);
    held_reply(&out, true);
    for input in [watch(), party::In::WatchRun { watcher: WATCH, sign_in, task: 999, turn: None, offset: 0 }] {
        let mut out = step(&mut engine, &env, input, Class::New);
        let Some(Request::Now(Peer::Party(party::Out::WatchRefused { watcher: WATCH, why: WatchRefusal::SignedOut }))) =
            out.pop()
        else {
            panic!("immediate signed-out refusal: {out:?}")
        };
        assert!(out.is_empty());
    }
}

fn held_reply(out: &Queue<Request>, sign_out: bool) {
    for output in out {
        if let Request::Held(Peer::Party(party::Out::Reply { to, reply: answer })) = output
            && *to == reply()
        {
            if sign_out {
                assert_eq!(*answer, people::Reply::SignedOut);
            }
            return;
        }
    }
    panic!("held party reply: {out:?}");
}

#[test]
fn public_read_continuations_are_held_and_consumed_once() {
    let env = environment();
    let mut engine = fresh_engine(&env.limits);
    fixtures::open_core(&mut engine.core, &env);
    let read = PublicRead { owner: 0, kind: 1, version: 1, project: None, task: None };
    let mut out = step(&mut engine, &env, party::In::PublicRead { reply: reply(), read }, Class::Public);
    let Some(Request::Held(Peer::Resume(first))) = out.pop() else {
        panic!("only a held continuation before durability")
    };
    assert!(out.is_empty());
    assert!((engine::PUBLIC_RESUME_START..engine::hosts::RESUME_START).contains(&first.0.raw()));
    assert_eq!(engine::class(&Event::Resume(first)), Class::Taken);

    let _header = engine.core.counters.commit_header();
    engine::step(&mut engine, &env, Event::Resume(first), &mut out);
    let Some(Request::Held(Peer::Resume(next))) = out.pop() else { panic!("newer commit extends the wait") };
    assert_ne!(first, next);
    assert!(out.is_empty());
    for stale in [first, Resume(Token::new(next.0.raw() + 1))] {
        engine::step(&mut engine, &env, Event::Resume(stale), &mut out);
        assert!(out.is_empty(), "an unheld token cannot complete the pending read");
    }
    engine::step(&mut engine, &env, Event::Resume(next), &mut out);
    let Some(Request::Held(Peer::Party(party::Out::PublicRead {
        reply: to,
        answer: PublicAnswer::Document { document: PublicDocument::Projects(_), .. },
    }))) = out.pop()
    else {
        panic!("held public read answer: {out:?}")
    };
    assert_eq!(to, reply());
    assert!(out.is_empty());
    engine::step(&mut engine, &env, Event::Resume(next), &mut out);
    assert!(out.is_empty(), "a released public read cannot answer twice");
}
