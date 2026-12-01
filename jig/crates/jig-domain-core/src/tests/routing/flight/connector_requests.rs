//! In-process authority and outcomes for an application's continuation.
#![expect(clippy::disallowed_methods, reason = "test assertions scan port output tables")]
use super::*;

const PARTY: u64 = 1;
const SIGN_IN: u64 = 9;
const RENEWED: u64 = 10;
const LIVE: u64 = 1;
const KEY: [u8; 16] = [2; 16];
const OTHER_KEY: [u8; 16] = [4; 16];
const DIGEST: [u8; 32] = [3; 32];
const CARRY: u64 = 51;
const PROJECT: requests::ApplicationScope = requests::ApplicationScope::Project(1);

fn session(core: &mut Core, env: &Env<Limits>, sign_in: u64, person: u64) {
    let identity = people::Identity {
        key: people::IdentityKey { provider: 0, subject: Box::new([u8::try_from(person).unwrap()]) },
        login: Box::from(b"owner".as_slice()),
        name: Box::new([]),
    };
    drop(step(
        core,
        env,
        CoreEvent::People(people::Event::SignedIn {
            until: None,
            held: None,
            reply_to: ReplyTo::new(Token::new(60)),
            person,
            sign_in,
            identity,
            kind: people::Kind::Person,
        }),
    ));
    assert_eq!(core.people.person(sign_in, env.now, env.wall), Some(person));
}

fn make_conversation(core: &mut Core, limits: &Limits) {
    let mut row = new_row(core, LIVE, tasks::Funder::Period { project: 1, period: 1 }, None);
    row.flags.conversation = true;
    fixtures::make_batch(core, limits, tasks::Party::Person(PARTY), Box::new([row]));
    assert!(core.tasks.task(LIVE).is_some());
}

fn hold(core: &mut Core, env: &Env<Limits>, key: [u8; 16]) {
    let out = connector_step(
        core,
        env,
        APPLICATION_CONNECTOR.0,
        contract::Up::Requests(requests::Up::KeyHeld { party: PARTY, key, digest: DIGEST }),
    );
    assert!(out.is_empty(), "keeping a key is an in-process notice");
}

fn ordinary(core: &mut Core, env: &Env<Limits>, sign_in: u64, key: [u8; 16]) -> Queue<Output> {
    step(
        core,
        env,
        CoreEvent::Act {
            act: Box::new(ops::Act::one(
                ops::Actor::Party { reply: ReplyTo::new(Token::new(61)), sign_in, key },
                requests::ApplicationScope::Own,
                ops::Op::Seen { seen: people::Seen::Results { through: 0 } },
            )),
            carrying: None,
            models: Box::new([]),
        },
    )
}

fn application(core: &mut Core, env: &Env<Limits>, digest: [u8; 32]) -> Queue<Output> {
    step(
        core,
        env,
        CoreEvent::Act {
            act: Box::new(ops::Act::one(
                ops::Actor::Party { reply: ReplyTo::new(Token::new(63)), sign_in: RENEWED, key: KEY },
                PROJECT,
                ops::Op::Application { connector: APPLICATION_CONNECTOR.0, digest },
            )),
            carrying: Some(Carrying::Application {
                owner: Token::new(64),
                carried: Some(Carried { number: CARRY, digest: [0; 32] }),
                named_tasks: Box::new([LIVE]),
            }),
            models: Box::new([]),
        },
    )
}

fn replied(out: &Queue<Output>, expected: &people::Reply) -> bool {
    for message in out {
        if let Output::Port(Request::Held(Peer::Party(engine::party::Out::Reply { reply, .. }))) = message
            && reply == expected
        {
            return true;
        }
    }
    false
}

#[test]
fn a_declared_held_key_fences_acts_and_other_digests_by_authenticated_party() {
    let config = config(41);
    let mut declarations = empty_declarations(&config);
    declarations.iter_mut().find(|row| row.connector == APPLICATION_CONNECTOR).unwrap().held_keys = 2;
    let mut limits = limits();
    limits.people.sign_ins = 3;
    limits.people.pending = 4;
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    let mut core = core_with_declarations(config, &env.limits, &declarations);
    session(&mut core, &env, SIGN_IN, PARTY);
    hold(&mut core, &env, KEY);
    hold(&mut core, &env, OTHER_KEY);
    session(&mut core, &env, RENEWED, PARTY);
    session(&mut core, &env, 11, 2);
    let conflict = people::Reply::Refused(people::Refusal::KeyConflict);
    for (sign_in, key) in [(SIGN_IN, KEY), (RENEWED, KEY), (RENEWED, OTHER_KEY)] {
        assert!(replied(&ordinary(&mut core, &env, sign_in, key), &conflict), "held {key:?} under {sign_in}");
    }
    let seen = people::Reply::Outcome(people::Outcome::MarkedSeen { seen: people::Seen::Results { through: 0 } });
    assert!(replied(&ordinary(&mut core, &env, 11, KEY), &seen), "another party's key is available");

    let mut refused = application(&mut core, &env, [9; 32]);
    let Some(Output::Port(Request::Held(Peer::Party(engine::party::Out::CarriedUnused { number: CARRY })))) =
        refused.pop()
    else {
        panic!("the carried value returns before the refusal");
    };
    assert!(replied(&refused, &conflict));
    let admitted = application(&mut core, &env, DIGEST);
    let request = admitted
        .into_iter()
        .find_map(|message| {
            if let Output::Port(Request::Ask(
                APPLICATION_CONNECTOR,
                contract::Ask::Requests(requests::Ask::Decide { request, .. }),
            )) = message
            {
                Some(*request)
            } else {
                None
            }
        })
        .expect("held digest goes to its connector");
    drop(connector_step(
        &mut core,
        &env,
        APPLICATION_CONNECTOR.0,
        contract::Up::Requests(requests::Up::Decided { request, outcome: Err(people::Again::Busy) }),
    ));
    drop(connector_step(
        &mut core,
        &env,
        APPLICATION_CONNECTOR.0,
        contract::Up::Requests(requests::Up::KeyFreed { party: PARTY, key: KEY }),
    ));
    assert!(replied(&ordinary(&mut core, &env, RENEWED, OTHER_KEY), &conflict), "only one key was freed");
    drop(finish_decision(&mut core, &env));
    let freed = ordinary(&mut core, &env, RENEWED, KEY);
    assert!(replied(&freed, &seen), "a freed key is available: {freed:?}");
}

