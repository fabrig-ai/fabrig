use core::engine::{self, Engine, Peer, store::Write};
use jig_core_world::fixtures::{CONNECTOR, PARTY as OWNER, PROJECT, live_row};
use jig_core_world::stories::delegates::delegate_pair;
use jig_core_world::world::Cut;
use jig_core_world::world::Setup;
use jig_core_world::world::World;
use jig_domain_accounts as accounts;
use jig_domain_contract::{
    self as jig,
    ops::{Act, Actor, Op},
    requests::ApplicationScope,
};
use jig_domain_core as core;
use jig_domain_core::engine::application;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use jig_test_domain as root;
use skein_lib::{Duration, Env, List, Queue, ReplyTo, Time, Token, Wall};

const KEY: u8 = 91;
const PROVIDER: u32 = 1;
const GRACE: Duration = Duration::from_secs(5);
const REASON: &[u8] = b"finished";
fn configuration(seed: u64) -> (root::Config, root::Limits) {
    let (mut config, mut limits) = jig_core_world::faults::plan_fixture(seed);
    limits.engine.people.operations = 4;
    limits.engine.accounts.accounts = 2;
    config.core.grants = Box::new([people::ActGrant {
        connector: CONNECTOR,
        may: Box::new([
            people::ActKind::Close,
            people::ActKind::AddKey,
            people::ActKind::RemoveAccount,
            people::ActKind::Adopt,
        ]),
    }]);
    for provider in &mut config.core.settings.llm_providers.providers {
        provider.offers.key = true;
    }
    jig_core_world::peers::journal(&mut limits);
    (config, limits)
}
fn world(seed: u64) -> World {
    let (config, limits) = configuration(seed);
    World::new(Setup { seed, configuration: Some(config), limits, ..Setup::default() })
}
pub(super) fn close(task: u64, project: u32, grace: Option<Duration>) -> (ApplicationScope, Op) {
    (ApplicationScope::Project(project), Op::Close { task, grace, reason: REASON.into() })
}
fn event(key: u8, (scope, op): (ApplicationScope, Op), carried: Option<core::Carried>) -> root::Event {
    root::Event::Engine(core::Event::Application(application::In::Act {
        act: Box::new(Act::one(
            Actor::Deployment {
                connector: jig::Connector(CONNECTOR),
                key: [key; 16],
                reply: Some(ReplyTo::new(Token::new(u64::from(key)))),
            },
            scope,
            op,
        )),
        carrying: carried.map(core::Carrying::Key),
        models: Box::new([]),
    }))
}
pub(super) fn act(world: &mut World, key: u8, act: (ApplicationScope, Op)) {
    world.send(event(key, act, None));
}
fn answered(world: &World) -> &people::Outcome {
    &world.act_answers.last().expect("one act answer").1
}
fn cancelled(world: &World, task: u64) {
    let key = root::Key::Core(core::Key::Tasks(tasks::Key::Ended(task)));
    let row =
        if let Some(root::Record::Core(core::Record::Tasks(tasks::Stored::Ended(row)))) = world.store.rows.get(&key) {
            row
        } else {
            live_row(world, task)
        };
    let ending = match &row.phase {
        tasks::Phase::Closing(closing) => &closing.ending,
        tasks::Phase::Ended(ending) => ending,
        phase @ (tasks::Phase::Waiting | tasks::Phase::Active(_) | tasks::Phase::Held { .. }) => {
            panic!("cancelled: {phase:?}")
        }
    };
    assert!(
        matches!(ending, tasks::Ending::Cancelled { by: tasks::Party::Deployment { project: PROJECT }, reason, .. } if reason.as_ref() == REASON)
    );
}
#[test]
fn a_connector_closes_a_persons_chat_cancelling_every_delegate_then_the_chat_with_its_grace() {
    let mut world = world(1800);
    let chat = world.assignments[0].0;
    let delegates = delegate_pair(&mut world);
    act(&mut world, KEY, close(chat, PROJECT, Some(GRACE)));
    assert!(matches!(answered(&world), people::Outcome::Compound { project: PROJECT, operations: 3, .. }));
    for task in [delegates.0, delegates.1] {
        cancelled(&world, task);
    }
    let finish = live_row(&world, chat).grace.as_ref().expect("conversation finish asked");
    assert_eq!(finish.by, tasks::Party::Deployment { project: PROJECT });
    assert_eq!(finish.reason.as_ref(), REASON);
    assert_eq!(world.inbound.last().expect("finish message").from, tasks::Party::Deployment { project: PROJECT });
    world.advance(GRACE);
    cancelled(&world, chat);
}
#[test]
fn a_close_refuses_what_is_no_persons_live_conversation() {
    let mut world = world(1801);
    let chat = world.assignments[0].0;
    let (delegate, _) = delegate_pair(&mut world);
    let before = live_row(&world, chat).clone();
    for (key, act_value, why) in [
        (KEY, close(delegate, PROJECT, None), people::Refusal::NotOffered),
        (KEY + 1, close(chat, PROJECT + 1, None), people::Refusal::Unknown),
        (KEY + 2, close(u64::MAX, PROJECT, None), people::Refusal::Unknown),
    ] {
        act(&mut world, key, act_value);
        assert_eq!(answered(&world), &people::Outcome::refused(why));
    }
    let over = close(chat, PROJECT, Some(Duration::from_secs(601)));
    act(&mut world, KEY + 3, over.clone());
    let refused = people::Outcome::refused_at(Some(2), people::Refusal::Limit { which: people::LimitKind::Grace });
    assert_eq!(answered(&world), &refused);
    assert_eq!(live_row(&world, chat), &before);
    let commits = world.commits.len();
    act(&mut world, KEY + 3, over);
    assert_eq!(answered(&world), &refused);
    assert_eq!(world.commits.len(), commits);
    act(&mut world, KEY + 4, close(chat, PROJECT, None));
    act(&mut world, KEY + 5, close(chat, PROJECT, None));
    assert!(matches!(
        answered(&world),
        people::Outcome::Refused(people::Refused {
            at: None,
            why: people::Why::Refusal(people::Refusal::Ended { .. })
        })
    ));
}
fn add_key(world: &mut World, key: u8, number: u64) {
    world.send(event(
        key,
        (ApplicationScope::Deployment, Op::AddKey { provider: PROVIDER, join: Some(0), digest: [7; 32] }),
        Some(core::Carried { number, digest: [7; 32] }),
    ));
}
#[test]
fn a_connector_adds_the_deployments_key_and_a_replay_leaves_the_value_unused() {
    let mut world = world(1802);
    add_key(&mut world, KEY, 1_u64 << 63);
    let people::Outcome::AccountKeyKept { source } = *answered(&world) else {
        panic!("key kept: {:?}", answered(&world))
    };
    let account = world.domain.accounts().source(source).expect("source").account;
    assert_eq!(
        world.domain.accounts().account(account).expect("deployment account").holder(),
        accounts::Holder::Deployment
    );
    let before = world.people_answers.len() + world.application_answers.len() + world.act_answers.len();
    add_key(&mut world, KEY, (1_u64 << 63) + 1);
    assert_eq!(answered(&world), &people::Outcome::AccountKeyKept { source });
    assert_eq!(world.carried_unused.last(), Some(&(before, (1_u64 << 63) + 1)));
}
#[test]
fn a_connector_removes_a_deployment_account_and_not_a_persons() {
    let mut world = world(1803);
    add_key(&mut world, KEY, 1_u64 << 63);
    let people::Outcome::AccountKeyKept { source } = *answered(&world) else { panic!("key kept") };
    let account = world.domain.accounts().source(source).expect("bounded deployment act fixture").account;
    // A party's key travels through the same carried-value entrance.
    world.send(root::Event::Engine(core::Event::Party(core::engine::party::In::Act {
        act: Box::new(jig_domain_contract::ops::Act::one(
            jig_domain_contract::ops::Actor::Party {
                reply: ReplyTo::new(Token::new(1000)),
                sign_in: world.sign_in.expect("bounded deployment act fixture"),
                key: [KEY + 2; 16],
            },
            jig_domain_contract::requests::ApplicationScope::Own,
            jig_domain_contract::ops::Op::AccountChange {
                holder: people::AccountHolder::Own,
                change: people::AccountChange::AddKey { provider: PROVIDER, join: None, digest: [8; 32] },
            },
        )),
        carrying: Some(core::Carrying::Key(core::Carried { number: (1_u64 << 63) + 1, digest: [8; 32] })),
        models: Box::new([]),
    })));
    let people::Reply::Outcome(people::Outcome::AccountKeyKept { source: own }) =
        *world.people_answers.last().expect("bounded deployment act fixture")
    else {
        panic!("person key kept")
    };
    let own = world.domain.accounts().source(own).expect("bounded deployment act fixture").account;
    act(&mut world, KEY + 3, (ApplicationScope::Deployment, Op::RemoveAccount { account: own }));
    assert!(matches!(answered(&world), people::Outcome::Refused(_)));
    assert!(world.domain.accounts().account(own).is_some());
    act(&mut world, KEY + 4, (ApplicationScope::Deployment, Op::RemoveAccount { account }));
    assert!(matches!(answered(&world), people::Outcome::AccountRemoved { .. }));
    assert!(world.domain.accounts().account(account).is_none());
}
#[test]
fn a_connector_adopts_its_own_resource_into_a_project() {
    // This story scripts the root at the connector boundary: it answers the routed Ask::Adopt.
    let (config, limits) = configuration(1804);
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits.engine };
    let declarations = config.declarations();
    let engine = Engine::new(config.core, &declarations, &env.limits).expect("configured fixture");
    let mut engine = jig_core_world::test_support::first::open_first(engine, &env);
    let adoption = adoption();
    let out = enter(
        &mut engine,
        &env,
        core::Event::Application(jig_core_world::fixtures::deployment_event(
            CONNECTOR,
            [KEY; 16],
            ReplyTo::new(Token::new(1)),
            ApplicationScope::Project(PROJECT),
            Op::Adopt { adoption: adoption.clone() },
        )),
    );
    let mut routed = None;
    for next in out {
        if let core::Request::Ask(
            PORT,
            jig::Ask::Lifecycle(jig::lifecycle::Ask::Adopt {
                request,
                application,
                project: PROJECT,
                adoption: kept,
                ..
            }),
        ) = next
        {
            assert_eq!(kept, adoption);
            assert_eq!(application, None);
            routed = Some(request);
        }
    }
    let out = enter(
        &mut engine,
        &env,
        core::Event::Connector(
            PORT,
            jig::Up::Lifecycle(jig::lifecycle::Up::Decided {
                request: routed.expect("adoption routed"),
                outcome: people::Outcome::Adopted { project: PROJECT },
            }),
        ),
    );
    let mut saved = false;
    let mut answered = false;
    for next in out {
        match next {
            core::Request::Write(Write::Save(core::Record::People(people::Stored::Acted { .. }))) => saved = true,
            core::Request::Held(Peer::Application(application::Out::Acted {
                outcome: people::Outcome::Adopted { project: PROJECT },
                ..
            })) => {
                assert!(saved);
                answered = true;
            }
            _ => {}
        }
    }
    assert!(answered);
}
fn restart_cut(durable: bool) {
    let mut world = world(1805);
    let chat = world.assignments[0].0;
    let number = world.store.applied + 1;
    let cut = if durable { Cut::Durable(number) } else { Cut::Submitted(number) };
    world.cut = Some(cut);
    act(&mut world, KEY, close(chat, PROJECT, None));
    assert_eq!(world.reached_cut, Some(cut));
    assert_eq!(world.act_answers.len(), 0);
    let mut config = configuration(1805).0;
    if durable {
        config.core.grants = Box::new([]);
        config.core.owners = Box::new([]);
    }
    world.restart_with(config);
    let before = world.commits.len();
    act(&mut world, KEY, close(chat, PROJECT, None));
    assert!(matches!(answered(&world), people::Outcome::Compound { operations: 1, .. }));
    if durable {
        assert_eq!(world.commits.len(), before);
    } else {
        assert_eq!(world.commits.len(), before + 1);
    }
    cancelled(&world, chat);
}
#[test]
fn a_restart_between_an_acts_commit_and_its_answer_answers_the_resend_once() {
    restart_cut(true);
}
#[test]
fn an_act_lost_to_a_restart_is_made_when_sent_again() {
    restart_cut(false);
}
#[test]
fn an_act_is_refused_without_its_grant_or_an_owner_at_the_core() {
    for (grant, owner, why) in
        [(false, true, people::Refusal::NotOffered), (true, false, people::Refusal::Role { held: None })]
    {
        let (mut config, limits) = configuration(1806);
        if !grant {
            config.core.grants = Box::new([]);
        }
        if !owner {
            config.core.owners = Box::new([]);
        }
        let mut world = World::new(Setup {
            seed: 1806,
            configuration: Some(config),
            limits,
            require_assignment: false,
            ..Setup::default()
        });
        act(&mut world, KEY, close(1, PROJECT, None));
        assert_eq!(answered(&world), &people::Outcome::refused(why));
        assert!(!world.store.rows.contains_key(&root::Key::Core(core::Key::People(people::Key::Acted(
            people::ActKey { connector: CONNECTOR, key: [KEY; 16] }
        )))));
    }
}
#[test]
fn acts_refuse_a_missing_extra_or_mismatched_carried_value() {
    let mut world = world(1807);
    let chat = world.assignments[0].0;
    let before = world.people_answers.len() + world.act_answers.len();
    for (key, act_value, carried) in [
        (KEY, (ApplicationScope::Deployment, Op::AddKey { provider: PROVIDER, join: Some(0), digest: [7; 32] }), None),
        (KEY + 1, close(chat, PROJECT, None), Some(core::Carried { number: 99, digest: [7; 32] })),
        (
            KEY + 2,
            (ApplicationScope::Deployment, Op::AddKey { provider: PROVIDER, join: Some(0), digest: [7; 32] }),
            Some(core::Carried { number: 100, digest: [8; 32] }),
        ),
    ] {
        world.send(event(key, act_value, carried));
        assert_eq!(answered(&world), &people::Outcome::refused(people::Refusal::NotOffered));
    }
    assert_eq!(world.carried_unused, [(before + 1, 99), (before + 2, 100)]);
}

