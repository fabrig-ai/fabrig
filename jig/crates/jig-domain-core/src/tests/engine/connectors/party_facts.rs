//! People and effects facts are taken in the decision that hands them off.
mod caller;

use super::*;
use crate::{CallKey, CoreEvent, Family, Record, RunProof, fresh};
use jig_domain_contract::settings::{Member, PartyKind, Roster, Task};
use requests::{ApplicationScope, ProjectRole};

const LOCAL_PROJECT: u32 = 3;
const LOCAL_NAME: &str = "Local project";
const OTHER_PROJECT: u32 = 5;
const UNKNOWN_PROJECT: u32 = 6;
const PROJECT_OWNER: u64 = 2;
const MEMBER: u64 = 4;
const OWNER_SESSION: u64 = 9;
const MEMBER_SESSION: u64 = 10;
const FRESH_CALL: CallKey = CallKey { task: TASK, attempt: 3, completion: 7, position: 11 };
const JUDGE: effects::Judge = effects::Judge { connector: 1, requirement: 1, parameters: 0 };

fn sign_in(core: &mut Core, env: &Env<Limits>, person: u64, session: u64, provider: u16) -> people::IdentityKey {
    let key = people::IdentityKey { provider, subject: person.to_be_bytes().into() };
    drop(crate::tests::step(
        core,
        env,
        CoreEvent::People(people::Event::SignedIn {
            until: None,
            reply_to: ReplyTo::new(OWNER),
            sign_in: session,
            person,
            identity: people::Identity { key: key.clone(), login: b"member".as_slice().into(), name: Box::new([]) },
            kind: people::Kind::Person,
            held: None,
        }),
    ));
    key
}

fn roster_members(core: &mut Core, env: &Env<Limits>) -> [Member; 2] {
    let owner = sign_in(core, env, PROJECT_OWNER, OWNER_SESSION, 1);
    let member = sign_in(core, env, MEMBER, MEMBER_SESSION, 1);
    [
        Member { number: PROJECT_OWNER, kind: PartyKind::Person, role: people::Role::Owner, identity: owner },
        Member { number: MEMBER, kind: PartyKind::Person, role: people::Role::Member, identity: member },
    ]
}

fn save_roles(core: &mut Core, env: &Env<Limits>, project: u32, holdings: &[people::Holding]) -> Queue<Output> {
    let out =
        crate::tests::step(core, env, CoreEvent::People(people::Event::Roles { project, holdings: holdings.into() }));
    for row in &out {
        if let Output::Port(Request::Write(Write::Save(Record::People(people::Stored::Roles {
            project: actual, ..
        })))) = row
            && *actual == project
        {
            return out;
        }
    }
    panic!("roles saved: {out:?}");
}

fn save_local(engine: &mut Engine, env: &Env<Limits>, members: &[Member]) {
    let mut holdings = List::with_capacity(u32::try_from(members.len()).unwrap());
    for member in members {
        holdings.push(people::Holding { person: member.number, role: member.role }).unwrap();
    }
    drop(save_roles(&mut engine.core, env, LOCAL_PROJECT, holdings.as_slice()));
}

fn application_facts(
    core: &mut Core,
    env: &Env<Limits>,
    scope: ApplicationScope,
    session: u64,
    key: u8,
) -> requests::PartyFacts {
    let mut out = crate::tests::step(
        core,
        env,
        CoreEvent::Act {
            act: Box::new(ops::Act::one(
                ops::Actor::Party { reply: ReplyTo::new(OWNER), sign_in: session, key: [key; 16] },
                scope,
                ops::Op::Application { connector: DECLARER.0, digest: [3; 32] },
            )),
            carrying: Some(crate::Carrying::Application { owner: OWNER, carried: None, named_tasks: Box::new([]) }),
            models: Box::new([]),
        },
    );
    while let Some(row) = out.pop() {
        if let Output::Port(Request::Ask(
            DECLARER,
            contract::Ask::Requests(requests::Ask::Decide { facts, scope: received, person, request, token, .. }),
        )) = row
        {
            assert_eq!(received, scope);
            assert_eq!(person, if session == OWNER_SESSION { PROJECT_OWNER } else { MEMBER });
            drop(crate::tests::connector_step(
                core,
                env,
                DECLARER.0,
                Up::Requests(requests::Up::Decided { request, outcome: Ok(token) }),
            ));
            return facts;
        }
    }
    panic!("connector decides the party request");
}

