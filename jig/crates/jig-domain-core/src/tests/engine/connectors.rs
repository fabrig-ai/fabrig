//! Connector port decisions (jig/docs/design/domain/engine/vocabulary.md, 2.5).

mod account_holds;
mod entry_numbers;
mod party_facts;
mod signers;
mod task_operations;

use super::*;
use crate::engine::Class;
use crate::engine::{Peer, Request, hosts::HostWork};
use crate::engine::{application, host::Assemble, store::Write};
use crate::test_access;
use jig_domain_authority as authority;
use jig_domain_contract::ops;
use jig_domain_contract::{
    self as contract, Connector, Declaration, Released, Up, effects, lifecycle, parts, procedures, requests, resources,
    topics,
};
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use skein_lib::{Journal, Released as JournalRelease};

const DECLARER: Connector = Connector(1);
const EMPTY: Connector = Connector(2);
const OWNER: Token = Token::new(31);
const TASK: u64 = 1;
const TOPIC: u64 = 3;
const SUBSCRIPTION: u64 = 2; // One message-family number is already used by the subscribing run fixture.
const ENTRY: u64 = 7;
const PERSON: u64 = 1;
const PROJECT: u32 = 1;
const WATCHED: &[u8] = b"watched";
const EFFECT_KIND: u16 = 1;
const KEY: [u8; 16] = [0xf5; 16];
const CALL: crate::CallKey = crate::CallKey { task: TASK, attempt: 1, completion: 1, position: 0 };

pub(super) fn declarations() -> [Declaration; 2] {
    [
        Declaration::empty(EMPTY),
        Declaration {
            connector: DECLARER,
            resources: Box::new([resources::ResourceKind { kind: 1, hold: resources::Rule::Shared }]),
            effects: Box::new([effects::EffectKind {
                kind: EFFECT_KIND,
                form: effects::EffectForm::Set,
                recovery: effects::Recovery::Keyed,
                waits_for_dependencies: false,
            }]),
            projects_goals: true,
            plans: false,
            settings_revisions: false,
            judges_entrances: false,
            held_keys: 0,
        },
    ]
}

fn port_twins() -> (Core, Engine, Env<Limits>) {
    let env = environment();
    let config = config(SEED);
    let mut core = Core::new(config.clone(), &declarations(), &env.limits).expect("two declared connectors");
    let mut engine = Engine::new(config, &declarations(), &env.limits).expect("two declared connectors");
    fixtures::open_core(&mut core, &env);
    fixtures::open_core(&mut engine.core, &env);
    (core, engine, env)
}

fn compare(core: &mut Core, engine: &Engine, env: &Env<Limits>, expected: Queue<Output>, actual: Queue<Request>) {
    let mut expected_out = Queue::uncapped();
    engine::hosts::emit(core, env, expected, &mut expected_out);
    let hash = BuildHasherDefault::<DefaultHasher>::default();
    assert_eq!(hash.hash_one(&expected_out), hash.hash_one(&actual), "{expected_out:?} differs from {actual:?}");
    assert_eq!(hash.hash_one(core), hash.hash_one(test_access::core(engine)), "same core state after the decision");
}

#[test]
fn lifecycle_port() {
    let (mut core, mut engine, env) = port_twins();
    // Drive a real start on fresh twins: catch-up still asks both connectors, in order.
    let mut core_start = Core::new(config(SEED), &declarations(), &env.limits).unwrap();
    let mut startup = Queue::uncapped();
    let requests = crate::tests::finish_start(&mut core_start, &env);
    engine::hosts::emit(&mut core_start, &env, requests, &mut startup);
    let mut catch_up = List::with_capacity(2);
    while let Some(out) = startup.pop() {
        if let Request::Ask(number, contract::Ask::Lifecycle(lifecycle::Ask::CatchUp)) = out {
            catch_up.push(number).expect("two configured connectors");
        }
    }
    assert_eq!(catch_up.as_slice(), [DECLARER, EMPTY]);
    for stage in [lifecycle::RestartStage::ReadAfresh, lifecycle::RestartStage::Settled] {
        core.catch_up_done(EMPTY.0, stage);
        let input = Event::Connector(EMPTY, Up::Lifecycle(lifecycle::Up::Done { stage }));
        assert_eq!(engine::class(&input), Class::Taken);
        let mut out = Queue::uncapped();
        engine::step(&mut engine, &env, input, &mut out);
        let mut expected = Queue::uncapped();
        if stage == lifecycle::RestartStage::Settled {
            expected
                .push(Output::Port(Request::Now(Peer::Application(application::Out::CaughtUp { connector: EMPTY.0 }))));
        }
        compare(&mut core, &engine, &env, expected, out);
    }
    assert!(test_access::core(&engine).caught_up(EMPTY.0));
    assert!(!test_access::core(&engine).caught_up(DECLARER.0));
}

#[test]
fn reservation_answers_in_the_step() {
    let (_, mut engine, env) = port_twins();
    let mut out = Queue::uncapped();
    for expected in [true, false] {
        let input = Event::Connector(DECLARER, Up::Requests(requests::Up::Reserve { request: OWNER, key: CALL }));
        assert_eq!(engine::class(&input), Class::Taken);
        engine::step(&mut engine, &env, input, &mut out);
        let Some(Request::Ask(DECLARER, contract::Ask::Requests(requests::Ask::Reserved { request: OWNER, reserved }))) =
            out.pop()
        else {
            panic!("the reservation answers its connector within the step: {out:?}");
        };
        assert_eq!(reserved, expected);
        assert!(out.is_empty(), "a reservation produces no other outputs");
        assert!(test_access::core(&engine).call_pending(CALL));
    }
}