#[test]
fn a_close_accepts_the_tasks_grace_at_its_bound() {
    const TASK_GRACE_BOUND: Duration = Duration::from_secs(600);
    let mut world = world(1808);
    let chat = world.assignments[0].0;
    act(&mut world, KEY, close(chat, PROJECT, Some(TASK_GRACE_BOUND)));
    assert!(matches!(answered(&world), people::Outcome::Compound { operations: 1, .. }));
    assert_eq!(live_row(&world, chat).grace.as_ref().expect("finish requested").reason.as_ref(), REASON);
}
#[test]
fn a_failed_key_keep_returns_the_value_before_its_answer() {
    const FIRST_VALUE: u64 = 1_u64 << 63;
    let mut world = world(1809);
    let before = world.people_answers.len() + world.act_answers.len();
    world.fail_llm_key_keep = Some(accounts::KeyFailure::NotStored);
    add_key(&mut world, KEY, FIRST_VALUE);
    assert_eq!(answered(&world), &people::Outcome::Again(people::Again::NotReady));
    assert_eq!(world.carried_unused.last(), Some(&(before, FIRST_VALUE)));
    add_key(&mut world, KEY, FIRST_VALUE + 1);
    assert!(matches!(answered(&world), people::Outcome::AccountKeyKept { .. }));
}