#[test]
fn a_party_request_carries_roles_outside_its_scope_and_the_scoped_offer() {
    let mut env = environment();
    env.limits.authority.projects = 3;
    env.limits.people.projects = 4;
    env.limits.people.people = 3; // The deployment owner and two project members.
    env.limits.tasks.tree_tasks = 1;
    let mut cfg = config(SEED);
    let seed = cfg.seed_projects[0].clone();
    cfg.seed_projects = Box::new([
        seed.clone(),
        crate::SeedProject { number: LOCAL_PROJECT, name: LOCAL_NAME.into(), policy: seed.policy.clone() },
        crate::SeedProject { number: OTHER_PROJECT, name: "Other project".into(), policy: seed.policy },
    ]);
    let mut core = Core::new(cfg, &declarations(), &env.limits).unwrap();
    fixtures::open_core(&mut core, &env);
    roster_members(&mut core, &env);
    drop(save_roles(
        &mut core,
        &env,
        LOCAL_PROJECT,
        &[people::Holding { person: PROJECT_OWNER, role: people::Role::Owner }],
    ));
    drop(save_roles(
        &mut core,
        &env,
        OTHER_PROJECT,
        &[
            people::Holding { person: MEMBER, role: people::Role::Owner },
            people::Holding { person: PROJECT_OWNER, role: people::Role::Member },
        ],
    ));
    let own = application_facts(&mut core, &env, ApplicationScope::Own, OWNER_SESSION, 1);
    let scoped = application_facts(&mut core, &env, ApplicationScope::Project(LOCAL_PROJECT), OWNER_SESSION, 2);
    let expected = [
        ProjectRole { project: LOCAL_PROJECT, role: people::Role::Owner },
        ProjectRole { project: OTHER_PROJECT, role: people::Role::Member },
    ];
    assert_eq!(own.project_roles.as_ref(), expected);
    assert!(own.creating_offer.is_none());
    assert_eq!(scoped.project_roles.as_ref(), expected);
    let offer = scoped.creating_offer.unwrap().unwrap();
    assert_eq!(offer.delegation.tasks, 1, "the offer applies the configured tree task limit");
    assert_eq!(offer, core.creating_offer(LOCAL_PROJECT, PROJECT_OWNER, env.limits.tasks.tree_tasks).unwrap());
}

#[test]
fn a_party_without_a_project_role_has_no_creating_offer() {
    let (mut engine, env) = engine_with_effect_grant(LOCAL_PROJECT, &[]);
    sign_in(&mut engine.core, &env, MEMBER, MEMBER_SESSION, 1);
    // An outsider cannot reach Decide; take the same snapshot its builder would take.
    let facts = crate::routing::application_routes::party_facts(
        &engine.core,
        MEMBER,
        ApplicationScope::Project(LOCAL_PROJECT),
        env.limits.tasks.tree_tasks,
    );
    assert_eq!(*facts.creating_offer.expect("scoped offer or refusal"), Err(people::Refusal::Role { held: None }));
}

fn with_roster() -> (Engine, Env<Limits>, [Member; 2]) {
    let requirement = authority::Requirement {
        connector: DECLARER.0,
        kind: EFFECT_KIND,
        pattern: authority::Pattern { segments: Box::new([]), last: authority::Last::Exact(WATCHED.into()) },
        judge: JUDGE,
        guard: authority::Guard::Observed { freshness: skein_lib::Duration::from_secs(1) },
        must_be_guarded: false,
    };
    let (mut engine, env) = engine_with_effect_grant(LOCAL_PROJECT, &[requirement]);
    let members = roster_members(&mut engine.core, &env);
    save_local(&mut engine, &env, &members);
    (engine, env, members)
}

fn ask_roster(engine: &mut Engine, env: &Env<Limits>, project: u32) -> Option<effects::ProjectRoster> {
    let mut out = Queue::uncapped();
    engine::step(
        engine,
        env,
        Event::Connector(DECLARER, Up::Effects(effects::Up::ProjectRoster { request: OWNER, project })),
        &mut out,
    );
    let Some(Request::Ask(DECLARER, contract::Ask::Effects(effects::Ask::ProjectRoster { request: OWNER, facts }))) =
        out.pop()
    else {
        panic!("a roster is returned to the caller in this step: {out:?}");
    };
    assert!(out.is_empty(), "the consultation has no other outputs");
    facts
}