#[test]
fn connector_decision_notifies_then_saves_without_relay() {
    let (core, limits) = crate::tests::claimed_call_room();
    let mut engine = Engine::from_core(core);
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    let key = crate::tests::ROOM_CALL;
    let part = crate::CallPart::Connector { connector: DECLARER.0 };
    let input =
        || Event::Hosting(engine::host::Hosting::ConnectorDecided { connector: DECLARER, key, part: part.clone() });
    let mut out = Queue::uncapped();
    assert_eq!(engine::class(&input()), Class::Taken);
    engine::step(&mut engine, &env, input(), &mut out);
    let Some(Request::Ask(DECLARER, contract::Ask::Requests(requests::Ask::Kept { key: kept }))) = out.pop() else {
        panic!("the engine first notifies the connector: {out:?}");
    };
    let Some(Request::Write(Write::Save(crate::Record::Core(crate::CoreRecord::Call(row))))) = out.pop() else {
        panic!("the engine then saves the core call: {out:?}");
    };
    assert_eq!((kept, row.key, &row.part, row.settled.as_ref()), (key, key, &part, None));
    assert_eq!(test_access::core(&engine).call_record(key), Some(row));
    assert_eq!(test_access::core(&engine).counters.deployment.calls, 1);
    assert!(out.is_empty(), "the connector owns the relay");

    engine::step(&mut engine, &env, input(), &mut out);
    assert!(out.is_empty(), "a second decision for a kept call emits neither notice nor write");
    assert_eq!(test_access::core(&engine).counters.deployment.calls, 1);
}

#[test]
fn adoption_preflight_refuses_with_only_a_notification() {
    let (_, mut engine, env) = port_twins();
    let mut out = Queue::uncapped();
    let project = u32::MAX;
    let parties =
        Box::new([lifecycle::AdoptedParty { subject: b"collaborator".as_slice().into(), role: ops::Role::Member }]);
    let input = Event::Connector(
        DECLARER,
        Up::Lifecycle(lifecycle::Up::Adopt { request: OWNER, project, provider: 0, parties }),
    );
    assert_eq!(engine::class(&input), Class::Taken);
    engine::step(&mut engine, &env, input, &mut out);
    let Some(Request::Ask(
        DECLARER,
        contract::Ask::Lifecycle(lifecycle::Ask::Adopted {
            request: OWNER,
            outcome: Err(people::Outcome::Again(people::Again::Busy)),
        }),
    )) = out.pop()
    else {
        panic!("the refused adoption answers its connector with Again(Busy): {out:?}");
    };
    assert!(out.is_empty(), "a refused preflight produces no other outputs");
}

#[test]
fn preflighted_collaborators_install_an_identity_and_its_project_role() {
    const PROVIDER: u16 = 0;
    const SUBJECT: &[u8] = b"collaborator";
    const ROLE: ops::Role = ops::Role::Maintainer;
    let (mut core, limits) = crate::tests::core();
    // The fixture restores the owner directly in people; keep its number in the core too.
    core.counters.deployment.people = PERSON;
    let mut engine = Engine::from_core(core);
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    let mut out = Queue::uncapped();
    let input = Event::Connector(
        DECLARER,
        Up::Lifecycle(lifecycle::Up::Adopt {
            request: OWNER,
            project: PROJECT,
            provider: PROVIDER,
            parties: Box::new([lifecycle::AdoptedParty { subject: SUBJECT.into(), role: ROLE }]),
        }),
    );
    assert_eq!(engine::class(&input), Class::Taken);
    engine::step(&mut engine, &env, input, &mut out);
    let Some(Request::Ask(
        DECLARER,
        contract::Ask::Lifecycle(lifecycle::Ask::Adopted { request: OWNER, outcome: Ok(collaborators) }),
    )) = out.pop()
    else {
        panic!("preflight answers its connector with the numbered parties: {out:?}");
    };
    assert!(out.is_empty(), "preflight produces no other outputs");
    let [collaborator] = collaborators.as_ref() else { panic!("one preflighted collaborator") };
    let identity = collaborator.identity.clone();
    let person = collaborator.candidate;
    assert!(test_access::core(&engine).people.identity(person).is_none(), "preflight reserves the person number only");
    let event = CoreEvent::People(people::Event::Seed { project: PROJECT, collaborators: collaborators.clone() });
    let input =
        Event::Connector(DECLARER, Up::Lifecycle(lifecycle::Up::Collaborators { project: PROJECT, collaborators }));
    assert_eq!(engine::class(&input) == Class::New, event.new_work());
    assert_eq!(engine::class(&input), Class::New);

    engine::step(&mut engine, &env, input, &mut out);
    let Some(Request::Write(Write::Save(crate::Record::People(people::Stored::Person { number, identity: saved })))) =
        out.pop()
    else {
        panic!("the decision first saves the missing identity: {out:?}");
    };
    assert_eq!((number, saved.key), (person, identity.clone()));
    let Some(Request::Write(Write::Save(crate::Record::People(people::Stored::Roles { project: PROJECT, holdings })))) =
        out.pop()
    else {
        panic!("the decision saves the roster after the identity: {out:?}");
    };
    assert_eq!(
        holdings.as_ref(),
        [people::Holding { person: PERSON, role: ops::Role::Owner }, people::Holding { person, role: ROLE }]
    );
    assert_eq!(test_access::core(&engine).people.role_for_identity(identity, PROJECT), Some((person, ROLE)));
    assert!(out.is_empty());
}

fn open_period(core: &mut Core, env: &Env<Limits>, project: u32) -> tasks::Funder {
    crate::tests::send_task(
        core,
        &env.limits,
        tasks::Event::OpenPeriod { reply_to: ReplyTo::new(OWNER), project, period: 1, budget: 1000 },
    );
    tasks::Funder::Period { project, period: 1 }
}