fn adoption_core(seed: u64) -> (core::engine::Engine, Env<core::Limits>) {
    let (config, limits) = configuration(seed);
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits.engine };
    let core = super::start_links::first(config.core, &env);
    (core, env)
}
fn adoption() -> people::Adoption {
    people::Adoption {
        resource: people::ResourceName { connector: CONNECTOR, path: Box::new([Box::from(&b"own"[..])]) },
        role: people::ResourceRole::Owned,
        options: Box::new([]),
    }
}
#[test]
fn a_deployment_adoption_of_an_unknown_project_is_refused() {
    let (mut core, env) = adoption_core(1810);
    let mut out = jig_core_kit::fixtures::step_engine(
        &mut core,
        &env,
        jig_domain_core::Event::Application(jig_core_world::fixtures::deployment_event(
            CONNECTOR,
            [KEY; 16],
            ReplyTo::new(Token::new(1)),
            ApplicationScope::Project(PROJECT + 1),
            Op::Adopt { adoption: adoption() },
        )),
    );
    let mut answered = false;
    while let Some(next) = out.pop() {
        match next {
            core::Request::AskApplication(_) => panic!("this fixture does not judge party or run acts"),
            core::Request::Ask(_, _) | core::Request::AskDecided(..) => {
                panic!("an unknown project never reaches the connector")
            }
            core::Request::Held(Peer::Application(application::Out::Acted {
                outcome:
                    people::Outcome::Refused(people::Refused {
                        at: None,
                        why: people::Why::Refusal(people::Refusal::Unknown),
                    }),
                ..
            })) => {
                answered = true;
            }
            core::Request::Write(_) | core::Request::Held(_) | core::Request::Now(_) => {}
        }
    }
    assert!(answered);
}

