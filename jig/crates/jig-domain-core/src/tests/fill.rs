//! Store fill and admission at the high-water mark (protocol/store/growth.md, 1.2).
use super::*;
use crate::engine::application;
use crate::engine::{Peer, Request};
use jig_domain_contract as contract;

pub(super) fn filled_core(bytes: u64) -> (Core, Env<Limits>) {
    let (mut core, limits) = core();
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    drop(crate::routing::step_store(&mut core, &env, crate::engine::store::In::Fill { bytes }));
    (core, env)
}

pub(super) fn signed_in(core: &mut Core, env: &Env<Limits>) {
    drop(step(
        core,
        env,
        CoreEvent::People(people::Event::SignedIn {
            until: None,
            held: None,
            reply_to: ReplyTo::new(Token::new(7200)),
            person: 1,
            sign_in: 10,
            identity: people::Identity {
                key: people::IdentityKey { provider: 0, subject: Box::new([1]) },
                login: b"owner".as_slice().into(),
                name: b"A Person".as_slice().into(),
            },
            kind: people::Kind::Person,
        }),
    ));
    drop(step(core, env, CoreEvent::Tasks(tasks::Event::Check)));
    drop(step(core, env, CoreEvent::Tasks(tasks::Event::Restored)));
    drop(step(
        core,
        env,
        CoreEvent::Application(application::In::Period { project: 1, period: 1, budget: 1000, next: None }),
    ));
}

pub(super) fn ask(core: &mut Core, env: &Env<Limits>, ask: jig_domain_people::PartyIntent) -> Queue<Output> {
    step(
        core,
        env,
        CoreEvent::Act {
            act: Box::new({
                let intent = ask;
                ops::Act {
                    by: ops::Actor::Party { reply: ReplyTo::new(Token::new(7202)), sign_in: 10, key: [72; 16] },
                    scope: intent.scope,
                    ops: intent.ops,
                    compound: intent.compound,
                }
            }),
            carrying: None,
            models: Box::new([]),
        },
    )
}

pub(super) fn goal() -> jig_domain_people::PartyIntent {
    let mut member = fixtures::member(b"new goal", 100);
    member.tracked = Some(1);
    jig_domain_people::PartyIntent::one(
        jig_domain_contract::requests::ApplicationScope::Project(1),
        ops::Op::Create { batch: ops::Batch::People(Box::new([member])) },
    )
}

fn busy(requests: Queue<Output>) {
    let mut out = requests;
    let Some(Output::Port(Request::Held(held))) = out.pop() else { panic!("one busy answer") };
    let Peer::Party(crate::engine::party::Out::Reply { to, reply }) = held else { panic!("the party's answer") };
    assert_eq!(to.into_token(), Token::new(7202));
    assert_eq!(reply, people::Reply::Again(people::Again::Busy));
    assert!(out.is_empty(), "the refusal saves nothing");
}

#[test]
fn a_sign_in_at_the_fill_mark_is_refused() {
    let (mut core, env) = filled_core(limits().fill_mark);
    let identity = people::Identity {
        key: people::IdentityKey { provider: 0, subject: Box::new([2]) },
        login: b"second".as_slice().into(),
        name: b"B Person".as_slice().into(),
    };
    let mut out = step(
        &mut core,
        &env,
        CoreEvent::Party(crate::engine::party::In::SignIn {
            until: None,
            held: None,
            reply_to: ReplyTo::new(Token::new(7201)),
            identity,
        }),
    );
    let Some(Output::Port(Request::Now(now))) = out.pop() else { panic!("one refusal, first") };
    let Peer::Party(crate::engine::party::Out::SignInRefused { to }) = now else { panic!("the sign-in's refusal") };
    assert_eq!(to.into_token(), Token::new(7201));
    assert!(out.is_empty(), "nothing is written");
}

#[test]
fn a_chat_at_the_fill_mark_is_answered_busy() {
    let (mut core, env) = filled_core(limits().fill_mark);
    signed_in(&mut core, &env);
    busy(ask(
        &mut core,
        &env,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            ops::Op::Create { batch: ops::Batch::People(Box::new([fixtures::member(b"new chat", 100)])) },
        ),
    ));
}

#[test]
fn a_goal_below_the_fill_mark_is_made() {
    let (mut core, env) = filled_core(limits().fill_mark - 1);
    signed_in(&mut core, &env);
    let out = ask(&mut core, &env, goal());
    for request in &out {
        if let Output::Port(Request::Ask(_, contract::Ask::Resources(contract::resources::Ask::Holdings { .. }))) =
            request
        {
            panic!("no connector declares holdings");
        }
    }
    assert!(core.tasks.task(1).is_some(), "the goal was made below the mark");
}

