//! A person's dismissals, as their pages keep them: a fact asked to be kept, the answer the root gives, and the
//! document of facts a page of theirs watches.
use crate::{D, Key, Record, link::Person, people};
use jig_domain_core::documents::{Watched, Window};
use skein_lib::{ReplyTo, Token};
use temper_engine_domain as engine;
use temper_engine_domain_forge as forge_top;

pub use forge_top::{DismissAnswer, PersonFact};

/// The fact only older rows keep: a new dismissal of it is refused.
#[must_use]
pub fn legacy_fact() -> PersonFact {
    let subject = temper_protocol_reaches::Subject::Kind(temper_protocol_reaches::Kind::Tests);
    PersonFact::KeepAsking { project: PROJECT, subject, at: 10 }
}

/// The forge the dismissals are kept by.
const FORGE: u16 = 1;
/// The seed project, where a dismissal is asked.
const PROJECT: u32 = 1;

/// What the person sees of a dismissal they asked.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Dismissed {
    /// The root answered it.
    Answered(DismissAnswer),
    /// The root refused the person before it reached the forge, for the role they hold in the project.
    RoleRefused { held: Option<people::Role> },
}

/// A page's watch of the person's dismissals.
#[derive(Clone, Copy, Debug)]
pub struct DismissalWatch(Token);

impl D {
    /// The person asks to keep `what` dismissed in the seed project: what they see, once the deployment is quiet.
    pub fn dismiss(&mut self, person: Person, what: PersonFact) -> Dismissed {
        let key = self.next_key();
        let reply = Token::new(u64::from(key));
        let replies = self.world.web_replies.len();
        let answers = self.world.setup.answers.len();
        self.world.send(engine::Event::Party(engine::PartyInput::Application {
            scope: people::ApplicationScope::Project(PROJECT),
            reply_to: ReplyTo::new(reply),
            sign_in: person.sign_in,
            key: [key; 16],
            digest: [key; 32],
            carried: None,
            request: engine::Application::Dismiss { what },
        }));
        self.run_until_quiet();
        if let Some((_, engine::ApplicationAnswer::Dismiss(answer))) =
            self.world.setup.answers[answers..].iter().find(|(to, _)| *to == reply)
        {
            return Dismissed::Answered(*answer);
        }
        match self.world.web_replies[replies..].last() {
            Some(people::Reply::Outcome(outcome)) => match outcome.refusal().map(|refused| &refused.why) {
                Some(people::Why::Refusal(people::Refusal::Role { held })) => Dismissed::RoleRefused { held: *held },
                _ => panic!("a dismissal's outcome: {outcome:?}"),
            },
            other => panic!("no answer to the dismissal {key}: {other:?}"),
        }
    }

    /// The dismissals the store keeps, as (party, fact) in key order.
    #[must_use]
    pub fn kept_dismissals(&self) -> Vec<(u64, PersonFact)> {
        self.world
            .store
            .rows
            .iter()
            .filter_map(|(key, record)| match (key, record) {
                (Key::Forge(forge_top::Key::Dismissed { .. }), Record::Forge { row }) => match row.as_ref() {
                    forge_top::Stored::Dismissed { party, what } => Some((*party, *what)),
                    _ => None,
                },
                _ => None,
            })
            .collect()
    }

    /// A page of the person's opens the document of their dismissals.
    pub fn watch_dismissals(&mut self, person: Person) -> DismissalWatch {
        let key = self.next_key();
        let watcher = Token::new(u64::from(key) + 1_000);
        let rows = self.world.env.limits.documents.rows;
        self.world.send(engine::Event::Party(engine::PartyInput::Watch {
            watcher,
            sign_in: person.sign_in,
            subject: Watched::Application {
                scope: people::ApplicationScope::Own,
                connector: FORGE,
                subject: Token::new(forge_top::DISMISSED_SUBJECT),
            },
            window: Window { rows, after: None },
        }));
        self.run_until_quiet();
        DismissalWatch(watcher)
    }

    /// The facts the watch was last given, once the page has taken what it was given before and there is a
    /// document.
    pub fn dismissals_seen(&mut self, watch: DismissalWatch) -> Vec<PersonFact> {
        self.world.send(engine::Event::Party(engine::PartyInput::Delivered { watcher: watch.0 }));
        self.run_until_quiet();
        let seen = self.world.oracle_documents.iter().rev().find_map(|(watcher, document)| match document {
            forge_top::Document::Dismissals(rows) if *watcher == watch.0 => Some(rows.to_vec()),
            _ => None,
        });
        seen.unwrap_or_else(|| panic!("no dismissals were delivered to the watch {:?}", watch.0))
    }
}