// The seed and one made project, plus deployment roles, fit both child capacities.
fn project_configuration(granted: bool) -> (root::Config, root::Limits) {
    let (mut config, mut limits) = configuration(1850);
    limits.engine.authority.projects = 2;
    limits.engine.people.projects = 3;
    config.core.defaults.rules =
        (jig_domain_authority::Domain::new(config.core.defaults.rules.clone(), limits.engine.authority)
            .expect("room past the seed"))
        .rules()
        .clone();
    if granted {
        config.core.grants =
            Box::new([people::ActGrant { connector: CONNECTOR, may: Box::new([people::ActKind::MakeProject]) }]);
    }
    let seed = &config.core.seed_projects[0].policy;
    config.core.defaults.policies = skein_lib::Map::with_capacity(1);
    config
        .core
        .defaults
        .policies
        .insert(
            1,
            core::ConfiguredPolicy {
                name: None,
                policy: seed.policy.clone(),
                permissions: Box::new([]),
                templates: seed.templates.clone(),
            },
        )
        .expect("one configured policy");
    jig_core_world::peers::journal(&mut limits);
    (config, limits)
}
fn project_world(granted: bool) -> World {
    let (config, limits) = project_configuration(granted);
    World::new(Setup {
        configuration: Some(config),
        limits,
        boot: jig_core_world::world::Boot::Empty,
        rows: Some(Box::new([])),
        ..Setup::default()
    })
}
fn make_project(maker: u64) -> (ApplicationScope, Op) {
    (ApplicationScope::Deployment, Op::MakeProject { maker: Some(maker), name: "Tally".into(), policy: 1 })
}
#[test]
fn a_connector_granted_make_project_makes_a_project_for_a_deployment_owner() {
    const MADE: u32 = 2;
    let mut world = project_world(true);
    act(&mut world, KEY, make_project(OWNER));
    assert_eq!(answered(&world), &people::Outcome::ProjectMade { project: MADE });
    assert_eq!(
        world.store.rows[&root::Key::Core(core::Key::People(people::Key::Roles(MADE)))],
        root::Record::Core(core::Record::People(people::Stored::Roles {
            project: MADE,
            holdings: Box::new([people::Holding { person: OWNER, role: people::Role::Owner }]),
        }))
    );
    let commits = world.commits.len();
    act(&mut world, KEY, make_project(OWNER));
    assert_eq!(answered(&world), &people::Outcome::ProjectMade { project: MADE });
    assert_eq!(world.commits.len(), commits);
}
#[test]
fn make_project_is_not_offered_to_a_connector_without_its_grant() {
    let mut world = project_world(false);
    act(&mut world, KEY, make_project(1));
    assert_eq!(answered(&world), &people::Outcome::refused(people::Refusal::NotOffered));
}
#[test]
fn a_make_project_act_refuses_a_maker_outside_its_subject() {
    let mut world = project_world(true);
    act(&mut world, KEY, make_project(u64::MAX));
    assert_eq!(answered(&world), &people::Outcome::refused(people::Refusal::Unknown));
}