#[test]
fn an_effect_owner_is_given_before_its_description_is_asked() {
    use crate::judgements::Subject;
    let (_, mut engine, env) = port_twins();
    let core = &mut engine.core;
    let funder = open_period(core, &env, PROJECT);
    let goal = crate::tests::new_row(core, TASK, funder, Some(1));
    fixtures::make_batch(core, &env.limits, tasks::Party::Person(1), Box::new([goal]));
    assert!(core.effects.projections().contains_key(&TASK));
    drop(crate::finish_decision(core, &env));
    let mut out = Queue::uncapped();
    let request = OWNER;
    let input = Event::Connector(DECLARER, Up::Effects(effects::Up::Owner { request }));
    assert_eq!(engine::class(&input), Class::Taken);
    engine::step(&mut engine, &env, input, &mut out);
    let Some(Request::Ask(DECLARER, contract::Ask::Effects(effects::Ask::Owner { request: echoed, owner }))) =
        out.pop()
    else {
        panic!("the owner is given within the step")
    };
    assert_eq!(echoed, request);
    assert!(out.is_empty(), "only the owner notification");
    assert!(test_access::core(&engine).decision.judgements().outstanding().is_none(), "the owner is not a judgement");

    let start = Up::Effects(effects::Up::Start {
        owner: Token::new(u64::MAX),
        origin: effects::EffectOrigin::Projection { goal: TASK, entry: None },
    });
    engine::step(&mut engine, &env, Event::Connector(DECLARER, start), &mut out);
    assert!(out.is_empty(), "starting with an unknown owner is ignored");

    let start = Up::Effects(effects::Up::Start {
        owner,
        origin: effects::EffectOrigin::Projection { goal: TASK, entry: None },
    });
    engine::step(&mut engine, &env, Event::Connector(DECLARER, start), &mut out);
    let Some(Request::Ask(DECLARER, contract::Ask::Effects(effects::Ask::Describe { owner: asked }))) = out.pop()
    else {
        panic!("effect owner asked")
    };
    assert_eq!(asked, owner);
    assert!(out.is_empty());

    engine::step(
        &mut engine,
        &env,
        Event::Connector(DECLARER, Up::Effects(effects::Up::Busy { owner: OWNER })),
        &mut out,
    );
    assert!(out.is_empty(), "an unasked answer follows its normal route");
    // Pin the invariant without invoking the fail-stop on an incomplete decision.
    assert_eq!(
        test_access::core(&engine).decision.judgements().outstanding(),
        Some((DECLARER.0, Subject::Describe(owner)))
    );

    engine::step(&mut engine, &env, Event::Connector(DECLARER, Up::Effects(effects::Up::Busy { owner })), &mut out);
    assert!(test_access::core(&engine).decision.judgements().outstanding().is_none());
    engine::finish(&mut engine, &env, &mut out);
}

#[test]
fn a_lines_operation_can_end_in_a_later_decision() {
    let (mut core, _, env) = port_twins();
    let mut asks = Queue::uncapped();
    asks.push(Output::Port(Request::Ask(
        DECLARER,
        contract::Ask::Parts(parts::Ask::Lines(parts::PartsAsk {
            token: OWNER,
            party: PERSON,
            kinds: List::with_capacity(0),
            rows: List::with_capacity(0),
            facts: List::with_capacity(0),
        })),
    )));
    core.decision.judgements_mut().issued(&asks);
    assert_eq!(core.decision.judgements().outstanding(), None, "a pending lines operation is not a judgement");
    drop(crate::finish_decision(&mut core, &env));
}

#[test]
fn a_procedure_start_names_only_a_direct_person_conversation() {
    const REQUESTER: u64 = 2;
    const CODE: u32 = 1;
    const FIRST_STEP: u64 = 1;
    for (parent_conversation, expected) in [(Some(true), Some(REQUESTER)), (Some(false), None), (None, None)] {
        let (_, mut engine, env) = port_twins();
        let core = &mut engine.core;
        let period = open_period(core, &env, PROJECT);
        let (creator, funder) = match parent_conversation {
            Some(conversation) => {
                let mut parent = crate::tests::new_row(core, REQUESTER, period, None);
                parent.flags.conversation = conversation;
                fixtures::make_batch(core, &env.limits, tasks::Party::Person(PERSON), Box::new([parent]));
                (tasks::Party::Task(REQUESTER), tasks::Funder::Task(REQUESTER))
            }
            None => (tasks::Party::Person(PERSON), period),
        };
        let mut procedure = crate::tests::new_row(core, TASK, funder, None);
        procedure.executor = tasks::Executor::Procedure { connector: DECLARER.0, code: CODE };
        fixtures::make_batch(core, &env.limits, creator, Box::new([procedure]));
        crate::routing::children::remember_due(core, TASK, false);
        let mut out = Queue::uncapped();
        engine::fire(&mut engine, &env, Timer::Activate, &mut out);
        let mut start = None;
        while let Some(output) = out.pop() {
            if let Request::Ask(DECLARER, contract::Ask::Procedures(ask @ procedures::Ask::Start { .. })) = output {
                assert!(start.replace(ask).is_none(), "one procedure start");
            }
        }
        let start = start.expect("start of the assigned procedure");
        let procedures::Ask::Start { context, step: FIRST_STEP, chat } = &start else {
            panic!("first step of the procedure: {start:?}");
        };
        assert_eq!(context.task, TASK);
        assert_eq!(*chat, expected, "requester's conversation flag: {parent_conversation:?}");
    }
}

