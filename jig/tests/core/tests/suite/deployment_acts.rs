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
            people::ActKind::MakeStanding,
            people::ActKind::AmendStanding,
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

pub(super) fn mixed_close_world(seed: u64, no_holder: bool) -> (World, u64, u64, u64) {
    use super::application_delegates::{party_part, party_recipe, party_work};
    use jig_core_world::fixtures::ask;
    use jig_test_profile::fixtures::{Creating, create_chat, people_member};
    let (mut config, mut limits) = configuration(seed);
    config.core.person_answers = true;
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
    let (mut world, chat, work, ordinary) = mixed_close_world(1809, false);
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
    let (mut world, chat, work, ordinary) = mixed_close_world(1810, true);
    act(&mut world, KEY, close(chat, PROJECT, Some(GRACE)));
    assert!(matches!(answered(&world), people::Outcome::Compound { operations: 3, .. }));
    cancelled(&world, work);
    cancelled(&world, ordinary);
    assert!(live_row(&world, chat).grace.is_some());
}

fn standing_member(world: &World) -> people::Member {
    let ask = jig_core_world::fixtures::chat(world, PROJECT, b"watch the project".as_slice().into());
    let Some(Op::Create { batch: jig::ops::Batch::People(batch) }) = ask.ops.into_boxed().into_iter().next() else {
        panic!("one agent member")
    };
    let mut member = batch.into_iter().next().expect("one member");
    member.executor = people::TaskExecutor::Agent { charter: 2 };
    member.flags.conversation = false;
    member.flags.ended_by = people::EndedBy::Standing;
    member.budget = people::Budget::Named;
    member.authority.spend = 60;
    member
}

fn standing_world(seed: u64) -> World {
    let mut setup = super::sessions::setup();
    setup.seed = seed;
    let config = setup.configuration.as_mut().expect("session configuration");
    config.core.grants = configuration(seed).0.core.grants;
    config.core.defaults.charters[0].name = Some(b"first-settings".as_slice().into());
    config.core.defaults.charters[1].name = Some(b"standing-settings".as_slice().into());
    config.core.defaults.charters[0].policy.resume = true;
    let mut world = World::new(setup);
    let first = jig_core_world::fixtures::run(&world);
    jig_core_world::stories::per_wake::park(&mut world, first, None);
    world
}

fn standing(owner: u64, member: people::Member, charter: Option<&[u8]>) -> (ApplicationScope, Op) {
    (
        ApplicationScope::Project(PROJECT),
        Op::MakeStanding { owner, name: None, member: Box::new(member), charter: charter.map(Box::from) },
    )
}

fn amended(task: u64, amendment: people::Amendment, charter: Option<&[u8]>) -> (ApplicationScope, Op) {
    (
        ApplicationScope::Project(PROJECT),
        Op::AmendStanding { task, amendment: Box::new(amendment), charter: charter.map(Box::from) },
    )
}

fn made_standing(world: &World) -> u64 {
    let people::Outcome::Created { first, last, .. } = answered(world) else {
        panic!("creation: {:?}", answered(world))
    };
    assert_eq!(first, last, "standing creation makes one task");
    *first
}

fn deployment_history(world: &World, task: u64, change: tasks::Change) -> Option<&tasks::History> {
    world.store.rows.values().find_map(|row| {
        if let root::Record::Core(core::Record::Tasks(tasks::Stored::History(row))) = row
            && row.task == task
            && row.by == (tasks::Party::Deployment { project: PROJECT })
            && row.change == change
        {
            Some(row)
        } else {
            None
        }
    })
}

