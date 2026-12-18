//! Who may approve a change: the roles the owner gives people, the rule that counts their approvals, a person's
//! request for changes on a pull, and the approvals a person is waited on for.
use crate::{D, Key, Record, link::Person, people};
use jig_domain_contract::ops::{Act as Acting, Actor, Op};
use jig_domain_core::documents::{Watched, Window};
use skein_fake_forge_domain::{self as fake, api as raw};
use skein_lib::{ReplyTo, Token};
use temper_engine_domain as engine;
use temper_engine_domain_forge::{self as forge_top, settings};
use temper_engine_domain_world::kinds;

/// The seed project.
const PROJECT: u32 = 1;
/// The forge the pages of approvals watch.
const FORGE: u16 = 1;

/// An approval a change waits for, as a person's page of approvals shows its row.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Awaiting {
    /// The change waiting.
    pub task: u64,
    /// Its pull.
    pub pull: u64,
    /// The approvals its rule asks.
    pub required: u32,
    /// The approvals that count so far.
    pub counted: u32,
    /// Whether the person's own review at the head would count.
    pub yours_counts: bool,
}

impl D {
    /// The owner gives the person `role` in the seed project, as the roles page does: the other holdings stay.
    pub fn give_role(&mut self, person: Person, role: people::Role) {
        let key = Key::Core(jig_domain_core::Key::People(people::Key::Roles(PROJECT)));
        let mut holdings = match self.world.store.rows.get(&key) {
            Some(Record::Core(jig_domain_core::Record::People(people::Stored::Roles { holdings, .. }))) => {
                holdings.to_vec()
            }
            _ => Vec::new(),
        };
        holdings.retain(|holding| holding.person != person.party);
        holdings.push(people::Holding { person: person.party, role });
        let key = self.next_key();
        let owner = self.world.signed_in.expect("deployment owner signed in");
        self.world.send(engine::Event::Party(engine::PartyInput::Act {
            act: Box::new(Acting::one(
                Actor::Party { reply: ReplyTo::new(Token::new(u64::from(key))), sign_in: owner, key: [key; 16] },
                people::ApplicationScope::Project(PROJECT),
                Op::SetRoles { holdings: holdings.into() },
            )),
            carrying: None,
            models: Box::new([]),
            kinds: Box::new([]),
        }));
        self.run_until_quiet();
    }

    /// The owner asks every landing of the project to wait for `distinct` approvals of people holding the role
    /// numbered `role` (0 is the owner's): whether the root took the rule.
    pub fn require_approvals(&mut self, role: u32, distinct: u32) -> bool {
        let owner = self.world.signed_in.expect("deployment owner signed in");
        let key = self.next_key();
        let revision = kinds::revision(&self.world.store.rows);
        let landing = settings::Value::Rule(settings::LandingRule {
            sets: Box::new([]),
            pattern: forge_top::GatePattern {
                segments: Box::new([b"forge".as_slice().into()]),
                last: forge_top::GateLast::Open(Box::new([])),
            },
            enforce: true,
            ci: true,
            up_to_date: true,
            pull_request: true,
            gates: Box::new([settings::RuleGate {
                number: 1,
                blocking: true,
                freshness: forge_top::JudgeFreshness::Clean,
            }]),
            approvals: Box::new([settings::RuleApproval {
                role,
                people: distinct,
                freshness: forge_top::JudgeFreshness::Clean,
            }]),
        });
        let item = kinds::item(PROJECT, 0, 1, &landing);
        self.world.send(kinds::change(owner, revision, key, Box::new([item])));
        self.run_until_quiet();
        kinds::revision(&self.world.store.rows) == revision + 1
    }

    /// The forge user asks changes of the pull in `words`, and the deployment hears of it.
    pub fn request_changes(&mut self, pull: u64, user: u64, words: &str) {
        let world = &mut self.world;
        fake::grant(&mut world.fake, b"org/repo", user, raw::Permission::Write);
        let review = raw::Write::Review {
            number: pull,
            verdict: Some(raw::Verdict::RequestChanges),
            body: words.as_bytes().into(),
        };
        assert!(matches!(world.external(user, raw::Op::Write(review)), raw::Answer::Reviewed(_)));
        let change = skein_forge::api::Change::Item(pull);
        let hint = skein_forge::api::Hint { repository: temper_engine_forge_world::REPO, change, key: None };
        world.send(engine::Event::Forge(Box::new(forge_top::Event::Hint { hint })));
        self.run_until_quiet();
    }

    /// The approvals the person is waited on for, as their page of approvals lists them: changes whose rule
    /// still lacks approvals.
    pub fn approvals_awaited(&mut self, person: Person) -> Vec<Awaiting> {
        let key = self.next_key();
        let watcher = Token::new(u64::from(key) + 1_000);
        let rows = self.world.env.limits.documents.rows;
        self.world.send(engine::Event::Party(engine::PartyInput::Watch {
            watcher,
            sign_in: person.sign_in,
            subject: Watched::Application {
                scope: people::ApplicationScope::Own,
                connector: FORGE,
                subject: Token::new(engine::APPROVALS_SUBJECT),
            },
            window: Window { rows, after: None },
        }));
        self.run_until_quiet();
        let Some((_, approvals)) = self.world.approvals.iter().rev().find(|(token, _)| *token == watcher) else {
            panic!("no approvals were delivered to the person's page")
        };
        approvals
            .rows
            .iter()
            .map(|row| Awaiting {
                task: row.task,
                pull: row.pull,
                required: row.required,
                counted: row.counted,
                yours_counts: row.yours == engine::YourReview::Counts,
            })
            .collect()
    }
}