#[test]
fn remove_project_without_its_grant_is_not_offered_and_saves_nothing() {
    let (mut config, limits) = configuration(1851);
    config.core.grants = Box::new([]);
    let mut world = World::new(Setup {
        seed: 1851,
        configuration: Some(config),
        limits,
        require_assignment: false,
        ..Setup::default()
    });
    let before = world.commits.len();
    act(&mut world, KEY, (ApplicationScope::Project(PROJECT), Op::RemoveProject { grace: None }));
    assert_eq!(answered(&world), &people::Outcome::refused(people::Refusal::NotOffered));
    assert_eq!(world.commits.len(), before);
    assert!(
        !world
            .store
            .rows
            .values()
            .any(|row| matches!(row, root::Record::Core(core::Record::People(people::Stored::Acted { .. }))))
    );
}

// Exercise the two typed entrances on the same engine. Writes and answers come
// out separately so each story can check what the root would commit or release.
const PORT: jig::Connector = jig::Connector(CONNECTOR);
const PORT_KEY: [u8; 16] = [KEY; 16];
const MADE: people::Outcome = people::Outcome::ProjectMade { project: 2 };

fn project_engine() -> (Engine, Env<core::Limits>) {
    let (config, limits) = project_configuration(true);
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits.engine };
    let declarations = config.declarations();
    let engine = Engine::new(config.core, &declarations, &env.limits).expect("configured fixture");
    let engine = jig_core_world::test_support::first::open_first(engine, &env);
    (engine, env)
}