#[test]
fn make_standing_uses_the_owners_pool_and_keeps_one_answer_under_its_key() {
    let mut world = standing_world(1855);
    let making = standing(OWNER, standing_member(&world), None);
    act(&mut world, KEY, making.clone());
    let task = made_standing(&world);
    let row = live_row(&world, task);
    assert_eq!(row.requester, tasks::Party::Person(OWNER));
    assert!(matches!(row.funder, tasks::Funder::Pool { project: PROJECT, person: OWNER, .. }));
    assert_eq!(row.numbers.budget, 60);
    assert!(deployment_history(&world, task, tasks::Change::Made).is_some());
    let attempt = row.attempt;
    assert_eq!(world.assignments.last(), Some(&(task, attempt)));
    world.send(root::Event::Turn {
        channel: Token::new(7),
        task,
        attempt,
        turn: 1,
        cumulative: 1,
        read: None,
        transcript: b"watched".as_slice().into(),
        opens_window: true,
        refused: Box::new([]),
    });
    assert_eq!(live_row(&world, task).numbers.spent, 1);
    let original = answered(&world).clone();
    let assignments = world.assignments.len();
    act(&mut world, KEY, making);
    assert_eq!(answered(&world), &original);
    assert_eq!(world.assignments.len(), assignments);
    act(&mut world, KEY, close(task, PROJECT, None));
    assert_eq!(answered(&world), &people::Outcome::refused(people::Refusal::KeyConflict));
    world.close();
}

#[test]
fn make_standing_refuses_a_nonowner_a_nonstanding_member_and_unfunded_work() {
    let mut world = standing_world(1856);
    let member = standing_member(&world);
    let outsider = OWNER + 1_000;
    act(&mut world, KEY, standing(outsider, member.clone(), None));
    assert_eq!(answered(&world), &people::Outcome::refused(people::Refusal::Role { held: None }));
    let mut plain = member.clone();
    plain.flags.ended_by = people::EndedBy::Result;
    act(&mut world, KEY + 1, standing(OWNER, plain, None));
    assert_eq!(
        answered(&world),
        &people::Outcome::refused(people::Refusal::NotWellFormed { at: 0, why: people::Malformed::EndedBy })
    );
    let mut expensive = member;
    expensive.authority.spend = u64::MAX;
    act(&mut world, KEY + 2, standing(OWNER, expensive.clone(), None));
    let refused = answered(&world).clone();
    assert!(matches!(&refused, people::Outcome::Refused(_)), "{refused:?}");
    jig_core_world::fixtures::ask(
        &mut world,
        KEY + 3,
        people::PartyIntent::one(
            ApplicationScope::Project(PROJECT),
            Op::Create { batch: jig::ops::Batch::People(Box::new([expensive])) },
        ),
    );
    assert_eq!(world.people_answers.last(), Some(&people::Reply::Outcome(refused)));
    world.close();
}

#[test]
fn make_standing_is_not_offered_without_its_grant() {
    let mut world = project_world(true);
    let mut member = jig_test_profile::fixtures::people_member(b"stand", 1);
    member.flags.ended_by = people::EndedBy::Standing;
    act(&mut world, KEY, standing(OWNER, member, None));
    assert_eq!(answered(&world), &people::Outcome::refused(people::Refusal::NotOffered));
    assert!(!world.store.rows.contains_key(&root::Key::Core(core::Key::People(people::Key::Acted(people::ActKey {
        connector: CONNECTOR,
        key: [KEY; 16]
    })))));
    world.close();
}

fn give_charter(world: &mut World, revision: u64, name: &[u8], settings: &[u8], words: &[u8]) {
    world.send(root::Event::Engine(core::Event::Application(application::In::Charters {
        set: core::ProjectCharters {
            project: PROJECT,
            revision,
            source: Box::new([]),
            charters: Box::new([core::ProjectCharter {
                runs: None,
                name: name.into(),
                settings: settings.into(),
                instructions: words.into(),
                parts: Box::new([]),
            }]),
            composed: Box::new([]),
        },
        followers: Box::new([]),
    })));
}

