//! Starting facts shared by the delivered-offer stories.
use crate::world::Setup;
use crate::world::{World, fixture};
use jig_domain_authority as authority;
use jig_domain_core as core;
use jig_domain_people as people;
use jig_test_domain as root;
use skein_lib::{Queue, ReplyTo, Token};

/// The same fixed goal form and authority used by the offer world, for cold restoration.
#[must_use]
pub fn world_configuration(seed: u64) -> root::Config {
    let (mut configuration, _) = fixture(seed, false);
    jig_test_profile::edit_role(&mut configuration.core, |role| {
        role.authority.delegation.tasks = 2;
        role.authority.delegation.depth = 2;
    });
    configuration
}

/// The member world's role policy, for its cold restoration stories.
#[must_use]
pub fn member_configuration(seed: u64) -> root::Config {
    let mut configuration = world_configuration(seed);
    let mut limits = jig_test_profile::limits().engine.authority;
    limits.roles = 2;
    limits.batch = 2;
    let mut policy = configuration.core.seed_projects[0].policy.policy.clone();
    let mut member = policy.roles[0].clone();
    member.number = people::Role::Member.number();
    member.authority.budget.spend = 100;
    member.decides = authority::Proposals(0);
    policy.roles = Box::new([policy.roles[0].clone(), member]);
    let mut domain =
        authority::Domain::new(configuration.core.defaults.rules.clone(), limits).expect("member policy limits");
    let mut facts = Queue::uncapped();
    authority::step(&mut domain, authority::Event::Policy { project: 1, policy }, &mut facts);
    assert_eq!(facts.pop(), Some(authority::PolicyFact::Added { project: 1 }));
    configuration.core.seed_projects[0].policy.policy = domain.policy(1).expect("checked seed policy").clone();
    configuration.core.defaults.rules = (jig_domain_authority::Domain::new(domain.rules().clone(), *domain.limits())
        .expect("checked rules"))
    .rules()
    .clone();
    configuration
}

#[must_use]
pub fn world(seed: u64, role: Option<people::Role>) -> World {
    world_with(seed, role, |_| {})
}

#[must_use]
pub fn world_with(seed: u64, role: Option<people::Role>, edit: impl FnOnce(&mut root::Limits)) -> World {
    world_with_policy(seed, role, |limits, _, _| edit(limits))
}
/// Edit the story's policy and limits before the world is configured.
#[must_use]
pub fn world_with_policy(
    seed: u64,
    role: Option<people::Role>,
    edit: impl FnOnce(&mut root::Limits, &mut authority::Rules, &mut authority::Policy),
) -> World {
    world_with_policy_and_initial(seed, role, edit, None, false)
}