fn enter(engine: &mut Engine, env: &Env<core::Limits>, input: core::Event) -> Vec<core::Request> {
    let mut out = Queue::uncapped();
    engine::step(engine, env, input, &mut out);
    let mut outputs = Vec::new();
    while let Some(output) = out.pop() {
        outputs.push(output);
    }
    outputs
}

fn say(source: jig::Connector, actor: jig::Connector, scope: ApplicationScope, ops: List<Op>) -> core::Event {
    core::Event::Connector(
        source,
        jig::Up::Act {
            act: Box::new(Act {
                by: Actor::Deployment { connector: actor, key: PORT_KEY, reply: None },
                scope,
                ops,
                compound: false,
            }),
            carried: None,
        },
    )
}

fn say_make(source: jig::Connector) -> core::Event {
    let (scope, op) = make_project(OWNER);
    say(source, PORT, scope, List::from_boxed(Box::new([op])))
}

fn refused_on(out: &[core::Request], port: jig::Connector) {
    assert!(
        matches!(out,
            [core::Request::Held(Peer::Connector(address, jig::Released::Answered {
                key: PORT_KEY, outcome: people::Outcome::Refused(people::Refused { at: None, why: people::Why::Refusal(people::Refusal::NotOffered) }),
            }))] if *address == port
        ),
        "one keyed refusal and no writes: {out:?}"
    );
}

fn saved_make(out: &[core::Request]) {
    assert_eq!(
        out.iter()
            .filter(|output| matches!(
                output,
                core::Request::Write(Write::Save(core::Record::People(people::Stored::Acted {
                    key: people::ActKey { connector: CONNECTOR, key: PORT_KEY },
                    outcome: MADE,
                    ..
                })))
            ))
            .count(),
        1,
        "one saved decision: {out:?}"
    );
}

#[test]
fn an_unoffered_connector_operation_leaves_its_key_free_for_a_new_act() {
    let (mut engine, env) = project_engine();
    let seen = Op::Seen { seen: people::Seen::Results { through: 1 } };
    let single = say(PORT, PORT, ApplicationScope::Own, List::from_boxed(Box::new([seen.clone()])));
    refused_on(&enter(&mut engine, &env, single), PORT);
    // The table must also beat the shape check, even for a later operation.
    let (scope, offered) = make_project(OWNER);
    let mixed = say(PORT, PORT, scope, List::from_boxed(Box::new([offered, seen])));
    refused_on(&enter(&mut engine, &env, mixed), PORT);
    let made = enter(&mut engine, &env, say_make(PORT));
    saved_make(&made);
    assert!(
        made.iter().any(|output| matches!(
            output,
            core::Request::Held(Peer::Connector(PORT, jig::Released::Answered { key: PORT_KEY, outcome: MADE }))
        )),
        "same key makes a project: {made:?}"
    );
}

#[test]
fn a_port_cannot_make_an_act_in_another_connectors_key_space() {
    const OTHER: jig::Connector = jig::Connector(CONNECTOR + 1);
    let (mut engine, env) = project_engine();
    // The claimed connector has the grant, so a missing source check could make a project.
    refused_on(&enter(&mut engine, &env, say_make(OTHER)), OTHER);
    saved_make(&enter(&mut engine, &env, say_make(PORT)));
}