#[test]
fn make_standing_binds_a_project_only_name_and_refuses_a_missing_name() {
    let mut world = standing_world(1857);
    let member = standing_member(&world);
    let name = b"project-watch";
    give_charter(&mut world, 1, name, b"first-settings", b"read these project words");
    act(&mut world, KEY, standing(OWNER, member.clone(), Some(b"absent")));
    assert_eq!(answered(&world), &people::Outcome::refused(people::Refusal::NotOffered));
    act(&mut world, KEY + 1, standing(OWNER, member, Some(name)));
    let row = live_row(&world, made_standing(&world));
    assert_eq!(row.executor(), tasks::Executor::Agent { charter: 1 });
    assert_eq!(row.charters, 1);
    assert_eq!(row.scope(), Some(&tasks::CharterRef::Project(name.as_slice().into())));
    world.close();
}

#[test]
fn amend_standing_changes_words_and_restarts_the_cadence_and_session() {
    use jig_core_world::stories::per_wake as story;
    let mut world = standing_world(1858);
    let making = standing(OWNER, standing_member(&world), None);
    act(&mut world, KEY, making);
    let task = made_standing(&world);
    let run = *world.assignments.last().expect("standing run assigned");
    let _child = story::child(&mut world, run);
    story::turn(&mut world, run, None);
    story::park(&mut world, run, None);
    assert_eq!(live_row(&world, task).session().expect("standing session open").first, run.1);
    let mut change = jig_test_profile::fixtures::person_unchanged(b"rules changed");
    change.name = Some(b"not a deployment title".as_slice().into());
    act(&mut world, KEY + 1, amended(task, change.clone(), None));
    assert_eq!(answered(&world), &people::Outcome::refused(people::Refusal::NotOffered));
    assert_eq!(super::sessions::ends(&world, task), []);
    change.name = None;
    let words = b"watch the new boundary";
    change.spec = Some(people::Spec {
        asks: false,
        words: words.as_slice().into(),
        parameters: Box::new([]),
        inputs: Box::new([]),
    });
    let cadence = jig::ops::Cadence { anchor: Wall::EPOCH, period: Duration::from_secs(3_600) };
    change.cadence = Some(cadence);
    act(&mut world, KEY + 2, amended(task, change, None));
    assert_eq!(answered(&world), &people::Outcome::Amended { task, released: false });
    let row = live_row(&world, task);
    assert_eq!(row.spec.words.as_ref(), words);
    let when = deployment_history(&world, task, tasks::Change::Amended).expect("deployment amendment").at;
    assert_eq!(row.cadence(), Some(tasks::CadenceState { cadence, last_turn: when }));
    assert_eq!(super::sessions::ends(&world, task), [(run.1, tasks::SessionEnd::Rules)]);
    if world.assignments.last() == Some(&run) {
        super::sessions::say(&mut world, task, KEY + 3);
    }
    let assigned = world.assigned.as_ref().expect("standing assignment");
    assert_eq!(assigned.task, task);
    assert_ne!(assigned.attempt, run.1);
    assert!(assigned.transcript.is_empty());
    assert_eq!(assigned.conversation, assigned.attempt);
    assert!(
        assigned.brief.iter().any(|section| matches!(
            section, core::brief::GatherPlaced::Core { kind: core::brief::Core::Task, text }
                if text.windows(words.len()).any(|part| part == words)
        )),
        "the fresh brief has the new spec words"
    );
    assert_eq!(live_row(&world, task).session().expect("standing session open").first, assigned.attempt);
    world.close();
}