pub fn world_with_policy_and_initial(
    seed: u64,
    role: Option<people::Role>,
    edit: impl FnOnce(&mut root::Limits, &mut authority::Rules, &mut authority::Policy),
    initial: Option<fn(people::PartyIntent) -> people::PartyIntent>,
    person_answers: bool,
) -> World {
    let (mut configuration, mut limits) = fixture(seed, false);
    configuration.core.person_answers = person_answers;
    if let Some(held) = role {
        limits.engine.authority.roles = 2;
        let mut policy = configuration.core.seed_projects[0].policy.policy.clone();
        let mut added = policy.roles[0].clone();
        added.number = held.number();
        added.authority.budget.spend = 100;
        added.requests = if held == people::Role::Observer { authority::Requests(0) } else { authority::Requests::ALL };
        added.decides = authority::Proposals(0);
        policy.roles = Box::new([policy.roles[0].clone(), added]);
        let mut domain = authority::Domain::new(configuration.core.defaults.rules.clone(), limits.engine.authority)
            .expect("role bounds");
        let mut facts = Queue::uncapped();
        authority::step(&mut domain, authority::Event::Policy { project: 1, policy }, &mut facts);
        assert_eq!(facts.pop(), Some(authority::PolicyFact::Added { project: 1 }));
        configuration.core.seed_projects[0].policy.policy = domain.policy(1).expect("checked seed policy").clone();
        configuration.core.defaults.rules =
            (jig_domain_authority::Domain::new(domain.rules().clone(), *domain.limits()).expect("checked rules"))
                .rules()
                .clone();
    }
    jig_test_profile::edit_role(&mut configuration.core, |role| {
        role.authority.delegation.tasks = 2;
        role.authority.delegation.depth = 2;
    });
    let mut policy = configuration.core.seed_projects[0].policy.policy.clone();
    let mut rules = configuration.core.defaults.rules.clone();
    edit(&mut limits, &mut rules, &mut policy);
    let mut domain = authority::Domain::new(rules, limits.engine.authority).expect("edited authority bounds");
    let mut facts = Queue::uncapped();
    authority::step(&mut domain, authority::Event::Policy { project: 1, policy }, &mut facts);
    assert_eq!(facts.pop(), Some(authority::PolicyFact::Added { project: 1 }));
    configuration.core.seed_projects[0].policy.policy = domain.policy(1).expect("checked seed policy").clone();
    configuration.core.defaults.rules = (jig_domain_authority::Domain::new(domain.rules().clone(), *domain.limits())
        .expect("checked rules"))
    .rules()
    .clone();
    let room = limits.engine.routes;
    let connectors = jig_test_connector::OUTPUTS_BOUND.checked_mul(2).expect("two connectors");
    limits.journal.writes = limits.journal.writes.max(room.checked_add(connectors).expect("writes"));
    let initial = initial.map(|edit| {
        let creating = jig_test_profile::fixtures::Creating::new(&configuration.core, limits.engine.tasks.tree_tasks);
        edit(jig_test_profile::fixtures::create_chat(&creating, 1, 0, b"make an effect".as_slice().into()))
    });
    let mut world = World::new(Setup { seed, configuration: Some(configuration), limits, initial, ..Setup::default() });
    let person = world
        .people_answers
        .iter()
        .find_map(|reply| if let people::Reply::SignedIn { person, .. } = reply { Some(*person) } else { None })
        .expect("signed-in party");
    if let Some(role) = role {
        world.send(jig_test_domain::Event::Engine(core::Event::Party(core::engine::party::In::Act {
            act: Box::new(jig_domain_contract::ops::Act::one(
                jig_domain_contract::ops::Actor::Party {
                    reply: ReplyTo::new(Token::new(6000)),
                    sign_in: world.sign_in.expect("sign in"),
                    key: [0; 16],
                },
                jig_domain_contract::requests::ApplicationScope::Project(1),
                jig_domain_contract::ops::Op::SetRoles { holdings: Box::new([people::Holding { person, role }]) },
            )),
            carrying: None,
            models: Box::new([]),
        })));
        assert_eq!(
            world.people_answers.last(),
            Some(&people::Reply::Outcome(people::Outcome::RolesSet { project: 1 }))
        );
    }
    let mut referee = crate::referee::offers::Referee::default();
    referee.register(world.sign_in.expect("signed in"), person, world.store.applied);
    world.offers = Some(referee);
    world.watches =
        Some(crate::watches::Parties::new(seed, world.store.applied, true, world.sign_in.expect("signed in")));
    world.reads = Some(crate::reads::Parties::new(world.store.applied));
    crate::reads::ask(&mut world, 90, core::reads::Read::Frame);
    crate::reads::ask(&mut world, 91, core::reads::Read::Project { project: 1 });
    world
}

#[must_use]
pub fn no_acceptor_fixture(seed: u64) -> (root::Config, root::Limits) {
    let (mut configuration, mut limits) = fixture(seed, false);
    limits.engine.authority.roles = 2;
    let mut policy = configuration.core.seed_projects[0].policy.policy.clone();
    let mut member = policy.roles[0].clone();
    member.number = people::Role::Member.number();
    member.authority.budget.spend = 100;
    member.decides = authority::Proposals(0);
    policy.roles[0].decides = authority::Proposals(16);
    policy.roles = Box::new([policy.roles[0].clone(), member]);
    let mut domain = authority::Domain::new(configuration.core.defaults.rules.clone(), limits.engine.authority)
        .expect("valid roles");
    let mut out = Queue::uncapped();
    authority::step(&mut domain, authority::Event::Policy { project: 1, policy }, &mut out);
    assert_eq!(out.pop(), Some(authority::PolicyFact::Added { project: 1 }));
    configuration.core.seed_projects[0].policy.policy = domain.policy(1).expect("checked seed policy").clone();
    configuration.core.defaults.rules = (jig_domain_authority::Domain::new(domain.rules().clone(), *domain.limits())
        .expect("checked rules"))
    .rules()
    .clone();
    (configuration, limits)
}

/// A member's roots have no holder until policy gives that role the decision.
#[must_use]
pub fn no_holder_fixture(seed: u64) -> (root::Config, root::Limits) {
    let (mut configuration, limits) = no_acceptor_fixture(seed);
    let mut policy = configuration.core.seed_projects[0].policy.policy.clone();
    policy.escalation_role = None;

    configuration.core.seed_projects[0].policy.policy = policy;
    (configuration, limits)
}

#[must_use]
pub fn goal(budget: u64) -> jig_domain_people::PartyIntent {
    let mut member = jig_test_profile::fixtures::people_member(b"offered goal", budget);
    member.label = jig_client_test_records::GOAL;
    member.flags.listed = true;
    member.tracked = Some(1);
    jig_domain_people::PartyIntent::one(
        jig_domain_contract::requests::ApplicationScope::Project(1),
        jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(Box::new([member])) },
    )
}

#[must_use]
pub fn project(world: &World) -> &core::documents::Document {
    let core::reads::Answer::Document(value) = crate::reads::latest(world) else {
        panic!("project read");
    };
    value
}
