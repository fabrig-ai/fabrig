//! An approval rule counts the known forge people who hold its role, forge by forge.
use alloc::boxed::Box;
use jig_domain_contract::{
    lifecycle::IdentityKey,
    ops::Role,
    settings::{Member, PartyKind},
};
use skein_lib::{Decimal, Env, Queue, Time, Wall};
use temper_engine_domain_forge::{self as forge, Domain, Stored, settings, user_key};
use temper_engine_step_kit::{
    project_charters::{connected_forge_record, owned_repository},
    start::limits,
};

use crate::kinds::approval_for_project;

const PROJECT: u32 = 1;
const OWNER: u64 = 1;
const OWNER_USER: u64 = 7;
const WRITER: u64 = 1;
const FORGE: &str = "forge.example";
const OTHER: &str = "other.example";

fn box_owner() -> IdentityKey {
    IdentityKey { provider: 3, subject: b"owner-a".as_slice().into() }
}

fn rule(role: u32, people: u32, host: Option<&str>) -> settings::LandingRule {
    let segments: Box<[Box<[u8]>]> = match host {
        Some(host) => Box::new([b"forge".as_slice().into(), host.as_bytes().into()]),
        None => Box::new([b"forge".as_slice().into()]),
    };
    settings::LandingRule {
        sets: Box::new([]),
        pattern: forge::GatePattern { segments, last: forge::GateLast::Open(Box::new([])) },
        enforce: true,
        ci: true,
        up_to_date: true,
        pull_request: true,
        gates: Box::new([settings::RuleGate { number: 1, blocking: true, freshness: forge::JudgeFreshness::Clean }]),
        approvals: Box::new([settings::RuleApproval { role, people, freshness: forge::JudgeFreshness::Clean }]),
    }
}

fn short(host: &str, role: u32, required: u32, eligible: u32) -> Box<[u8]> {
    skein_lib::bytes::concat(&[
        b"project 1 role ",
        Decimal::of(u64::from(role)).as_bytes(),
        b" on forge ",
        host.as_bytes(),
        b" requires ",
        Decimal::of(u64::from(required)).as_bytes(),
        b" distinct known forge people; currently ",
        Decimal::of(u64::from(eligible)).as_bytes(),
        b" eligible. Before accepting, add the person as a collaborator on the forge, give that role the permission in this project's policy if needed and adopt the repository again; then propose afresh against the newest revision, or remove the approval requirement.",
    ])
}

fn fake_words() -> Box<[u8]> {
    Box::from(
        b"project 1: the playground's forge has no accounts, so no one can approve there. Name a branch pattern or a project that leaves its repository out, or remove the approval requirement.".as_slice(),
    )
}

/// A row: its name, the forge world, the rule, and the refusal's words or none.
type Row = (&'static str, World, settings::LandingRule, Option<Box<[u8]>>);

/// How an owner is tied to a forge account other than by being named by it.
#[derive(Clone, Copy)]
enum Link {
    None,
    /// The box's link of the forge to its owner, kept only by a forge built under the box.
    Box,
    /// The person's own link to their forge account, apart from any box.
    Person,
}

/// How the forge world stands: whose identity is the roster's owner, how that person is known to the forge, which
/// forges the project writes to, and what the forge's temper account is.
struct World {
    identity: IdentityKey,
    role: Role,
    link: Link,
    under_box: bool,
    second_forge: bool,
    fake: bool,
    writer: u64,
}

impl World {
    fn known_by_forge_user() -> Self {
        Self {
            identity: user_key(1, OWNER_USER),
            role: Role::Owner,
            link: Link::None,
            under_box: false,
            second_forge: false,
            fake: false,
            writer: WRITER,
        }
    }

    fn the_box_owner() -> Self {
        Self { identity: box_owner(), ..Self::known_by_forge_user() }
    }

    fn connector(&self) -> Domain {
        let mut limits = limits();
        limits.forge.repositories = 3;
        limits.forge.client.repositories = 3;
        limits.forge.forges = 2;
        let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
        let config = forge::Config {
            push: None,
            namespace: b"root".as_slice().into(),
            writers: Box::new([skein_forge_client::Writer { forge: 1, author: self.writer }]),
        };
        let mut domain =
            Domain::new(&env.limits.forge, 7, config, &[], &[], self.under_box).expect("a bounded forge fixture");
        domain.restore_begin(env.wall);
        let mut restore = |record: Stored| {
            forge::step(
                &mut domain,
                &env.with(env.limits.forge),
                forge::Event::Restore { record },
                &mut Queue::uncapped(),
            );
        };
        let mode = if self.fake { forge::Mode::Fake } else { forge::Mode::Connected };
        let link = match self.link {
            Link::Box => Some(forge::Link { user: OWNER_USER, person: OWNER }),
            Link::None | Link::Person => None,
        };
        let mut record = connected_forge_record(1, link);
        record.mode = mode;
        restore(Stored::Forge(record.clone()));
        let mut repository = owned_repository(1);
        repository.project = PROJECT;
        restore(Stored::Repository(repository.clone()));
        if self.second_forge {
            restore(Stored::Forge(forge::ForgeRecord { number: 2, person: None, ..record }));
            repository.provider.forge = 2;
            repository.host = OTHER.as_bytes().into();
            repository.home = false;
            restore(Stored::Repository(repository));
        }
        if let Link::Person = self.link {
            restore(Stored::PersonLink(forge::PersonLink { forge: 1, person: OWNER, user: OWNER_USER, at: 11 }));
        }
        forge::step(
            &mut domain,
            &env.with(env.limits.forge),
            forge::Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic },
            &mut Queue::uncapped(),
        );
        // The root names the sole owner at its start; a connector outside the box then drops the box's link.
        forge::step(
            &mut domain,
            &env.with(env.limits.forge),
            forge::Event::Owner { party: Some(OWNER) },
            &mut Queue::uncapped(),
        );
        domain
    }

    fn judged(&self, rule: &settings::LandingRule) -> Option<Box<[u8]>> {
        let members =
            [Member { number: OWNER, kind: PartyKind::Person, role: self.role, identity: self.identity.clone() }];
        approval_for_project(&self.connector(), 0, PROJECT, &members, rule)
    }
}