#[test]
fn a_kept_effect_names_its_tasks_project() {
    const OTHER_PROJECT: u32 = 3;
    const TRACKED: u32 = 1;
    let (mut engine, env) = engine_with_effect_grant(OTHER_PROJECT, &[]);
    let core = &mut engine.core;
    let funder = open_period(core, &env, OTHER_PROJECT);
    let mut goal = crate::tests::new_row(core, TASK, funder, Some(TRACKED));
    goal.project = OTHER_PROJECT;
    fixtures::make_batch(core, &env.limits, tasks::Party::Person(PERSON), Box::new([goal]));
    let owner = core.flights.effect_owner();
    let mut out = Queue::uncapped();
    let start = effects::Up::Start { owner, origin: effects::EffectOrigin::Projection { goal: TASK, entry: None } };
    engine::step(&mut engine, &env, Event::Connector(DECLARER, Up::Effects(start)), &mut out);
    let description = Box::new(effects::EffectDescription { connector: DECLARER.0, purpose: ENTRY, effect: effect() });
    out = Queue::uncapped();
    engine::step(
        &mut engine,
        &env,
        Event::Connector(DECLARER, Up::Effects(effects::Up::Described { owner, description })),
        &mut out,
    );
    let mut kept = None;
    for output in &out {
        if let Request::Ask(DECLARER, contract::Ask::Effects(keep @ effects::Ask::Keep { task: TASK, .. })) = output {
            assert!(kept.replace(keep).is_none(), "one effect kept");
        }
    }
    let Some(effects::Ask::Keep { owner: kept_owner, project, .. }) = kept else {
        panic!("keep the effect: {out:?}");
    };
    assert_eq!(*kept_owner, owner);
    assert_eq!(*project, Some(OTHER_PROJECT));
    drop(crate::finish_decision(&mut engine.core, &env));
}

fn engine_with_effect_grant(project: u32, requirements: &[authority::Requirement]) -> (Engine, Env<Limits>) {
    engine_with_effect_grant_and_entrance(project, requirements, false)
}

fn engine_with_effect_grant_and_entrance(
    project: u32,
    requirements: &[authority::Requirement],
    judges_entrances: bool,
) -> (Engine, Env<Limits>) {
    const PROJECTS_WITH_EFFECT: u32 = 2; // The default project and the effect's project.
    let mut env = environment();
    env.limits.people.people = 3; // The deployment owner and two project members.
    let mut config = config(SEED);
    let grant = authority::Grant {
        connector: DECLARER.0,
        kind: EFFECT_KIND,
        pattern: authority::Pattern { segments: Box::new([]), last: authority::Last::Exact(WATCHED.into()) },
    };
    config.defaults.rules.ceiling.grants = Box::new([grant.clone()]);
    let seed = &mut config.seed_projects[0];
    seed.policy.policy.ceiling.grants = Box::new([grant.clone()]);
    seed.policy.policy.roles[0].authority.grants = Box::new([grant.clone()]);
    seed.policy.policy.projections = Box::new([grant]);
    seed.policy.policy.requirements = requirements.into();
    if project != PROJECT {
        env.limits.authority.projects = PROJECTS_WITH_EFFECT;
        env.limits.people.projects = PROJECTS_WITH_EFFECT + 1; // A separate roster for the deployment.
        let other =
            crate::SeedProject { number: project, name: Box::from("Another-project"), policy: seed.policy.clone() };
        config.seed_projects = Box::new([config.seed_projects[0].clone(), other]);
    }
    let mut declarations = declarations();
    declarations[0].judges_entrances = judges_entrances;
    let mut engine = Engine::new(config, &declarations, &env.limits).expect("connector with a grant");
    fixtures::open_core(&mut engine.core, &env);
    (engine, env)
}

fn effect() -> authority::Effect {
    authority::Effect {
        connector: DECLARER.0,
        kind: EFFECT_KIND,
        name: authority::Name { segments: Box::new([WATCHED.into()]) },
        state: [0; 32],
        price: None,
        access: authority::EffectAccess::Owned,
        additional: Box::new([]),
        guards: Box::new([]),
    }
}

#[test]
fn held_connector_outputs_reach_the_port_in_order() {
    let (_, mut engine, env) = port_twins();
    let outcome = people::Outcome::Again(people::Again::NotReady);
    let mut requests = Queue::uncapped();
    requests.push(Output::Port(Request::Held(Peer::Connector(DECLARER, Released::Make { entry: ENTRY }))));
    requests.push(Output::Port(Request::Held(Peer::Connector(
        EMPTY,
        Released::Answered { key: KEY, outcome: outcome.clone() },
    ))));
    let mut out = Queue::uncapped();
    engine::hosts::emit(&mut engine.core, &env, requests, &mut out);
    let Some(Request::Held(Peer::Connector(number, make))) = out.pop() else { panic!("held make") };
    assert_eq!((number, &make), (DECLARER, &Released::Make { entry: ENTRY }));
    let Some(Request::Held(Peer::Connector(number, reply))) = out.pop() else { panic!("held act reply") };
    assert_eq!((number, &reply), (EMPTY, &Released::Answered { key: KEY, outcome: outcome.clone() }));
    assert!(out.is_empty());
}

fn close_core(env: &Env<Limits>) -> Core {
    let mut cfg = config(SEED);
    cfg.grants = Box::new([people::ActGrant { connector: DECLARER.0, may: Box::new([people::ActKind::Close]) }]);
    let mut core = crate::tests::core_with_config(cfg, &env.limits);
    crate::tests::make_task(&mut core, &env.limits, TASK);
    core
}

fn close_act(reply: Option<ReplyTo>, grace: Option<skein_lib::Duration>) -> ops::Act {
    ops::Act::one(
        ops::Actor::Deployment { connector: DECLARER, key: KEY, reply },
        requests::ApplicationScope::Project(PROJECT),
        ops::Op::Close { task: TASK, grace, reason: Box::from(b"close".as_slice()) },
    )
}