#[test]
fn a_goal_at_the_fill_mark_is_answered_busy() {
    let (mut core, env) = filled_core(limits().fill_mark);
    signed_in(&mut core, &env);
    busy(ask(&mut core, &env, goal()));
}

#[test]
fn a_full_sign_in_pool_holds_its_answer_and_advances_the_deployment_numbers() {
    let (mut core, limits) = core();
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    let identity = people::Identity {
        key: people::IdentityKey { provider: 0, subject: Box::new([1]) },
        login: b"owner".as_slice().into(),
        name: b"A Person".as_slice().into(),
    };
    let token = Token::new(7210);
    for _ in 0..limits.people.sign_ins {
        drop(step(
            &mut core,
            &env,
            CoreEvent::Party(crate::engine::party::In::SignIn {
                until: None,
                held: None,
                reply_to: ReplyTo::new(token),
                identity: identity.clone(),
            }),
        ));
    }
    let before = core.counters.next_commit();
    assert!(!core.counters.dirty());
    let mut out = step(
        &mut core,
        &env,
        CoreEvent::Party(crate::engine::party::In::SignIn {
            until: None,
            held: None,
            reply_to: ReplyTo::new(token),
            identity,
        }),
    );
    let Some(Output::Port(Request::Held(held))) = out.pop() else { panic!("Full waits for durability") };
    let Peer::Party(crate::engine::party::Out::Reply { to, reply }) = held else { panic!("people reply") };
    assert_eq!(to.into_token(), token);
    assert_eq!(
        reply,
        people::Reply::Full {
            sign_ins: limits.people.sign_ins,
            earliest: Wall::from_nanos(limits.people.sign_in_lifetime.as_nanos()),
        }
    );
    assert!(out.is_empty(), "Full writes no people record");
    assert!(core.counters.dirty());
    let after = core.counters.next_commit();
    assert_eq!(after.people, before.people + 1);
    assert_eq!(after.sign_ins, before.sign_ins + 1);
    assert_eq!(after.commits, before.commits + 1);
}

fn take_write_holdings(core: &mut Core, env: &Env<Limits>) -> Queue<Output> {
    let hold = tasks::HoldKind::Exclusive { taken: tasks::Taken::Waits };
    let mut member = new_row(core, 1, tasks::Funder::Period { project: 1, period: 1 }, None);
    let mut holdings = List::with_capacity(2);
    for path in [b"first".as_slice(), b"second".as_slice()] {
        let resource = tasks::Name { connector: 2, path: Box::new([Box::from(path)]) };
        send_task(core, &env.limits, tasks::Event::Resource { name: resource.clone(), hold });
        send_task(
            core,
            &env.limits,
            tasks::Event::ResourceAccess {
                project: 1,
                name: resource.clone(),
                access: tasks::ResourceAccess::Writable,
            },
        );
        holdings.push(tasks::Holding::Write { resource, kind: 1, idle_bound: None }).unwrap();
    }
    member.holdings = holdings.into_boxed();
    step(
        core,
        env,
        CoreEvent::Tasks(tasks::Event::Make {
            reads_project: false,
            maker: None,
            places: Box::new([]),
            reply_to: ReplyTo::new(Token::new(7203)),
            creator: tasks::Party::Person(1),
            batch: Box::new([member]),
        }),
    )
}

