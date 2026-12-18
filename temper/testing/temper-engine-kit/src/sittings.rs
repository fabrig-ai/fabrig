//! A person's sittings at the home's status: what their looks keep, as the status document shows it to them, and
//! the project owner's switch for the status agent as a person without a deployment role makes it.
use crate::D;
use crate::link::Person;
use crate::palette::HOME;
use skein_lib::{ReplyTo, Token};
use temper_engine_domain as engine;
use temper_engine_domain_forge as forge_top;
use temper_engine_domain_world::kinds;

/// The status document's sitting counts, as one person's page shows them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Sitting {
    /// When the person's previous sitting last looked, in nanoseconds: none at their first.
    pub previous: Option<u64>,
    /// The pieces of work landed anywhere.
    pub landed: u64,
    /// The pieces landed anywhere at the previous sitting's last look.
    pub seen: u64,
    /// The pieces landed in main.
    pub main: u64,
    /// The pieces landed in main at the previous sitting's last look.
    pub seen_main: u64,
}

impl D {
    /// The owner's sitting, as their status document shows it.
    pub fn sitting(&mut self) -> Sitting {
        let owner = self.owner();
        self.sitting_of(owner)
    }

    /// The person's sitting, as their status document shows it.
    pub fn sitting_of(&mut self, person: Person) -> Sitting {
        let Some(forge_top::Document::Status(view)) =
            self.world.oracle_document(person.sign_in, HOME, forge_top::status_subject(HOME))
        else {
            panic!("the home has no status document for {person:?}")
        };
        Sitting {
            previous: view.previous.map(skein_lib::Wall::as_nanos),
            landed: view.landed,
            seen: view.seen,
            main: view.main,
            seen_main: view.seen_main,
        }
    }

    /// Whether the status agent's runs are on, as the person's status document says: none where they may not read
    /// the document.
    pub fn status_agent_for(&mut self, person: Person) -> Option<bool> {
        match self.world.oracle_document(person.sign_in, HOME, forge_top::status_subject(HOME)) {
            Some(forge_top::Document::Status(view)) => Some(view.status_agent),
            _ => None,
        }
    }

    /// The person looks at the home's status page, and a run it starts goes on to its end.
    pub fn look_as(&mut self, person: Person) {
        let key = self.next_key();
        self.world.send(engine::Event::Party(engine::PartyInput::Application {
            reply_to: ReplyTo::new(Token::new(u64::from(key))),
            sign_in: person.sign_in,
            key: [key; 16],
            scope: jig_domain_contract::requests::ApplicationScope::Project(HOME),
            digest: [key; 32],
            carried: None,
            request: engine::Application::Looked { project: HOME, act: forge_top::LookAct::Look },
        }));
        self.run_until_quiet();
    }

    /// The person turns the status agent's runs on for the home, as the project's settings let its owner: the
    /// refusal comes back as words.
    ///
    /// # Errors
    /// The words the change was refused in.
    pub fn try_enable_status_agent_as(&mut self, person: Person) -> Result<(), String> {
        let key = self.next_key();
        let revision = kinds::revision(&self.world.store.rows);
        self.world.send(kinds::change(person.sign_in, revision, key, Box::new([kinds::status_agent_on(HOME)])));
        self.run_until_quiet();
        if kinds::revision(&self.world.store.rows) == revision + 1 {
            Ok(())
        } else {
            Err(format!("{:?}", self.world.web_replies.last()))
        }
    }
}