#[test]
fn a_project_made_at_either_entrance_replays_to_the_resends_reply_address() {
    for connector_first in [true, false] {
        let (mut engine, env) = project_engine();
        let application = |to: Token| {
            let (scope, op) = make_project(OWNER);
            core::Event::Application(jig_core_world::fixtures::deployment_event(
                CONNECTOR,
                PORT_KEY,
                ReplyTo::new(to),
                scope,
                op,
            ))
        };
        let first = Token::new(1);
        let next = Token::new(2);
        let input = if connector_first { say_make(PORT) } else { application(first) };
        let out = enter(&mut engine, &env, input);
        saved_make(&out);
        assert!(out.iter().any(|out| make_answered(out, connector_first, first)), "first answer: {out:?}");
        let resend = if connector_first { application(next) } else { say_make(PORT) };
        let out = enter(&mut engine, &env, resend);
        assert_eq!(out.len(), 1, "a replay decides nothing: {out:?}");
        assert!(make_answered(&out[0], !connector_first, next), "replay answer: {out:?}");
    }
}

fn make_answered(out: &core::Request, connector: bool, reply: Token) -> bool {
    match out {
        core::Request::Held(Peer::Connector(PORT, jig::Released::Answered { key: PORT_KEY, outcome: MADE })) => {
            connector
        }
        core::Request::Held(Peer::Application(application::Out::Acted { to, outcome: MADE })) => {
            !connector && *to == ReplyTo::new(reply)
        }
        _ => false,
    }
}

pub(super) fn mixed_close_world(
    seed: u64,
    no_holder: bool,
    question_holds: Box<[core::QuestionHold]>,
) -> (World, u64, u64, u64) {
    use super::application_delegates::{party_part, party_recipe, party_work};
    use jig_core_world::fixtures::ask;
    use jig_test_profile::fixtures::{Creating, create_chat, people_member};
    let (mut config, mut limits) = configuration(seed);
    config.core.person_answers = true;
    config.core.question_holds = question_holds;
    limits.engine.tasks.inbox_bytes = 2048;
    if no_holder {
        limits.engine.authority.roles = 2;
        let policy = &mut config.core.seed_projects[0].policy.policy;
        let mut member = policy.roles[0].clone();
        member.number = people::Role::Member.number();
        member.decides = jig_domain_authority::Proposals(0);
        policy.roles = Box::new([policy.roles[0].clone(), member]);
        policy.escalation_role = None;
    }
    let mut initial = create_chat(
        &Creating::new(&config.core, limits.engine.tasks.tree_tasks),
        PROJECT,
        0,
        b"chat".as_slice().into(),
    );
    let Op::Create { batch: jig::ops::Batch::People(batch) } = initial.ops.get_mut(0).expect("one chat") else {
        panic!("chat fixture")
    };
    batch[0].budget = people::Budget::Named;
    batch[0].authority.spend = 60;
    // The chat decides its delegates' escalations until it is closed.
    let mut world =
        World::new(Setup { seed, configuration: Some(config), limits, initial: Some(initial), ..Setup::default() });
    let chat = world.assignments[0].0;
    let mut work = people_member(b"save this work", 20);
    work.authority.tools = core::ToolFamilies::JIG.message.0;
    let start = party_recipe(b"start", &work);
    party_work(&mut work, b"keep-working", Box::new([start]));
    let outcome = party_part(&mut world, 93, 0, Op::Delegate { task: chat, batch: Box::new([work]) });
    let people::Outcome::Created { first: kept, .. } = outcome else { panic!("party-funded work: {outcome:?}") };
    ask(
        &mut world,
        94,
        people::PartyIntent::one(
            ApplicationScope::Project(PROJECT),
            Op::Delegate { task: chat, batch: Box::new([people_member(b"chat's own work", 20)]) },
        ),
    );
    let Some(people::Reply::Outcome(people::Outcome::Created { first: cancelled, .. })) = world.people_answers.last()
    else {
        panic!("task-funded delegate: {:?}", world.people_answers.last());
    };
    let cancelled = *cancelled;
    assert_eq!(live_row(&world, cancelled).funder, tasks::Funder::Task(chat));
    if no_holder {
        ask(
            &mut world,
            95,
            people::PartyIntent::one(
                ApplicationScope::Project(PROJECT),
                Op::SetRoles { holdings: Box::new([people::Holding { person: OWNER, role: people::Role::Member }]) },
            ),
        );
        assert_eq!(
            world.people_answers.last(),
            Some(&people::Reply::Outcome(people::Outcome::RolesSet { project: PROJECT }))
        );
    }
    (world, chat, kept, cancelled)
}