#[test]
fn the_roster_exchange_answers_in_the_step_with_current_members() {
    let (mut engine, env, members) = with_roster();
    assert_eq!(
        ask_roster(&mut engine, &env, LOCAL_PROJECT).unwrap().roster,
        Roster { scope: LOCAL_PROJECT, members: members.clone().into() }
    );
    save_local(&mut engine, &env, &members[..1]);
    assert_eq!(
        ask_roster(&mut engine, &env, LOCAL_PROJECT).unwrap().roster,
        Roster { scope: LOCAL_PROJECT, members: members[..1].into() }
    );
}

#[test]
fn the_roster_exchange_has_no_facts_for_unknown_projects() {
    let (mut engine, env, _) = with_roster();
    assert!(ask_roster(&mut engine, &env, UNKNOWN_PROJECT).is_none());
}

const STANDING_CHARTER: u32 = 7;
const STANDING: u32 = 3;
const STANDING_EXECUTOR: tasks::Executor = tasks::Executor::Agent { charter: STANDING_CHARTER };
const EARLIEST: u64 = 2;
const LATEST: u64 = 3;
const IN_OTHER_PROJECT: u64 = 4;
const ALREADY_ENDED: u64 = 5;

fn task_facts_engine() -> (Engine, Env<Limits>) {
    const PROJECTS: u32 = 2; // The default project and the local one.
    const TASKS: u32 = 4; // Two standing, one elsewhere, and one to end.
    let mut env = environment();
    env.limits.authority.projects = PROJECTS;
    env.limits.people.projects = PROJECTS + 1; // Plus the deployment's roster.
    env.limits.people.people = 2; // The deployment owner and the local project's owner.
    env.limits.tasks.tasks = TASKS;
    env.limits.tasks.project_tasks = TASKS;
    env.limits.tasks.charters = 2;
    let mut config = config(SEED);
    let seed = &config.seed_projects[0];
    config.seed_projects = Box::new([
        seed.clone(),
        crate::SeedProject { number: LOCAL_PROJECT, name: LOCAL_NAME.into(), policy: seed.policy.clone() },
    ]);
    let charter = &config.defaults.charters[0];
    let mut standing = charter.clone();
    standing.number = STANDING_CHARTER;
    config.defaults.charters = Box::new([charter.clone(), standing]);
    let declarations = crate::tests::empty_declarations(&config);
    let mut engine = Engine::new(config, &declarations, &env.limits).unwrap();
    fixtures::open_core(&mut engine.core, &env);
    let identity = sign_in(&mut engine.core, &env, PROJECT_OWNER, OWNER_SESSION, 1);
    save_local(
        &mut engine,
        &env,
        &[Member { number: PROJECT_OWNER, kind: PartyKind::Person, role: people::Role::Owner, identity }],
    );
    (engine, env)
}

fn make_standing(core: &mut Core, env: &Env<Limits>, project: u32, funder: tasks::Funder, number: u64) {
    let mut row = crate::tests::new_row(core, number, funder, None);
    row.project = project;
    row.label = STANDING;
    row.executor = STANDING_EXECUTOR;
    fixtures::make_batch(core, &env.limits, tasks::Party::Deployment { project }, Box::new([row]));
}

fn end_standing(core: &mut Core, env: &Env<Limits>, task: u64) {
    let cancel = tasks::Cancel { task, reason: Box::new([]), grace: None, message: None };
    for event in [
        tasks::Event::Cancel {
            reply_to: ReplyTo::new(OWNER),
            by: tasks::Party::Deployment { project: LOCAL_PROJECT },
            operation: cancel,
        },
        tasks::Event::EffectsSettled { task },
        tasks::Event::Settled { task },
    ] {
        crate::tests::send_task(core, &env.limits, event);
    }
}