#[test]
fn approval_rules_count_known_forge_people_with_the_required_role() {
    // The world's name, role and rule, then what its approval rule judges.
    let rows: [Row; 14] = [
        ("one person who holds the role", World::known_by_forge_user(), rule(0, 1, None), None),
        (
            "two are required and one holds the role",
            World::known_by_forge_user(),
            rule(0, 2, None),
            Some(short(FORGE, 0, 2, 1)),
        ),
        ("the person holds another role", World::known_by_forge_user(), rule(1, 1, None), Some(short(FORGE, 1, 1, 0))),
        (
            "a promoted maintainer holds the owner role",
            World { role: Role::Maintainer, ..World::known_by_forge_user() },
            rule(0, 1, None),
            Some(short(FORGE, 0, 1, 0)),
        ),
        (
            "the box's owner is linked and the connector is built under the box",
            World { link: Link::Box, under_box: true, ..World::the_box_owner() },
            rule(0, 1, None),
            None,
        ),
        (
            "the linked box owner is one of one and two are required",
            World { link: Link::Box, under_box: true, ..World::the_box_owner() },
            rule(0, 2, None),
            Some(short(FORGE, 0, 2, 1)),
        ),
        (
            "a box owner's link counts only under the box",
            World { link: Link::Box, ..World::the_box_owner() },
            rule(0, 1, None),
            Some(short(FORGE, 0, 1, 0)),
        ),
        (
            "a box owner outside the box is unknown to the forge until they link",
            World::the_box_owner(),
            rule(0, 1, None),
            Some(short(FORGE, 0, 1, 0)),
        ),
        (
            "a box owner outside the box who linked their own account",
            World { link: Link::Person, ..World::the_box_owner() },
            rule(0, 1, None),
            None,
        ),
        (
            "the forge's own writer is not a person, even as owner",
            World { identity: user_key(1, WRITER), ..World::known_by_forge_user() },
            rule(0, 1, None),
            Some(short(FORGE, 0, 1, 0)),
        ),
        (
            "a second forge the rule covers has no one known there",
            World { second_forge: true, ..World::known_by_forge_user() },
            rule(0, 1, None),
            Some(short(OTHER, 0, 1, 0)),
        ),
        (
            "a rule naming only the second forge",
            World { second_forge: true, ..World::known_by_forge_user() },
            rule(0, 1, Some(OTHER)),
            Some(short(OTHER, 0, 1, 0)),
        ),
        (
            "a rule naming only the first forge leaves the second out",
            World { second_forge: true, ..World::known_by_forge_user() },
            rule(0, 1, Some(FORGE)),
            None,
        ),
        (
            "the playground's forge has no accounts",
            World { fake: true, ..World::known_by_forge_user() },
            rule(0, 1, None),
            Some(fake_words()),
        ),
    ];
    for (name, world, rule, expected) in rows {
        assert_eq!(world.judged(&rule), expected, "{name}");
    }
}
