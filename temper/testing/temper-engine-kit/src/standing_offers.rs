//! A person's standing offers, as their offers page watches them, and the attendance they give a chat by being at
//! its page: the offers of an attended chat are marked.
use crate::{D, link::Person, people};
use jig_domain_core::documents::{Watched, Window};
use skein_lib::Token;
use temper_engine_domain as engine;
use temper_engine_domain_forge as forge_top;

/// The forge the offers are kept by.
const FORGE: u16 = 1;

/// A standing offer in a person's offers list.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct StandingLine {
    pub chat: u64,
    pub number: u32,
    /// The exit the offer hands in by: `land`, `change`.
    pub way: Option<String>,
    pub title: String,
    /// What accepting it does, in the words the page shows.
    pub prompt: Option<String>,
    /// Whether the person is at the chat's page now.
    pub attended: bool,
}

/// A page's watch of the person's standing offers.
#[derive(Clone, Copy, Debug)]
pub struct OffersWatch(Token);

impl D {
    /// The person is at the chat's page, or leaves it where `leave` is set: whether the root took them for the
    /// chat's own person, as it does for no other and for no task that holds no copy.
    pub fn attend(&mut self, person: Person, chat: u64, leave: bool) -> bool {
        let key = self.next_key();
        let owner = self.world.signed_in.replace(person.sign_in);
        let application = engine::Application::Attend(forge_top::Attend { chat, leave });
        let answer =
            temper_engine_domain_world::starting::application(&mut self.world, key, u64::from(key), application);
        self.world.signed_in = owner;
        let engine::ApplicationAnswer::Attend(answer) = answer else { panic!("the attend was answered: {answer:?}") };
        self.run_until_quiet();
        answer == forge_top::AttendAnswer::Attended
    }

    /// Whether the chat's own page, as the chat's person reads it, shows them at the page.
    pub fn chat_attended(&mut self, chat: u64) -> bool {
        let project = self.projects.get(&chat).copied().unwrap_or(crate::palette::HOME);
        self.world.party_copy(project, chat).is_some_and(|view| view.attended)
    }

    /// A page of the person's opens their standing offers.
    pub fn watch_offers(&mut self, person: Person) -> OffersWatch {
        let key = self.next_key();
        let watcher = Token::new(u64::from(key) + 3_000);
        self.world.send(engine::Event::Party(engine::PartyInput::Watch {
            watcher,
            sign_in: person.sign_in,
            subject: Watched::Application {
                scope: people::ApplicationScope::Own,
                connector: FORGE,
                subject: Token::new(forge_top::OFFERS_SUBJECT),
            },
            window: Window { rows: 1, after: None },
        }));
        self.run_until_quiet();
        OffersWatch(watcher)
    }

    /// The offers the watch was last given, once the page has taken what it was given before.
    pub fn offers_seen(&mut self, watch: OffersWatch) -> Vec<StandingLine> {
        self.world.send(engine::Event::Party(engine::PartyInput::Delivered { watcher: watch.0 }));
        self.run_until_quiet();
        let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
        let seen = self.world.oracle_documents.iter().rev().find_map(|(watcher, document)| match document {
            forge_top::Document::Offers(offers) if *watcher == watch.0 => Some(
                offers
                    .rows
                    .iter()
                    .map(|row| StandingLine {
                        chat: row.chat,
                        number: row.number,
                        way: row.way.as_deref().map(text),
                        title: text(&row.title),
                        prompt: row.prompt.as_deref().map(text),
                        attended: row.attended,
                    })
                    .collect(),
            ),
            _ => None,
        });
        seen.unwrap_or_else(|| panic!("no offers were delivered to the watch {:?}", watch.0))
    }
}