#[test]
fn close_moves_party_funded_work_with_its_question_and_reroutes_its_escalation() {
    let (mut world, chat, work, ordinary) = mixed_close_world(1809, false, Box::new([]));
    let attempt = world.assignments.iter().find(|(task, _)| *task == work).expect("work assigned").1;
    world.send(world.run_act(
        core::CallKey { task: work, attempt, completion: 1, position: 0 },
        ReplyTo::new(Token::new(40_201)),
        Op::Message { task: chat, kind: tasks::MessageKind::Question, words: b"keep going?".as_slice().into() },
        None,
    ));
    let Some((_, _, core::CallPart::Sent { message, deferred: false, passed: None, subject: None })) =
        world.answers.last()
    else {
        panic!("question: {:?}", world.answers.last())
    };
    let question = *message;
    world.send(root::Event::connector_up(
        CONNECTOR,
        jig::Up::Resources(jig::resources::Up::Hold { task: work, why: tasks::Hold::Drift, source: None, fence: None }),
    ));
    let row = live_row(&world, work);
    assert_eq!(row.questions[0].asked, tasks::Party::Task(chat));
    assert!(
        matches!(row.escalation, tasks::Escalation::Waiting { holder: tasks::EscalationHolder::Task(task), .. } if task == chat),
        "{:?}",
        row.escalation
    );
    let funder = row.funder;
    let numbers = row.numbers;
    let before = world.commits.len();
    act(&mut world, KEY, close(chat, PROJECT, Some(GRACE)));
    let decision = &world.commits[before];
    let saved = |task, predicate: fn(&tasks::TaskRecord) -> bool| {
        decision.iter().any(|write| matches!(write,
            root::Write::Save(root::Record::Core(core::Record::Tasks(tasks::Stored::Live(row) | tasks::Stored::Ended(row))))
            if row.number == task && predicate(row)
        ))
    };
    assert!(saved(work, |row| row.requester == tasks::Party::Person(OWNER)), "move is in the close decision");
    assert!(
        saved(ordinary, |row| matches!(row.phase, tasks::Phase::Closing(_) | tasks::Phase::Ended(_))),
        "cancellation is in the close decision"
    );
    assert!(saved(chat, |row| row.grace.is_some()), "grace is in the close decision");
    assert!(matches!(answered(&world), people::Outcome::Compound { operations: 3, .. }));
    cancelled(&world, ordinary);
    let row = live_row(&world, work);
    assert_eq!(
        (row.work, row.root, row.depth, row.requester, row.funder, row.numbers),
        (work, work, 0, tasks::Party::Person(OWNER), funder, numbers)
    );
    assert_eq!(
        (row.questions[0].number, row.questions[0].asked, row.questions[0].answerer),
        (question, tasks::Party::Person(OWNER), tasks::Party::Person(OWNER))
    );
    assert!(matches!(
        row.escalation,
        tasks::Escalation::Waiting { holder: tasks::EscalationHolder::Person(OWNER), .. }
    ));
    let row = live_row(&world, chat);
    assert!(!row.question_lines.iter().any(|line| line.message == question));
    assert!(row.references.contains(&work));
    assert_eq!(row.grace.as_ref().expect("chat gets grace").reason.as_ref(), REASON);
    let row = live_row(&world, work);
    assert!(world.domain.core().waiting_entries(&world.env().limits.engine, row).iter().any(|entry| {
        entry.whom == people::Whom::Person(OWNER) && entry.kind == (people::EntryKind::Question { message: question })
    }));
}

#[test]
fn close_cancels_party_funded_work_when_its_person_cannot_move_it() {
    let (mut world, chat, work, ordinary) = mixed_close_world(1810, true, Box::new([]));
    act(&mut world, KEY, close(chat, PROJECT, Some(GRACE)));
    assert!(matches!(answered(&world), people::Outcome::Compound { operations: 3, .. }));
    cancelled(&world, work);
    cancelled(&world, ordinary);
    assert!(live_row(&world, chat).grace.is_some());
}
