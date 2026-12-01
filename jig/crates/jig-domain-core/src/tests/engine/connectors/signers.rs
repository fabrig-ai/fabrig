//! Counted signer identities follow the document's rosters and connector.

use super::*;
use crate::documents::Watched;
use crate::engine::party::In;
use jig_domain_contract::requests::ApplicationScope;
use jig_domain_contract::settings::Roster;
use parts::Signer;

const OTHER_PROJECT: u32 = 2;
const UNKNOWN_PROJECT: u32 = 3;
const UNKNOWN_PERSON: u64 = 100;
const SUBJECT: Token = Token::new(700);
const OTHER_WATCHER: Token = Token::new(901);
const PROJECT_WATCHER: Token = Token::new(902);
const DEPLOYMENT_WATCHER: Token = Token::new(903);
const HOLDINGS: u32 = 2; // The owner and one member fit.

struct World {
    engine: Engine,
    env: Env<Limits>,
    owner: u64,
    sign_in: u64,
    member: u64,
    member_sign_in: u64,
}

impl World {
    fn new() -> Self {
        let mut env = environment();
        env.limits.authority.projects = 2;
        env.limits.people.projects = 3; // Two projects and the deployment.
        env.limits.people.initial_owners = 3;
        env.limits.people.sign_ins = 4; // Two people and two changes to the member's identity.
        env.limits.people.holdings = HOLDINGS;
        let mut cfg = config(SEED);
        let owner = people::Identity {
            key: people::IdentityKey { provider: 0, subject: Box::new([1]) },
            login: b"owner".as_slice().into(),
            name: b"Owner".as_slice().into(),
        };
        cfg.owners = Box::new(
            [people::DEPLOYMENT, PROJECT, OTHER_PROJECT]
                .map(|project| people::InitialOwner { project, identity: owner.key.clone() }),
        );
        let seed = cfg.seed_projects[0].clone();
        let other = crate::SeedProject { number: OTHER_PROJECT, name: "Project 2".into(), policy: seed.policy.clone() };
        cfg.seed_projects = Box::new([seed, other]);
        let mut engine = Engine::new(cfg, &declarations(), &env.limits).unwrap();
        fixtures::open_core(&mut engine.core, &env);
        let mut world = Self { engine, env, owner: 0, sign_in: 0, member: 0, member_sign_in: 0 };
        (world.owner, world.sign_in) = signed_in(&world.identify(owner));
        (world.member, world.member_sign_in) = signed_in(&world.identify(fixtures::newcomer()));
        world.roles(true);
        world
    }

    fn decision(&mut self, input: Event) -> Queue<Request> {
        let mut out = Queue::uncapped();
        engine::step(&mut self.engine, &self.env, input, &mut out);
        engine::finish(&mut self.engine, &self.env, &mut out);
        engine::reclaim(&mut self.engine);
        out
    }

    fn identify(&mut self, identity: people::Identity) -> Queue<Request> {
        self.decision(Event::Party(In::SignIn { reply_to: ReplyTo::new(OWNER), identity, held: None, until: None }))
    }

    fn roles(&mut self, with_member: bool) -> Queue<Request> {
        let owner = people::Holding { person: self.owner, role: people::Role::Owner };
        let member = people::Holding { person: self.member, role: people::Role::Member };
        let holdings: Box<[_]> = if with_member { Box::new([owner, member]) } else { Box::new([owner]) };
        let act = ops::Act::one(
            ops::Actor::Party { reply: ReplyTo::new(OWNER), sign_in: self.sign_in, key: [u8::from(with_member); 16] },
            ApplicationScope::Project(PROJECT),
            ops::Op::SetRoles { holdings },
        );
        let out = self.decision(Event::Party(In::Act { act: Box::new(act), carrying: None, models: Box::new([]) }));
        for request in &out {
            if let Request::Held(Peer::Party(engine::party::Out::Reply {
                reply: people::Reply::Outcome(people::Outcome::RolesSet { project: PROJECT }),
                ..
            })) = request
            {
                return out;
            }
        }
        panic!("owner saves the roster: {out:?}");
    }

    fn notice(&mut self, connector: Connector, project: u32, persons: &[u64]) -> Queue<Request> {
        self.decision(Event::Connector(connector, Up::Parts(parts::Up::Signers { project, persons: persons.into() })))
    }

    fn watch(&mut self, connector: Connector, watcher: Token, scope: ApplicationScope, sign_in: u64) -> Document {
        let subject = Watched::Application { scope, connector: connector.0, subject: SUBJECT };
        let out = self.decision(Event::Party(In::Watch { watcher, sign_in, subject, window: crate::tests::window() }));
        document(out, connector)
    }

    fn acknowledge(&mut self, connector: Connector, watcher: Token, internal: Token) {
        self.decision(Event::Connector(
            connector,
            Up::Parts(parts::Up::Made { watcher: internal, outcome: parts::Made::Ready }),
        ));
        self.decision(Event::Party(In::Delivered { watcher }));
    }
}

fn signed_in(out: &Queue<Request>) -> (u64, u64) {
    for request in out {
        if let Request::Held(Peer::Party(engine::party::Out::Reply {
            reply: people::Reply::SignedIn { person, sign_in, .. },
            ..
        })) = request
        {
            return (*person, *sign_in);
        }
    }
    panic!("a sign-in succeeds: {out:?}");
}

struct Document {
    watcher: Token,
    rosters: Box<[Roster]>,
    signers: Box<[Signer]>,
}