fn change_setting(world: &mut World) {
    let mut charter =
        super::sessions::setup().configuration.expect("session configuration").core.defaults.charters[0].clone();
    charter.name = Some(b"first-settings".as_slice().into());
    charter.policy.instructions = b"first settings changed".as_slice().into();
    let change = Box::new(core::settings::Change {
        against: world.domain.settings().newest(),
        items: Box::new([core::settings::Item {
            setting: core::settings::Setting::Charter(1),
            edit: core::settings::Edit::Set(core::settings::Value::Charter(Box::new(charter))),
        }]),
        running: core::settings::Running::Stays,
    });
    world.send(root::Event::Engine(core::Event::Party(core::engine::party::In::Act {
        act: Box::new(Act::one(
            Actor::Party {
                reply: ReplyTo::new(Token::new(987)),
                sign_in: world.sign_in.expect("owner signed in"),
                key: [99; 16],
            },
            ApplicationScope::Deployment,
            Op::ChangeSettings {
                against: change.against,
                digest: [99; 32],
                projects: core::settings::application::projects(&change.items),
            },
        )),
        carrying: Some(core::Carrying::Settings(change)),
        models: Box::new([]),
    })));
    assert_eq!(world.domain.settings().newest(), 2, "settings reply: {:?}", world.people_answers.last());
}

#[test]
fn amend_standing_binds_the_named_charter_in_the_newest_settings_and_set() {
    use jig_core_world::stories::per_wake as story;
    let mut world = standing_world(1859);
    let name = b"project-watch";
    give_charter(&mut world, 1, name, b"standing-settings", b"old rules");
    let making = standing(OWNER, standing_member(&world), Some(name));
    act(&mut world, KEY, making);
    let task = made_standing(&world);
    let run = *world.assignments.last().expect("standing run assigned");
    let _child = story::child(&mut world, run);
    story::turn(&mut world, run, None);
    story::park(&mut world, run, None);
    let newer = b"other-watch";
    give_charter(&mut world, 2, newer, b"first-settings", b"new rules");
    change_setting(&mut world);
    let row = live_row(&world, task);
    assert_eq!((row.charters, row.settings.task), (1, 1));
    assert_eq!(row.session().expect("standing session open").first, run.1);
    let change = jig_test_profile::fixtures::person_unchanged(b"bind the new rules");
    act(&mut world, KEY + 1, amended(task, change, Some(newer)));
    assert_eq!(answered(&world), &people::Outcome::Amended { task, released: false });
    let row = live_row(&world, task);
    assert_eq!(row.executor(), tasks::Executor::Agent { charter: 1 });
    assert_eq!((row.charters, row.settings.task), (2, 2));
    assert_eq!(row.scope(), Some(&tasks::CharterRef::Project(newer.as_slice().into())));
    assert_eq!(super::sessions::ends(&world, task), [(run.1, tasks::SessionEnd::Rules)]);
    world.close();
}

#[test]
fn close_standing_moves_its_task_funded_delegate_and_the_person_answers_it() {
    use jig_core_world::stories::per_wake as story;
    let mut world = standing_world(1860);
    let making = standing(OWNER, standing_member(&world), None);
    act(&mut world, KEY, making);
    let task = made_standing(&world);
    let run = *world.assignments.last().expect("standing run assigned");
    let child = story::child(&mut world, run);
    let question = story::question_from(&mut world, child, task).number;
    let row = live_row(&world, child.0);
    let numbers = row.numbers;
    assert_eq!(row.funder, tasks::Funder::Task(task));
    assert_eq!(row.questions[0].answerer, tasks::Party::Task(task));
    act(&mut world, KEY + 1, close(task, PROJECT, Some(GRACE)));
    assert!(matches!(answered(&world), people::Outcome::Compound { operations: 2, .. }));
    let standing = live_row(&world, task);
    assert_eq!(standing.grace.as_ref().expect("standing task gets grace").reason.as_ref(), REASON);
    let row = live_row(&world, child.0);
    assert_eq!(row.requester, tasks::Party::Person(OWNER));
    assert!(matches!(row.funder, tasks::Funder::Pool { project: PROJECT, person: OWNER, .. }));
    assert_eq!(row.numbers, numbers);
    assert_eq!(row.questions[0].answerer, tasks::Party::Person(OWNER));
    assert!(world.domain.core().waiting_entries(&world.env().limits.engine, row).iter().any(|entry| {
        entry.whom == people::Whom::Person(OWNER) && entry.kind == (people::EntryKind::Question { message: question })
    }));
    let answer = b"Please continue.";
    jig_core_world::fixtures::ask(
        &mut world,
        KEY + 2,
        people::PartyIntent::one(
            ApplicationScope::Project(PROJECT),
            Op::Message {
                task: child.0,
                kind: jig::ops::MessageKind::Answer { question },
                words: answer.as_slice().into(),
            },
        ),
    );
    let row = live_row(&world, child.0);
    assert!(row.questions.is_empty(), "{:?}", world.people_answers.last());
    assert!(
        row.inbox
            .iter()
            .any(|word| word.kind == (tasks::MessageKind::Answer { question }) && word.words.as_ref() == answer)
    );
    world.advance(GRACE);
    cancelled(&world, task);
    world.close();
}

