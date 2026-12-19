//! The parties' port and public read continuations.

use super::{Engine, Event, Request, engine, environment, fixtures, fresh_engine, sign_in};
use crate::test_access;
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
    let mut env = environment();
    let mut engine = fresh_engine(&env.limits);
    fixtures::open_core(&mut engine.core, &env);
    let mut signed = step(&mut engine, &env, sign_in(), Class::New);
    let Some(Request::Write(_)) = signed.pop() else { panic!("sign-in writes before release") };
    let mut session = None;
    for output in &signed {
        if let Request::Held(Peer::Party(party::Out::Reply {
            reply: people::Reply::SignedIn { sign_in, person, .. },
            ..
        })) = output
        {
            session = Some((*sign_in, *person));
        }
    }
    let (sign_in, person) = session.expect("the sign-in's reply is held on the parties' port");
    let mut out = step(&mut engine, &env, party::In::Whose { reply_to: reply(), sign_in }, Class::New);
    let Some(Request::Held(Peer::Party(party::Out::Reply { to, reply: people::Reply::Signer(Some(_)) }))) = out.pop()
    else {
        panic!("held Whose answer: {out:?}")
    };
    assert_eq!(to, reply());
    assert!(out.is_empty());

    // Sign-in at 0 s, renewed at 50 s for a fresh 90 s window.
    let renew_at = skein_lib::Duration::from_secs(50).as_nanos();
    let renewed_until = skein_lib::Wall::from_nanos(skein_lib::Duration::from_secs(140).as_nanos());
    env.now = skein_lib::Time::from_nanos(renew_at);
    env.wall = skein_lib::Wall::from_nanos(renew_at);
    let mut out = step(&mut engine, &env, party::In::Renew { reply_to: reply(), sign_in }, Class::New);
    let Some(Request::Write(crate::Write::Save(crate::Record::People(people::Stored::SignIn {
        number,
        person: owner,
        expires,
    })))) = out.pop()
    else {
        panic!("renewal writes before release: {out:?}");
    };
    assert_eq!((number, owner, expires), (sign_in, person, renewed_until));
    let Some(Request::Held(Peer::Party(party::Out::Reply { to, reply: answer }))) = out.pop() else {
        panic!("renewal holds its answer for durability: {out:?}");
    };
    assert_eq!(to, reply());
    assert_eq!(answer, people::Reply::Renewed { expires: renewed_until });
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
    let mut out = step(
        &mut engine,
        &env,
        party::In::Read {
            reader: reads::Reader::Party { reply: reply(), sign_in },
            read: reads::Read::Task { task: 999 },
        },
        Class::New,
    );
    let Some(Request::Held(Peer::Party(party::Out::Read {
        answer: reads::Answer::None(reads::Why::SignedOut), ..
    }))) = out.pop()
    else {
        panic!("a read of the signed-out session is answered signed out: {out:?}")
    };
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
    let _committed = engine.core.counters.next_commit();
    assert!(engine.core.quiescent(true), "the open engine starts quiet");
    let read = PublicRead { owner: 0, kind: 1, version: 1, project: None, task: None };
    let mut out = step(&mut engine, &env, party::In::PublicRead { reply: reply(), read }, Class::Public);
    let Some(Request::Held(Peer::Resume(first))) = out.pop() else {
        panic!("only a held continuation before durability")
    };
    assert!(out.is_empty());
    assert!(engine.core.quiescent(true), "the journal alone owes the resumption");
    assert!(engine::idle(&engine), "the engine has no work until release");
    assert_eq!(engine::class(&Event::Resume(first)), Class::Taken);

    let _header = engine.core.counters.commit_header();
    engine::step(&mut engine, &env, Event::Resume(first), &mut out);
    let Some(Request::Held(Peer::Resume(next))) = out.pop() else { panic!("newer commit extends the wait") };
    assert_ne!(first, next);
    assert!(out.is_empty());
    for stale in [first, Resume(Token::new(u64::MAX))] {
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

#[test]
fn a_resume_does_not_consume_a_live_party_flight() {
    use crate::routing::flight::{Flight, Kind};

    let env = environment();
    let mut engine = fresh_engine(&env.limits);
    let token = engine.core.flights.fly(Flight::Party { request: REPLY });
    let mut out = Queue::uncapped();
    engine::step(&mut engine, &env, Event::Resume(Resume(token)), &mut out);
    assert!(out.is_empty());
    let Some(Flight::Party { request }) = engine.core.flights.land_kind(token, Kind::Party) else {
        panic!("a Resume leaves a live party flight in place");
    };
    assert_eq!(request, REPLY);
}

const MILESTONE: u64 = 1;
const ENDED_DELEGATE: u64 = 2;
const HELD_DELEGATE: u64 = 3;
const HELD_AT: skein_lib::Wall = skein_lib::Wall::from_nanos(31);
const PART_OWNER: u16 = 1;
const PART_KIND: u32 = 3;

fn milestone_with_delegates() -> (Engine, Env<Limits>, Box<jig_domain_tasks::TaskRecord>) {
    use crate::tests::{inbox_kind, new_row, tree_core_with_declarations};
    use jig_domain_tasks as tasks;
    let (mut core, limits) = tree_core_with_declarations(
        Box::new([]),
        Box::new([]),
        &[],
        &[],
        &[],
        crate::tests::limits().brief,
        |config, _| {
            let mut kind = inbox_kind(config.connectors[0]);
            kind.owner = PART_OWNER;
            kind.kind = PART_KIND;
            config.parts = Box::new([kind]);
        },
    );
    let mut milestone = new_row(&core, MILESTONE, tasks::Funder::Period { project: 1, period: 1 }, Some(1));
    milestone.executor = tasks::Executor::Procedure { connector: crate::RECURRING, code: crate::GATHERING };
    milestone.flags.ended_by = tasks::EndedBy::Requester;
    fixtures::make_batch(&mut core, &limits, tasks::Party::Person(1), Box::new([milestone]));
    let ended = new_row(&core, ENDED_DELEGATE, tasks::Funder::Task(MILESTONE), Some(2));
    let held = new_row(&core, HELD_DELEGATE, tasks::Funder::Task(MILESTONE), Some(3));
    let env = Env { wall: HELD_AT, limits, ..environment() };
    let mut made = Queue::uncapped();
    tasks::step(
        &mut core.tasks,
        &env.with(limits.tasks),
        tasks::Event::Make {
            reads_project: true,
            maker: Some(1),
            places: Box::new([]),
            reply_to: reply(),
            creator: tasks::Party::Task(MILESTONE),
            batch: Box::new([ended, held]),
        },
        &mut made,
    );
    assert!(core.tasks.task(ENDED_DELEGATE).is_some(), "the delegate batch was admitted: {made:?}");
    let mut kept = None;
    for event in [
        tasks::Event::Cancel {
            reply_to: reply(),
            by: tasks::Party::Task(MILESTONE),
            operation: tasks::Cancel { task: ENDED_DELEGATE, reason: Box::new([]), grace: None, message: None },
        },
        tasks::Event::EffectsSettled { task: ENDED_DELEGATE },
        tasks::Event::Settled { task: ENDED_DELEGATE },
        tasks::Event::HoldTask { task: HELD_DELEGATE, why: tasks::Hold::Budget },
    ] {
        let mut out = Queue::uncapped();
        tasks::step(&mut core.tasks, &env.with(limits.tasks), event, &mut out);
        while let Some(request) = out.pop() {
            if let tasks::Request::Save { record: tasks::Stored::Ended(row) } = request {
                kept = Some(row);
            }
        }
    }
    (Engine::from_core(core), env, kept.expect("retained delegate"))
}

#[test]
fn milestone_parts_carry_the_held_and_ended_delegate_facts() {
    use crate::engine::store;
    use crate::tests::stored_row;
    use jig_domain_contract::{Ask, parts};
    use jig_domain_tasks as tasks;
    use skein_lib::List;
    let (mut engine, env, ended) = milestone_with_delegates();
    let phase = match &test_access::core(&engine).tasks.task(MILESTONE).unwrap().phase {
        tasks::Phase::Waiting => documents::PhaseClass::Waiting,
        tasks::Phase::Active(_) => documents::PhaseClass::Working,
        other @ (tasks::Phase::Closing(_) | tasks::Phase::Held { .. } | tasks::Phase::Ended(_)) => {
            panic!("milestone ready for a line: {other:?}");
        }
    };
    let mut out = step(
        &mut engine,
        &env,
        party::In::Read {
            reader: reads::Reader::Application { reply: reply(), party: 1 },
            read: reads::Read::Tasks {
                query: documents::TaskQuery {
                    project: Some(1),
                    requester: None,
                    root: None,
                    parent: None,
                    label: None,
                    phase: Some(phase),
                    executor: Some(documents::ExecutorKind::Procedure),
                    tracked: Some(true),
                    work_roots: false,
                    order: documents::QueryOrder::Priority,
                    parts: List::from_boxed(Box::new([parts::PartAsk {
                        owner: PART_OWNER,
                        kind: PART_KIND,
                        version: 1,
                    }])),
                },
                live: None,
                ended: None,
            },
        },
        Class::New,
    );
    let Some(Request::Held(Peer::Store(store::Out::Load { load, range: store::Range::Read(range) }))) = out.pop()
    else {
        panic!("ended identities are joined before the parts ask: {out:?}")
    };
    assert_eq!(range.scope, reads::Scope::EndedDelegates { task: MILESTONE });
    assert!(out.is_empty(), "no parts ask before its delegate facts");
    let mut row = stored_row(
        crate::Record::Tasks(tasks::Stored::EndedDelegate(tasks::Edge { requester: MILESTONE, task: ENDED_DELEGATE })),
        None,
    );
    row.owner = Some(ended);
    engine::step(
        &mut engine,
        &env,
        Event::Store(store::In::Loaded {
            load,
            result: store::Answer::Rows(store::Rows::Read { rows: Box::new([row]), next: None }),
        }),
        &mut out,
    );
    let Some(Request::Ask(_, Ask::Parts(parts::Ask::Lines(ask)))) = out.pop() else { panic!("one parts ask: {out:?}") };
    assert_eq!(ask.rows.len(), 1);
    let [row] = ask.facts.as_slice() else { panic!("one row's facts") };
    assert_eq!(row.task, MILESTONE);
    assert_eq!(row.live_delegates, 1);
    assert_eq!(row.ended, parts::EndedCounts { done: 0, failed: 0, cancelled: Some(1) });
    assert_eq!(row.requester_name.as_deref(), Some(b"A Person".as_slice()));
    assert_eq!(row.milestone, Some(MILESTONE));
    let [held, ended] = row.delegates.as_slice() else { panic!("one held and one ended: {:?}", row.delegates) };
    assert_eq!((held.number, held.tracked), (HELD_DELEGATE, Some(3)));
    assert_eq!(held.hold, Some(parts::TaskHold { why: tasks::Hold::Budget, since: HELD_AT }));
    assert_eq!((ended.number, ended.tracked), (ENDED_DELEGATE, Some(2)));
    assert_eq!(ended.status, Some(tasks::Status::Cancelled));
    assert!(!row.delegates_cut);
    assert!(out.is_empty());
}