impl Document {
    fn roster(&self, project: u32) -> &Roster {
        for roster in &self.rosters {
            if roster.scope == project {
                return roster;
            }
        }
        panic!("the document covers project {project}");
    }
}

fn document(mut out: Queue<Request>, connector: Connector) -> Document {
    let mut document = None;
    while let Some(request) = out.pop() {
        if let Request::Ask(owner, contract::Ask::Parts(parts::Ask::Document { watcher, rosters, signers, .. })) =
            request
        {
            assert_eq!(owner, connector);
            assert!(document.is_none(), "one refreshed document");
            document = Some(Document { watcher, rosters, signers });
        }
    }
    document.expect("a document is asked for")
}

fn signer(project: u32, person: u64, login: &[u8], name: &[u8]) -> Signer {
    Signer { project, person, login: login.into(), name: name.into() }
}

#[test]
fn a_former_members_identity_stays_current_in_documents() {
    let mut world = World::new();
    let member = world.member;
    let mut identity = fixtures::newcomer();
    assert!(world.notice(DECLARER, PROJECT, &[member]).is_empty(), "the notice has no answer");
    let initial = world.watch(DECLARER, WATCHER, ApplicationScope::Own, world.sign_in);
    world.acknowledge(DECLARER, WATCHER, initial.watcher);

    let removed = document(world.roles(false), DECLARER);
    for kept in &removed.roster(PROJECT).members {
        assert_ne!(kept.number, member);
    }
    assert_eq!(*removed.signers, [signer(PROJECT, member, &identity.login, &identity.name)]);
    world.acknowledge(DECLARER, WATCHER, removed.watcher);
    // Another watcher of the same subject has no roster for this project.
    let outsider = world.watch(DECLARER, OTHER_WATCHER, ApplicationScope::Own, world.member_sign_in);
    assert!(outsider.signers.is_empty());
    world.acknowledge(DECLARER, OTHER_WATCHER, outsider.watcher);

    // Both changes alone trigger a new ask, without any roster change.
    for (login, name) in [(b"newcomer".as_slice(), b"A New Name".as_slice()), (b"renamed", b"A New Name")] {
        identity.login = login.into();
        identity.name = name.into();
        let updated = document(world.identify(identity.clone()), DECLARER);
        assert_eq!(*updated.signers, [signer(PROJECT, member, login, name)]);
        world.acknowledge(DECLARER, WATCHER, updated.watcher);
    }
}

#[test]
fn notices_refresh_only_the_named_connectors_covering_watches() {
    let mut world = World::new();
    let member = world.member;
    let owner = world.owner;
    let identity = fixtures::newcomer();
    let initial = world.watch(DECLARER, WATCHER, ApplicationScope::Project(PROJECT), world.sign_in);
    assert!(initial.signers.is_empty(), "the engine starts with no sets");
    world.acknowledge(DECLARER, WATCHER, initial.watcher);
    let seed = document(world.notice(DECLARER, PROJECT, &[owner]), DECLARER);
    world.acknowledge(DECLARER, WATCHER, seed.watcher);

    for (connector, watcher, scope) in [
        (EMPTY, OTHER_WATCHER, ApplicationScope::Project(PROJECT)),
        (DECLARER, PROJECT_WATCHER, ApplicationScope::Project(OTHER_PROJECT)),
        (DECLARER, DEPLOYMENT_WATCHER, ApplicationScope::Deployment),
    ] {
        let initial = world.watch(connector, watcher, scope, world.sign_in);
        assert!(initial.signers.is_empty(), "a different connector or scope carries none of the kept set");
        world.acknowledge(connector, watcher, initial.watcher);
    }
    assert!(world.notice(DECLARER, UNKNOWN_PROJECT, &[member]).is_empty());
    assert!(!world.engine.core.watches.signers().contains_key(&(DECLARER.0, UNKNOWN_PROJECT)));

    let counted = signer(PROJECT, member, &identity.login, &identity.name);
    let second = signer(PROJECT, owner, b"owner", b"Owner");
    for (people, expected) in [
        // Missing identities still occupy their place in the bounded prefix.
        ([member, UNKNOWN_PERSON, owner], Box::<[Signer]>::from([counted.clone()])),
        ([member, owner, UNKNOWN_PERSON], Box::from([counted, second])),
    ] {
        let updated = document(world.notice(DECLARER, PROJECT, &people), DECLARER);
        assert_eq!(Some(updated.watcher), world.engine.core.flights.watch_flight_id(WATCHER));
        assert_eq!(updated.signers, expected);
        world.acknowledge(DECLARER, WATCHER, updated.watcher);
    }
    assert!(world.notice(DECLARER, PROJECT, &[member, owner]).is_empty(), "the kept prefix did not change");

    let updated = document(world.notice(EMPTY, PROJECT, &[owner]), EMPTY);
    assert_eq!(*updated.signers, [signer(PROJECT, owner, b"owner", b"Owner")]);
    world.acknowledge(EMPTY, OTHER_WATCHER, updated.watcher);

    let cleared = document(world.notice(DECLARER, PROJECT, &[]), DECLARER);
    assert_eq!(Some(cleared.watcher), world.engine.core.flights.watch_flight_id(WATCHER));
    assert!(cleared.signers.is_empty());
    world.acknowledge(DECLARER, WATCHER, cleared.watcher);
    assert!(world.notice(DECLARER, PROJECT, &[]).is_empty(), "the set was already clear");
}