#[test]
fn the_roster_exchange_carries_only_current_live_project_tasks() {
    let (mut engine, env) = task_facts_engine();
    let funder = open_period(&mut engine.core, &env, LOCAL_PROJECT);
    for number in [LATEST, EARLIEST, ALREADY_ENDED] {
        make_standing(&mut engine.core, &env, LOCAL_PROJECT, funder, number);
    }
    let elsewhere = open_period(&mut engine.core, &env, PROJECT);
    make_standing(&mut engine.core, &env, PROJECT, elsewhere, IN_OTHER_PROJECT);
    end_standing(&mut engine.core, &env, ALREADY_ENDED);
    crate::tests::send_task(
        &mut engine.core,
        &env.limits,
        tasks::Event::Hold { task: LATEST, why: tasks::Hold::Budget },
    );
    let earliest = Task {
        number: EARLIEST,
        project: LOCAL_PROJECT,
        label: STANDING,
        executor: STANDING_EXECUTOR,
        phase: tasks::Phase::Active(tasks::Active::Due),
    };
    let latest = Task {
        number: LATEST,
        phase: tasks::Phase::Held {
            was: tasks::Was::Active(tasks::Active::Due),
            why: tasks::Hold::Budget,
            source: None,
        },
        ..earliest.clone()
    };
    let first = ask_roster(&mut engine, &env, LOCAL_PROJECT).unwrap();
    assert_eq!(first.tasks.as_ref(), &[earliest, latest.clone()]);
    end_standing(&mut engine.core, &env, EARLIEST);
    let next = ask_roster(&mut engine, &env, LOCAL_PROJECT).unwrap();
    assert_eq!(next.tasks.as_ref(), &[latest]);
}

fn start_effect(engine: &mut Engine, env: &Env<Limits>, origin: effects::EffectOrigin) -> (Token, Queue<Request>) {
    let owner = engine.core.effect_owner();
    let mut out = Queue::uncapped();
    engine::step(engine, env, Event::Connector(DECLARER, Up::Effects(effects::Up::Start { owner, origin })), &mut out);
    let Some(Request::Ask(DECLARER, contract::Ask::Effects(effects::Ask::Describe { owner: got }))) = out.pop() else {
        panic!("started effect: {out:?}");
    };
    assert_eq!(got, owner);
    assert!(out.is_empty());
    let description = Box::new(effects::EffectDescription { connector: DECLARER.0, purpose: ENTRY, effect: effect() });
    engine::step(
        engine,
        env,
        Event::Connector(DECLARER, Up::Effects(effects::Up::Described { owner, description })),
        &mut out,
    );
    (owner, out)
}

#[test]
fn effect_judgement_and_disposition_carry_the_current_project_roster() {
    let (mut engine, env, members) = with_roster();
    let funder = open_period(&mut engine.core, &env, LOCAL_PROJECT);
    let mut goal = crate::tests::new_row(&engine.core, TASK, funder, Some(1));
    goal.project = LOCAL_PROJECT;
    fixtures::make_batch(&mut engine.core, &env.limits, tasks::Party::Person(PROJECT_OWNER), Box::new([goal]));
    for (expected, verdict) in [(members.as_slice(), effects::Verdict::Wait), (&members[..1], effects::Verdict::Met)] {
        let (owner, mut out) =
            start_effect(&mut engine, &env, effects::EffectOrigin::Projection { goal: TASK, entry: None });
        let Some(Request::Ask(
            DECLARER,
            contract::Ask::Effects(effects::Ask::Judge { roster, judge: JUDGE, state, .. }),
        )) = out.pop()
        else {
            panic!("effect asks its judge: {out:?}");
        };
        assert_eq!(roster, Roster { scope: LOCAL_PROJECT, members: expected.into() });
        engine::step(
            &mut engine,
            &env,
            Event::Connector(
                DECLARER,
                Up::Effects(effects::Up::Verdict { owner, judge: JUDGE, verdict, at: env.wall, guarded: false, state }),
            ),
            &mut out,
        );
        let mut answered = None;
        for row in &out {
            if let Request::Ask(DECLARER, contract::Ask::Effects(effects::Ask::Drop { roster, .. })) = row
                && verdict == effects::Verdict::Wait
            {
                assert!(answered.replace(roster).is_none());
            }
            if let Request::Ask(DECLARER, contract::Ask::Effects(effects::Ask::Keep { roster, .. })) = row
                && verdict == effects::Verdict::Met
            {
                assert!(answered.replace(roster).is_none());
            }
        }
        assert_eq!(answered, Some(&Some(roster)));
        drop(crate::finish_decision(&mut engine.core, &env));
        save_local(&mut engine, &env, &members[..1]);
    }
}