#[test]
fn a_connectors_close_answer_waits_for_the_commit_and_keeps_the_key() {
    let env = environment();
    let mut core = close_core(&env);
    let mut engine = Engine::from_core(close_core(&env));
    let old = crate::routing::step(
        &mut core,
        &env,
        CoreEvent::Application(application::In::Act {
            act: Box::new(close_act(Some(ReplyTo::new(OWNER)), None)),
            carrying: None,
            models: Box::new([]),
        }),
    );
    let mut expected = None;
    for request in &old {
        if let Output::Port(Request::Held(held)) = request
            && let Peer::Application(application::Out::Acted { outcome, .. }) = held
        {
            assert!(expected.replace(outcome.clone()).is_none(), "one act answer");
        }
    }
    let expected = expected.expect("today's act answer");
    if let people::Outcome::Again(_) | people::Outcome::Refused(_) = expected {
        panic!("act was refused: {expected:?}");
    }
    let input = Event::Connector(DECLARER, Up::Act { act: Box::new(close_act(None, None)), carried: None });
    assert_eq!(engine::class(&input), Class::New);
    let mut out = Queue::uncapped();
    engine::step(&mut engine, &env, input, &mut out);
    let mut journal = Journal::uncapped(8, 0);
    let mut decision = journal.decide();
    while let Some(output) = out.pop() {
        match output {
            Request::AskApplication(_) => unreachable!("this fixture does not judge party acts"),
            Request::Write(write) => decision.push_write(write),
            Request::Held(Peer::Connector(number, released)) => decision.push_held((number, released)),
            Request::Ask(..) | Request::AskDecided(..) | Request::Held(Peer::Store(_) | Peer::Party(_)) => {}
            Request::Now(_)
            | Request::Held(
                Peer::Account(_) | Peer::Application(_) | Peer::Resume(_) | Peer::Host(..) | Peer::Hosting(_),
            ) => {
                panic!("no start is driven")
            }
        }
    }
    journal.accept(decision);
    let commit = journal.commit().expect("closing the conversation writes");
    let mut released = Queue::uncapped();
    assert_eq!(journal.release(&mut released), JournalRelease::None);
    journal.committed(commit.number);
    assert_eq!(journal.release(&mut released), JournalRelease::Some);
    assert_eq!(released.pop(), Some((DECLARER, Released::Answered { key: KEY, outcome: expected })));
    assert!(released.is_empty());
}

#[test]
fn repeating_an_over_grace_close_writes_no_deployment_header() {
    use skein_lib::Duration;

    const SENDS: u32 = 2; // The first refusal and one resend under the same key.
    const CLOSE_POSITION: u32 = 0; // No delegates precede the conversation's cancel.
    let env = environment();
    let mut engine = Engine::from_core(close_core(&env));
    engine::seal(&mut engine, true, &mut Queue::uncapped());
    let over = env.limits.tasks.grace.saturating_add(Duration::from_nanos(1));
    let expected =
        people::Outcome::refused_at(Some(CLOSE_POSITION), people::Refusal::Limit { which: people::LimitKind::Grace });
    for _ in 0..SENDS {
        let mut out = Queue::uncapped();
        engine::step(
            &mut engine,
            &env,
            Event::Connector(DECLARER, Up::Act { act: Box::new(close_act(None, Some(over))), carried: None }),
            &mut out,
        );
        engine::seal(&mut engine, false, &mut out);
        let Some(Request::Held(Peer::Connector(DECLARER, Released::Answered { key: KEY, outcome }))) = out.pop() else {
            panic!("expected the keyed grace refusal: {out:?}");
        };
        assert_eq!(outcome, expected);
        assert!(out.is_empty(), "the refused close must not write: {out:?}");
    }
}

#[test]
fn settings_outputs_use_the_application_port_and_brief_asks_use_the_connector_port() {
    let (_, mut engine, env) = port_twins();
    let hash = BuildHasherDefault::<DefaultHasher>::default();
    let mut requests = Queue::uncapped();
    let mut expected = Queue::uncapped();
    for value in [
        application::Out::Workers(Box::new([])),
        application::Out::Providers(Box::new([])),
        application::Out::Catalogue { models: Box::new([]) },
    ] {
        expected.push(hash.hash_one(&value));
        requests.push(Output::Port(Request::Now(Peer::Application(value))));
    }
    let mut out = Queue::uncapped();
    engine::hosts::emit(&mut engine.core, &env, requests, &mut out);
    while let Some(expected) = expected.pop() {
        let Some(Request::Now(Peer::Application(value))) = out.pop() else {
            panic!("settings report takes the application port now")
        };
        assert_eq!(hash.hash_one(value), expected);
    }
    assert!(out.is_empty());

    for ask in [
        parts::Ask::Plan(Box::new(parts::Preparation {
            task: TASK,
            project: PROJECT,
            requester: tasks::Party::Person(PERSON),
            attempt: 1,
            executor: tasks::Executor::Agent { charter: 1 },
            workspace_policy: None,
            write_verdict: effects::Answer::Wait,
            spec: tasks::Spec {
                job: None,
                words: Box::new([]),
                parameters: Box::new([]),
                inputs: Box::new([]),
                asks: false,
            },
            saved: Box::new([]),
            root: TASK,
            documents: Box::new([]),
            core: Box::new([]),
            slots: 1,
            budget: 3,
        })),
        parts::Ask::Gather { task: TASK, section: OWNER, budget: 3, deadline: Time::from_nanos(10) },
        parts::Ask::Cut { task: TASK, section: OWNER, size: 2 },
        parts::Ask::Drop { task: TASK, part: OWNER },
        parts::Ask::Abandon { task: TASK },
    ] {
        let ask = contract::Ask::Parts(ask);
        let expected = hash.hash_one(&ask);
        let mut requests = Queue::uncapped();
        requests.push(Output::Port(Request::Ask(DECLARER, ask)));
        engine::hosts::emit(&mut engine.core, &env, requests, &mut out);
        let Some(Request::Ask(DECLARER, observed)) = out.pop() else { panic!("brief ask takes the connector port") };
        assert_eq!(hash.hash_one(observed), expected);
    }
    assert!(out.is_empty());
}