#[test]
fn a_live_standing_attempt_keeps_its_claimed_charter_when_the_next_run_rebinds() {
    use jig_core_world::stories::per_wake as story;
    let mut world = standing_world(1861);
    let name = b"project-watch";
    give_charter(&mut world, 1, name, b"standing-settings", b"old rules");
    let making = standing(OWNER, standing_member(&world), Some(name));
    act(&mut world, KEY, making);
    let task = made_standing(&world);
    let run = *world.assignments.last().expect("standing run assigned");
    assert_eq!(world.domain.core().charter_of(task).number, 2);
    assert_eq!(world.assigned.as_ref().expect("standing assignment").charter, 2);
    let newer = b"other-watch";
    give_charter(&mut world, 2, newer, b"first-settings", b"new rules");
    change_setting(&mut world);
    let change = jig_test_profile::fixtures::person_unchanged(b"bind the new rules");
    act(&mut world, KEY + 1, amended(task, change, Some(newer)));
    assert_eq!(answered(&world), &people::Outcome::Amended { task, released: false });
    let row = live_row(&world, task);
    assert_eq!(row.executor(), tasks::Executor::Agent { charter: 1 });
    assert_eq!((row.settings.task, row.settings.run, row.attempt), (2, Some(1), run.1));
    assert_eq!(world.domain.core().charter_of(task).number, 2);
    let root::Record::Core(core::Record::Core(core::CoreRecord::RunProof(proof))) =
        &world.store.rows[&root::Key::Core(core::Key::Core(core::CoreKey::RunProof(task)))]
    else {
        panic!("the live attempt still has its proof")
    };
    assert_eq!(proof.charter, Some(2));
    world.restart_current();
    assert_eq!(world.domain.core().charter_of(task).number, 2, "the restored attempt keeps the old binding");
    super::restart::hello(
        &mut world,
        Box::new([jig_domain_link::Hosting {
            run: Token::new(task),
            attempt: Token::new(run.1),
            phase: jig_domain_link::Phase::Active,
        }]),
    );
    super::restart::account(&mut world);
    story::park(&mut world, run, None);
    if live_row(&world, task).attempt == run.1 {
        super::sessions::say(&mut world, task, KEY + 2);
    }
    let assigned = world.assigned.as_ref().expect("standing assignment");
    assert_eq!((assigned.task, assigned.charter), (task, 1));
    assert_ne!(assigned.attempt, run.1);
    assert_eq!(world.domain.core().charter_of(task).number, 1);
    assert!(assigned.run.policy.instructions.windows(b"new rules".len()).any(|words| words == b"new rules"));
    world.close();
}