#[test]
fn an_application_continuation_carries_current_named_tasks_and_creating_offer_until_sign_out_or_expiry() {
    for expire in [false, true] {
        let (mut core, limits) = tree_core();
        make_conversation(&mut core, &limits);
        let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
        session(&mut core, &env, RENEWED, PARTY);
        let initial = application(&mut core, &env, DIGEST).into_boxed();
        let (request, expected_facts, expected_named) = initial
            .iter()
            .find_map(|message| {
                if let Output::Port(Request::Ask(
                    APPLICATION_CONNECTOR,
                    contract::Ask::Requests(requests::Ask::Decide { request, facts, named_tasks, .. }),
                )) = message
                {
                    Some((*request, facts, named_tasks))
                } else {
                    None
                }
            })
            .expect("Decide");
        let resume = |core: &mut Core, env: &Env<Limits>| {
            connector_step(
                core,
                env,
                APPLICATION_CONNECTOR.0,
                contract::Up::Requests(requests::Up::Continue { request, named: Box::new([LIVE]) }),
            )
            .into_boxed()
        };
        let continued = resume(&mut core, &env);
        let [
            Output::Port(Request::Ask(
                APPLICATION_CONNECTOR,
                contract::Ask::Requests(requests::Ask::Continued {
                    request: answered,
                    facts: Some(facts),
                    named_tasks,
                }),
            )),
        ] = continued.as_ref()
        else {
            panic!("Continued: {continued:?}")
        };
        assert_eq!((*answered, facts, named_tasks), (request, expected_facts, expected_named));
        let Some(Ok(_)) = facts.creating_offer.as_deref() else { panic!("the creating offer is admitted") };
        assert_eq!(named_tasks[0].context.as_ref().unwrap().task, LIVE);
        assert_eq!(
            named_tasks[0].live_conversation_requester,
            Some(PARTY),
            "only the live conversation's requester can attend"
        );

        let mut later = Env { now: env.now, wall: env.wall, limits };
        if expire {
            later.wall = Wall::from_nanos(env.limits.people.sign_in_lifetime.as_nanos());
        } else {
            drop(step(
                &mut core,
                &env,
                CoreEvent::People(people::Event::SignOut { reply_to: ReplyTo::new(Token::new(65)), sign_in: RENEWED }),
            ));
        }
        let refused = resume(&mut core, &later);
        let [
            Output::Port(Request::Ask(
                APPLICATION_CONNECTOR,
                contract::Ask::Requests(requests::Ask::Continued { request: answered, facts: None, named_tasks }),
            )),
        ] = refused.as_ref()
        else {
            panic!("Continue must withhold facts when expire={expire}: {refused:?}")
        };
        assert_eq!(*answered, request);
        assert!(named_tasks.is_empty());
    }
}

#[test]
fn cancel_parts_distinguish_a_live_out_of_scope_task_from_closed_or_forgotten_tasks() {
    for (phase, expected) in [
        (None, true),
        (
            Some(tasks::Phase::Closing(tasks::Closing {
                stage: tasks::Stage::Effects,
                ending: tasks::Ending::Failed { reason: Box::new([]) },
            })),
            true,
        ),
        (Some(tasks::Phase::Active(tasks::Active::Idle)), false),
    ] {
        let (mut core, limits) = tree_core();
        make_conversation(&mut core, &limits);
        let rows: Box<[tasks::TaskRecord]> = if let Some(phase) = phase {
            let mut row = core.tasks.task(LIVE).unwrap().clone();
            row.phase = phase;
            Box::new([row])
        } else {
            // No retained task row after restoring a store that has forgotten it.
            Box::new([])
        };
        fixtures::restore(&mut core, &limits, rows);
        let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
        session(&mut core, &env, SIGN_IN, PARTY);
        let (request, _) = admit_application(&mut core, &env, PROJECT);
        let mismatched = requests::ApplicationScope::Project(2);
        let intent = requests::PartyIntent::one(
            mismatched,
            ops::Op::Cancel { task: LIVE, reason: Box::from(b"Compensate".as_slice()), grace: None },
        );
        let mut engine = Engine::from_core(core);
        let mut outputs = Queue::uncapped();
        engine::step(&mut engine, &env, part_input(request, intent), &mut outputs);
        let Some(Request::Ask(
            APPLICATION_CONNECTOR,
            contract::Ask::Requests(requests::Ask::PartAnswered { request: answered, outcome, closed }),
        )) = outputs.pop()
        else {
            panic!("one compensation answer: {outputs:?}");
        };
        assert_eq!(answered, request);
        assert_eq!(outcome, people::Outcome::refused(people::Refusal::Unknown));
        assert_eq!(closed, expected);
        assert!(outputs.is_empty());
    }
}