#[test]
fn terminal_notifications_only_reach_their_declarer() {
    let (_, mut engine, env) = port_twins();
    let token = engine.core.flights.internal(crate::routing::flight::Internal::Acknowledge);
    let mut tasks = Queue::uncapped();
    tasks.push(tasks::Request::Acknowledged {
        reply_to: ReplyTo::new(token),
        task: TASK,
        attempt: 1,
        accepted: tasks::Accepted::New,
        parked: false,
    });
    tasks.push(tasks::Request::ResolveUncertain { task: TASK, entry: ENTRY, again: true });
    let mut requests = Queue::uncapped();
    crate::routing::start_task_outputs(&mut engine.core, &env, tasks, &mut requests);
    let mut out = Queue::uncapped();
    let Some(Output::Host(HostWork::TaskTerminalAcknowledged { task: TASK, attempt: 1 })) = requests.iter().next()
    else {
        panic!("terminal acknowledgement for the fenced attempt")
    };
    engine::hosts::emit(&mut engine.core, &env, requests, &mut out);
    let Some(Request::Held(Peer::Resume(_))) = out.pop() else { panic!("held terminal continuation") };
    let Some(Request::Ask(DECLARER, contract::Ask::Resources(resources::Ask::Lost { task: TASK, attempt: 1, .. }))) =
        out.pop()
    else {
        panic!("loss belongs to resource declarers")
    };
    let Some(Request::Ask(DECLARER, contract::Ask::Effects(effects::Ask::Resolve { entry: ENTRY, again: true }))) =
        out.pop()
    else {
        panic!("resolution belongs to effect declarers")
    };
    assert!(out.is_empty(), "the empty declaration received no asks");
}

#[test]
fn a_lost_attempt_names_only_each_declarers_own_writes() {
    const ATTEMPT: u64 = 1;
    let env = environment();
    let mut declarations = declarations();
    let taken = resources::Taken::Waits;
    for declaration in &mut declarations {
        declaration.resources =
            Box::new([resources::ResourceKind { kind: 1, hold: resources::Rule::Exclusive { taken } }]);
    }
    let mut engine = Engine::new(config(SEED), &declarations, &env.limits).expect("two resource declarers");
    let core = &mut engine.core;
    fixtures::open_core(core, &env);
    let names = [DECLARER, EMPTY]
        .map(|Connector(connector)| tasks::Name { connector, path: Box::new([Box::from(b"held".as_slice())]) });
    for name in &names {
        crate::tests::send_task(
            core,
            &env.limits,
            tasks::Event::Resource { name: name.clone(), hold: tasks::HoldKind::Exclusive { taken } },
        );
    }
    let reply = || ReplyTo::new(OWNER);
    let funder = open_period(core, &env, PROJECT);
    let mut run = crate::tests::new_row(core, TASK, funder, None);
    run.holdings = names.clone().map(|resource| tasks::Holding::Write { resource, kind: 1, idle_bound: None }).into();
    fixtures::make_batch(core, &env.limits, tasks::Party::Person(1), Box::new([run]));
    crate::tests::send_task(core, &env.limits, tasks::Event::Prepare { reply_to: reply(), task: TASK });
    crate::tests::send_task(
        core,
        &env.limits,
        tasks::Event::Claim {
            sources: None,
            reply_to: reply(),
            fresh: None,
            session_end: None,
            offered: tasks::Reasons::ALL,
            reasons: tasks::Reasons::FIRST,
            task: TASK,
            attempt: ATTEMPT,
            account: None,
            resumed: false,
            budget: 10,
            writes: names.clone().into(),
        },
    );
    crate::tests::send_task(core, &env.limits, tasks::Event::Started { task: TASK, attempt: ATTEMPT });
    for name in &names {
        assert!(core.tasks.writer(name).is_some(), "the run took the write slot for {name:?}");
    }

    let mut out = Queue::uncapped();
    crate::tests::step_core_for_test(
        &mut engine,
        &env,
        CoreEvent::Tasks(tasks::Event::Activation {
            reply_to: reply(),
            reads_project: false,
            task: TASK,
            attempt: ATTEMPT,
            end: tasks::End::Failed(tasks::Class::Lost),
            cause: tasks::Cause::Unpriced,
            saved: None,
            stopped: tasks::RunStop::empty(),
        }),
        &mut out,
    );
    let mut losses = List::with_capacity(2);
    while let Some(output) = out.pop() {
        if let Request::Ask(
            connector,
            contract::Ask::Resources(resources::Ask::Lost { task: TASK, attempt: ATTEMPT, resources }),
        ) = output
        {
            losses.push((connector, resources)).expect("one loss per declarer");
        }
    }
    let [first, second] = names;
    assert_eq!(
        losses.as_slice(),
        [(DECLARER, Box::<[tasks::Name]>::from([first])), (EMPTY, Box::<[tasks::Name]>::from([second]))]
    );
    drop(crate::finish_decision(&mut engine.core, &env));
}

fn engine_with_subscribing_run() -> (Engine, Env<Limits>) {
    let (mut engine, env) = engine_with_effect_grant(PROJECT, &[]);
    let core = &mut engine.core;
    crate::tests::make_task(core, &env.limits, TASK);
    let proof = crate::RunProof::claimed(TASK, CALL.attempt, TASK, None, jig_domain_fleet::HostKind::Worker);
    core.runs.seed_proof(TASK, proof);
    let _previous_message = crate::fresh(&mut core.counters, crate::Family::Message).expect("one prior message");
    (engine, env)
}