#[test]
fn a_standing_pool_refusal_is_rejudged_under_its_key_and_the_made_answer_replays() {
    let mut world = standing_world(1862);
    let make = standing(OWNER, standing_member(&world), None);
    act(&mut world, KEY, make.clone());
    let held = made_standing(&world);
    let funder = live_row(&world, held).funder;
    let pool = world
        .store
        .rows
        .values()
        .find_map(|row| match row {
            root::Record::Core(core::Record::Tasks(tasks::Stored::Ledger(row))) if row.funder == funder => {
                Some(row.numbers)
            }
            _ => None,
        })
        .expect("standing task is funded from a kept pool");
    jig_core_world::fixtures::ask(
        &mut world,
        KEY + 1,
        people::PartyIntent::one(
            ApplicationScope::Project(PROJECT),
            Op::SetPool { person: OWNER, budget: pool.reserved.saturating_add(pool.spent) },
        ),
    );
    assert!(matches!(world.people_answers.last(), Some(people::Reply::Outcome(people::Outcome::PoolSet { .. }))));
    act(&mut world, KEY + 2, make.clone());
    assert!(
        matches!(
            answered(&world).party_refusal(),
            Some(people::Refusal::Authority { lacking: people::Lack::Budget { .. }, .. })
        ),
        "{:?}",
        answered(&world)
    );
    let key = root::Key::Core(core::Key::People(people::Key::Acted(people::ActKey {
        connector: CONNECTOR,
        key: [KEY + 2; 16],
    })));
    assert!(!world.store.rows.contains_key(&key));
    jig_core_world::fixtures::ask(
        &mut world,
        KEY + 3,
        people::PartyIntent::one(
            ApplicationScope::Project(PROJECT),
            Op::SetPool { person: OWNER, budget: pool.budget },
        ),
    );
    assert!(matches!(world.people_answers.last(), Some(people::Reply::Outcome(people::Outcome::PoolSet { .. }))));
    act(&mut world, KEY + 2, make.clone());
    let task = made_standing(&world);
    assert_ne!(task, held);
    let saved = answered(&world).clone();
    assert!(
        matches!(world.store.rows.get(&key), Some(root::Record::Core(core::Record::People(people::Stored::Acted { outcome, .. }))) if *outcome == saved)
    );
    act(&mut world, KEY + 2, make);
    assert_eq!(answered(&world), &saved);
    assert_eq!(made_standing(&world), task);
    world.close();
}

#[test]
fn a_refused_close_leaves_its_key_free_but_other_acts_keep_their_refusals() {
    let mut world = standing_world(1863);
    let next = world.domain.core().counters.deployment.tasks + 1;
    let close = close(next, PROJECT, None);
    act(&mut world, KEY, close.clone());
    assert!(matches!(answered(&world), people::Outcome::Refused(_)));
    let make = standing(OWNER, standing_member(&world), None);
    act(&mut world, KEY + 1, make);
    assert_eq!(made_standing(&world), next);
    act(&mut world, KEY, close);
    assert!(matches!(answered(&world), people::Outcome::Compound { .. }));
    world.close();

    let mut world = project_world(true);
    act(&mut world, KEY, make_project(u64::MAX));
    let refusal = answered(&world).clone();
    assert_eq!(refusal, people::Outcome::refused(people::Refusal::Unknown));
    act(&mut world, KEY, make_project(u64::MAX));
    assert_eq!(answered(&world), &refusal);
    act(&mut world, KEY, make_project(OWNER));
    assert_eq!(answered(&world), &people::Outcome::refused(people::Refusal::KeyConflict));
    world.close();
}

#[test]
fn make_standing_takes_an_optional_task_name_and_checks_its_shape() {
    let mut world = standing_world(1864);
    let make = standing(OWNER, standing_member(&world), None);
    for (key, name, valid) in
        [(KEY, Some(b"triager".as_slice()), true), (KEY + 1, None, true), (KEY + 2, Some(b" triager"), false)]
    {
        let mut named = make.clone();
        let Op::MakeStanding { name: field, .. } = &mut named.1 else { unreachable!() };
        *field = name.map(Box::from);
        act(&mut world, key, named);
        if valid {
            assert_eq!(live_row(&world, made_standing(&world)).name.as_deref(), name);
        } else {
            assert_eq!(
                answered(&world),
                &people::Outcome::refused(people::Refusal::NotWellFormed {
                    at: 0,
                    why: people::Malformed::Name(people::NameRule::Space),
                })
            );
        }
    }
    world.close();
}