#[test]
fn a_taking_tells_each_write_holds_connector_with_a_fresh_entry() {
    let (mut core, limits) = tree_core_with_kinds(
        Box::new([declared_write()]),
        Box::new([tasks::ResourceKind { kind: 1, hold: tasks::HoldKind::Exclusive { taken: tasks::Taken::Waits } }]),
    );
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    let mut out = take_write_holdings(&mut core, &env);
    let mut entries = List::with_capacity(2);
    let mut resources = List::with_capacity(2);
    while let Some(request) = out.pop() {
        if let Output::Port(Request::Ask(
            contract::Connector(connector),
            contract::Ask::Resources(contract::resources::Ask::Hold { task, resource, entry, .. }),
        )) = request
        {
            assert_eq!(task, 1);
            assert_eq!(connector, 2);
            assert_eq!(resource.connector, connector);
            assert_ne!(entry, 0);
            entries.push(entry).unwrap();
            resources.push(resource.path).unwrap();
        }
    }
    assert_eq!(entries.len(), 2);
    assert_ne!(entries.as_slice()[0], entries.as_slice()[1]);
    assert_eq!(
        resources.as_slice(),
        &[Box::from([Box::from(b"first".as_slice())]), Box::from([Box::from(b"second".as_slice())])]
    );
    let close = step(
        &mut core,
        &env,
        CoreEvent::Tasks(tasks::Event::Cancel {
            reply_to: ReplyTo::new(Token::new(7204)),
            by: tasks::Party::Person(1),
            operation: tasks::Cancel { task: 1, reason: Box::new([]), grace: None, message: None },
        }),
    );
    let mut closes = 0_u32;
    for request in &close {
        if let Output::Port(Request::Ask(
            contract::Connector(connector),
            contract::Ask::Effects(contract::effects::Ask::Close { task, .. }),
        )) = request
        {
            assert_eq!((*connector, *task), (1, 1));
            closes += 1;
        }
    }
    assert_eq!(closes, 1);
    assert!(core.decision.judgements().outstanding().is_none(), "close may be answered later");
    drop(finish_decision(&mut core, &env));
    let before = core.counters.deployment().connector_rows;
    let mut releases = 0_u32;
    for connector in [2, 1] {
        let mut out = connector_step(
            &mut core,
            &env,
            connector,
            contract::Up::Effects(contract::effects::Up::Closed { task: 1 }),
        );
        while let Some(request) = out.pop() {
            if let Output::Port(Request::Ask(
                contract::Connector(number),
                contract::Ask::Effects(contract::effects::Ask::Release { task, entry, .. }),
            )) = request
            {
                assert_eq!((connector, number, task), (1, 1, 1));
                assert_ne!(entry, 0);
                assert!(!entries.as_slice().contains(&entry));
                releases += 1;
            }
        }
    }
    assert_eq!(releases, 1);
    assert_eq!(core.counters.deployment().connector_rows, before.checked_add(1).unwrap());
    drop(connector_step(&mut core, &env, 1, contract::Up::Effects(contract::effects::Up::Released { task: 1 })));
    assert!(core.tasks.task(1).is_none(), "one declarer's answer closes the task");
}

#[test]
fn releasing_an_agent_task_tells_the_connector_its_saved_resources() {
    const TASK: u64 = 1;
    const PERSON: u64 = 1;
    const CONNECTOR: u16 = 1;
    const PERIOD: tasks::Funder = tasks::Funder::Period { project: 1, period: 1 };
    let (mut core, limits) = tree_core_with_kinds(Box::new([declared_write()]), Box::new([]));
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    let member = new_row(&core, TASK, PERIOD, None);
    fixtures::make_batch(&mut core, &limits, tasks::Party::Person(PERSON), Box::new([member]));
    let mut row = core.tasks.task(TASK).expect("agent task").clone();
    let ledger = *core.tasks.funding(PERIOD).expect("task funding");
    let saved = [tasks::SavedResource { connector: CONNECTOR, path: Box::new([b"kept work".as_slice().into()]) }];
    row.run_mut().unwrap().saved = Box::new(saved.clone());
    fixtures::restore(&mut core, &limits, Box::new([row]));
    for event in
        [tasks::Event::Restore { record: tasks::Stored::Ledger(ledger) }, tasks::Event::Check, tasks::Event::Restored]
    {
        send_task(&mut core, &limits, event);
    }
    drop(step(
        &mut core,
        &env,
        CoreEvent::Tasks(tasks::Event::Cancel {
            reply_to: ReplyTo::new(Token::new(7204)),
            by: tasks::Party::Person(PERSON),
            operation: tasks::Cancel { task: TASK, reason: Box::new([]), grace: None, message: None },
        }),
    ));
    drop(finish_decision(&mut core, &env));
    let out =
        connector_step(&mut core, &env, CONNECTOR, contract::Up::Effects(contract::effects::Up::Closed { task: TASK }));
    let mut resources = None;
    for request in &out {
        if let Output::Port(Request::Ask(
            contract::Connector(CONNECTOR),
            contract::Ask::Effects(contract::effects::Ask::Release { task: TASK, saved, .. }),
        )) = request
        {
            resources = Some(saved.as_ref());
        }
    }
    assert_eq!(resources, Some(&saved[..]));
}

#[test]
fn an_exhausted_taking_holds_the_task_without_starting_take_effects() {
    for remaining in [0, 1] {
        let (mut core, limits) = tree_core_with_write_hold();
        core.counters.deployment.connector_rows = u64::MAX - remaining;
        let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
        let mut out = take_write_holdings(&mut core, &env);
        while let Some(request) = out.pop() {
            if let Output::Port(Request::Ask(_, contract::Ask::Resources(contract::resources::Ask::Hold { .. }))) =
                request
            {
                panic!("an exhausted taking sends no numbered hold asks");
            }
        }
        let tasks::Phase::Held { why, .. } = core.tasks.task(1).unwrap().phase else { panic!("budget hold") };
        assert_eq!(why, tasks::Hold::Budget);
    }
}