#[test]
fn the_core_settles_subscriptions_after_any_connector_notification() {
    const UNSUBSCRIBE: crate::CallKey = crate::CallKey { position: 1, ..CALL };
    let subscribe = |kind| CoreEvent::run_act(CALL, ReplyTo::new(OWNER), 1, ops::Op::Subscribe { kind }, None);
    for (call, subscribed, unsubscribed) in [
        (
            CoreEvent::Hosting(engine::host::Hosting::Subscribe {
                to: ReplyTo::new(OWNER),
                key: CALL,
                connector: DECLARER.0,
                topic: TOPIC,
                resources: Box::new([effect()]),
            }),
            Some(topics::Ask::Subscribed { request: OWNER, key: CALL, subscription: SUBSCRIPTION, topic: TOPIC }),
            Some(topics::Ask::Unsubscribed {
                request: OWNER,
                key: UNSUBSCRIBE,
                subscription: SUBSCRIPTION,
                topic: TOPIC,
            }),
        ),
        (subscribe(tasks::SubscriptionKind::Timer { at: fixtures::TASK_ALARM_AT, period: None }), None, None),
    ] {
        let (mut engine, env) = engine_with_subscribing_run();
        let unsubscribe = CoreEvent::run_act(
            UNSUBSCRIBE,
            ReplyTo::new(OWNER),
            1,
            ops::Op::Unsubscribe { subscription: SUBSCRIPTION },
            None,
        );
        for (call, key, ask, part) in [
            (call, CALL, subscribed, crate::CallPart::Subscribed { subscription: SUBSCRIPTION }),
            (unsubscribe, UNSUBSCRIBE, unsubscribed, crate::CallPart::Unsubscribed),
        ] {
            let mut out = Queue::uncapped();
            crate::tests::step_core_for_test(&mut engine, &env, call, &mut out);
            assert_subscription_answer(&out, key, ask, &part);
            assert!(!test_access::core(&engine).calls.call_pending(key));
            drop(crate::finish_decision(&mut engine.core, &env));
        }
    }
}

#[test]
fn an_accepted_named_subscribe_notifies_only_for_a_topic() {
    use crate::routing::{Work, run::calls};
    const WATCHED_TASK: u64 = 2;
    for (kind, ask) in [
        (
            tasks::SubscriptionKind::Topic { connector: DECLARER.0, topic: TOPIC },
            Some(topics::Ask::Subscribed { request: OWNER, key: CALL, subscription: SUBSCRIPTION, topic: TOPIC }),
        ),
        (tasks::SubscriptionKind::Task { target: WATCHED_TASK, held: true, result: false }, None),
    ] {
        let (mut engine, env) = engine_with_subscribing_run();
        let core = &mut engine.core;
        let mut work = Queue::uncapped();
        let event = core.run_act(CALL, ReplyTo::new(OWNER), ops::Op::Subscribe { kind }, None).expect("run task");
        let engine::host::Hosting::Act { act, carrying, models } = event else { panic!("run act") };
        let requests = calls::act(core, &env, &mut work, *act, carrying, &models, false);
        let Some(Work::Tasks(tasks::Event::Subscribe { reply_to, .. })) = work.pop() else {
            panic!("a task subscription was routed: {requests:?}");
        };
        let mut out = Queue::uncapped();
        engine::hosts::emit(core, &env, requests, &mut out);
        // Script acceptance at the task boundary; the child reserves topic admission for SubscribeTopic.
        append_task_answer(core, &env, tasks::Request::Done { reply_to }, &mut out);
        assert_subscription_answer(&out, CALL, ask, &crate::CallPart::Subscribed { subscription: SUBSCRIPTION });
    }
}

fn assert_subscription_answer(
    out: &Queue<Request>,
    key: crate::CallKey,
    ask: Option<topics::Ask>,
    part: &crate::CallPart,
) {
    use crate::{CoreRecord, Record, Write};
    let mut outputs = Queue::uncapped();
    for output in out {
        if let Request::Ask(_, contract::Ask::Topics(_))
        | Request::Write(Write::Save(Record::Core(CoreRecord::Call(_)))) = output
        {
            outputs.push(output);
            continue;
        }
        if let Request::Held(Peer::Hosting(Assemble::Answer { .. })) = output {
            outputs.push(output);
        }
    }
    if let Some(ask) = ask {
        let Some(Request::Ask(connector, contract::Ask::Topics(notification))) = outputs.pop() else {
            panic!("topic notification precedes decision: {out:?}");
        };
        assert_eq!((*connector, notification), (DECLARER, &ask));
    }
    let Some(Request::Write(Write::Save(Record::Core(CoreRecord::Call(row))))) = outputs.pop() else {
        panic!("{part:?} is recorded without further input: {out:?}");
    };
    assert_eq!((row.key, &row.part, &row.settled), (key, part, &None));
    let Some(Request::Held(Peer::Hosting(Assemble::Answer { to, key: answered, part: answer, .. }))) = outputs.pop()
    else {
        panic!("held {part:?}: {out:?}")
    };
    assert_eq!((to, *answered, answer), (&ReplyTo::new(OWNER), key, part));
    assert!(outputs.pop().is_none(), "one answer and no other notification");
}

fn append_task_answer(core: &mut Core, env: &Env<Limits>, answer: tasks::Request, out: &mut Queue<Request>) {
    let mut child = Queue::uncapped();
    child.push(answer);
    let mut requests = Queue::uncapped();
    crate::routing::start_task_outputs(core, env, child, &mut requests);
    engine::hosts::emit(core, env, requests, out);
}