#[test]
fn accepting_an_effect_describes_it_with_the_proposing_call_key() {
    let (mut engine, env) = engine_with_effect_grant(PROJECT, &[]);
    let owner_key = engine.core.people.identity(PERSON).unwrap().key.clone();
    drop(crate::tests::step(
        &mut engine.core,
        &env,
        CoreEvent::People(people::Event::SignedIn {
            until: None,
            reply_to: ReplyTo::new(OWNER),
            sign_in: OWNER_SESSION,
            person: PERSON,
            identity: people::Identity { key: owner_key, login: b"owner".as_slice().into(), name: Box::new([]) },
            kind: people::Kind::Person,
            held: None,
        }),
    ));
    let core = &mut engine.core;
    let funder = open_period(core, &env, PROJECT);
    let task = fresh(&mut core.counters, Family::Task).unwrap();
    assert_eq!(task, TASK);
    let row = crate::tests::new_row(core, task, funder, None);
    fixtures::make_batch(core, &env.limits, tasks::Party::Person(PERSON), Box::new([row]));
    let mut row = core.tasks.task(task).unwrap().clone();
    row.attempt = FRESH_CALL.attempt;
    row.phase = tasks::Phase::Active(tasks::Active::Running { attempt: FRESH_CALL.attempt });
    fixtures::restore(core, &env.limits, Box::new([row]));
    core.proofs
        .insert(task, RunProof::claimed(task, FRESH_CALL.attempt, 1, None, jig_domain_fleet::HostKind::Worker))
        .unwrap();
    let (_, out) = start_effect(
        &mut engine,
        &env,
        effects::EffectOrigin::Propose {
            to: ReplyTo::new(OWNER),
            key: FRESH_CALL,
            reason: b"Please decide".as_slice().into(),
            as_holder: false,
        },
    );
    let mut proposal = None;
    for row in &out {
        if let Request::Ask(DECLARER, contract::Ask::Effects(effects::Ask::KeepProposal { proposal: kept, .. })) = row {
            assert!(proposal.replace(*kept).is_none());
        }
    }
    let Some(proposal) = proposal else { panic!("run proposed the effect: {out:?}") };
    drop(crate::finish_decision(&mut engine.core, &env));
    let mut out = Queue::uncapped();
    engine::step(
        &mut engine,
        &env,
        Event::Party(engine::party::In::Act {
            act: Box::new(ops::Act::one(
                ops::Actor::Party { reply: ReplyTo::new(OWNER), sign_in: OWNER_SESSION, key: [1; 16] },
                ApplicationScope::Project(PROJECT),
                ops::Op::DecideProposal {
                    proposer: people::Proposer::Task(task),
                    proposal,
                    decision: people::ProposalDecision::Accept,
                    running: None,
                },
            )),
            carrying: None,
            models: Box::new([]),
        }),
        &mut out,
    );
    let mut described = None;
    for row in &out {
        if let Request::Ask(DECLARER, contract::Ask::Effects(effects::Ask::DescribeProposal { proposal, call, .. })) =
            row
        {
            assert!(described.replace((*proposal, *call)).is_none());
        }
    }
    assert_eq!(described, Some((proposal, Some(FRESH_CALL))), "describe the original proposing call: {out:?}");
}

fn told_owners(out: &Queue<Output>) -> Box<[Option<u64>]> {
    let mut owners = List::uncapped();
    for row in out {
        if let Output::Port(Request::Now(Peer::Application(application::Out::SoleOwner { person }))) = row {
            owners.push(*person).expect("uncapped owner reports");
        }
    }
    owners.into_boxed()
}

#[test]
fn startup_and_changed_deployment_rosters_tell_the_sole_owner() {
    let env = environment();
    let mut core = Core::new(config(SEED), &declarations(), &env.limits).unwrap();
    let startup = crate::tests::finish_start(&mut core, &env);
    assert_eq!(&*told_owners(&startup), &[Some(PERSON)]);
    let mut told = false;
    let mut catching_up = false;
    for row in &startup {
        if let Output::Port(Request::Now(Peer::Application(application::Out::SoleOwner { .. }))) = row {
            told = true;
        }
        if let Output::Port(Request::Ask(_, contract::Ask::Lifecycle(lifecycle::Ask::CatchUp))) = row {
            assert!(told, "the sole owner is told before any catch-up");
            catching_up = true;
        }
    }
    assert!(catching_up, "connectors caught up");
    sign_in(&mut core, &env, PROJECT_OWNER, OWNER_SESSION, 1);
    let old = people::Holding { person: PERSON, role: people::Role::Owner };
    let new = people::Holding { person: PROJECT_OWNER, role: people::Role::Owner };
    for (roles, expected) in [([old, new].as_slice(), &[None][..]), (&[new], &[Some(PROJECT_OWNER)]), (&[new], &[])] {
        let out = save_roles(&mut core, &env, people::DEPLOYMENT, roles);
        assert_eq!(&*told_owners(&out), expected);
    }
}