#[test]
fn a_connector_numbers_topics_before_installing_them() {
    const TASK_REQUEST: Token = Token::new(72);
    const CALL_REQUEST: Token = Token::new(73);
    const CALL_SUBSCRIPTION: u64 = SUBSCRIPTION + 1;
    let (mut engine, env) = engine_with_subscribing_run();
    let mut out = Queue::uncapped();
    let input = Event::Connector(EMPTY, Up::Topics(topics::Up::NumberTopic { request: TASK_REQUEST, task: TASK }));
    assert_eq!(engine::class(&input), Class::Taken);
    engine::step(&mut engine, &env, input, &mut out);
    let Some(Request::Ask(connector, contract::Ask::Topics(ask))) = out.pop() else {
        panic!("expected the task topic's numbering notification");
    };
    assert_eq!(connector, EMPTY);
    assert_eq!(
        ask,
        topics::Ask::TopicNumbered {
            request: TASK_REQUEST,
            task: TASK,
            subscription: SUBSCRIPTION,
            topic: SUBSCRIPTION
        }
    );
    assert!(out.is_empty(), "numbering appends just its notification");

    let input = Event::Connector(
        DECLARER,
        Up::Topics(topics::Up::NumberCall { request: CALL_REQUEST, reply: ReplyTo::new(OWNER), key: CALL }),
    );
    assert_eq!(engine::class(&input), Class::Taken);
    engine::step(&mut engine, &env, input, &mut out);
    let Some(Request::Ask(connector, contract::Ask::Topics(ask))) = out.pop() else {
        panic!("expected the call topic's numbering notification");
    };
    assert_eq!(connector, DECLARER);
    assert_eq!(
        ask,
        topics::Ask::CallNumbered {
            request: CALL_REQUEST,
            key: CALL,
            reply: OWNER,
            subscription: CALL_SUBSCRIPTION,
            topic: CALL_SUBSCRIPTION,
        }
    );
    assert!(out.is_empty(), "numbering appends just its notification");
    assert!(test_access::core(&engine).tasks.task(TASK).unwrap().subscriptions.is_empty());

    let input = Event::Connector(
        DECLARER,
        Up::Topics(topics::Up::ReserveCall {
            request: CALL_REQUEST,
            reply: ReplyTo::new(OWNER),
            key: CALL,
            subscription: CALL_SUBSCRIPTION,
            topic: CALL_SUBSCRIPTION,
        }),
    );
    assert_eq!(engine::class(&input), Class::Taken);
    engine::step(&mut engine, &env, input, &mut out);
    let Some(Request::Ask(DECLARER, contract::Ask::Topics(topics::Ask::CallReserved { request: CALL_REQUEST, reply }))) =
        out.pop()
    else {
        panic!("expected the call's task-hub reply");
    };
    assert!(out.is_empty(), "reservation appends just its notification");
    let subscription = topics::Subscription {
        number: CALL_SUBSCRIPTION,
        kind: ops::SubscriptionKind::Topic { connector: DECLARER.0, topic: CALL_SUBSCRIPTION },
    };
    let input = Event::Connector(
        DECLARER,
        Up::Topics(topics::Up::Subscribe { reply: ReplyTo::new(reply), task: TASK, subscription }),
    );
    engine::step(&mut engine, &env, input, &mut out);
    assert_eq!(test_access::core(&engine).tasks.task(TASK).unwrap().subscriptions.as_ref(), [subscription]);
    assert_subscription_answer(
        &out,
        CALL,
        Some(topics::Ask::Subscribed {
            request: OWNER,
            key: CALL,
            subscription: CALL_SUBSCRIPTION,
            topic: CALL_SUBSCRIPTION,
        }),
        &crate::CallPart::Subscribed { subscription: CALL_SUBSCRIPTION },
    );
}

#[test]
fn a_topic_notifies_only_its_connector() {
    for (remove, accepted) in [(false, true), (true, true), (false, false), (true, false)] {
        let (_, mut engine, env) = port_twins();
        let core = &mut engine.core;
        assert!(core.calls.reserve_call(CALL, crate::CallHolder::Routed));
        let route = if remove {
            crate::RoutedCall::Unsubscribe {
                key: CALL,
                subscription: SUBSCRIPTION,
                topic: Some((EMPTY.0, TOPIC)),
                timer: false,
            }
        } else {
            crate::RoutedCall::Subscribe { key: CALL, subscription: SUBSCRIPTION, topic: Some((EMPTY.0, TOPIC)) }
        };
        let reply_to = ReplyTo::new(core.flights.fly_call(OWNER, route));
        let answer = if accepted {
            tasks::Request::Done { reply_to }
        } else {
            tasks::Request::Refused { reply_to, problem: tasks::Problem::new(Some(TASK), tasks::Refusal::Subscription) }
        };
        let mut out = Queue::uncapped();
        append_task_answer(core, &env, answer, &mut out);
        let mut found = 0_u32;
        while let Some(output) = out.pop() {
            if let Request::Ask(number, contract::Ask::Topics(ask)) = output {
                assert_eq!(number, EMPTY, "ownership comes from the topic, not capability declarations");
                match ask {
                    topics::Ask::Subscribed { request: OWNER, key: CALL, subscription: SUBSCRIPTION, topic: TOPIC } => {
                        assert!(accepted && !remove);
                    }
                    topics::Ask::Unsubscribed {
                        request: OWNER,
                        key: CALL,
                        subscription: SUBSCRIPTION,
                        topic: TOPIC,
                    } => {
                        assert!(accepted && remove);
                    }
                    topics::Ask::Refused { request: OWNER } => assert!(!accepted),
                    other @ (topics::Ask::Subscribed { .. }
                    | topics::Ask::Unsubscribed { .. }
                    | topics::Ask::Refused { .. }
                    | topics::Ask::Ended { .. }
                    | topics::Ask::Holding { .. }
                    | topics::Ask::TopicNumbered { .. }
                    | topics::Ask::CallNumbered { .. }
                    | topics::Ask::CallReserved { .. }) => panic!("wrong topic ask: {other:?}"),
                }
                found += 1;
            }
        }
        assert_eq!(found, 1);
    }
}
