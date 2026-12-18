//! A person links their forge account, as the web pages ask it: the root's `LinkClient` and `LinkAccount`
//! requests over the domain world's forge (`temper_engine_domain_world::link`), without HTTP.
use crate::{D, Key, Record, people};
use skein_lib::{ReplyTo, Token};
use temper_engine_domain as engine;
use temper_engine_domain_forge as forge_top;
use temper_engine_domain_world::forge_routes::Until;

pub use forge_top::{LinkAccountAnswer, LinkRefusal};

/// A person signed in to the deployment: their session, and the party the root knows them as.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Person {
    pub(crate) sign_in: u64,
    /// The party number the forge's links are kept by.
    pub party: u64,
}

impl D {
    /// The deployment's owner, signed in.
    pub fn owner(&mut self) -> Person {
        let sign_in = self.world.signed_in.expect("deployment owner signed in");
        Person { sign_in, party: self.party_of(sign_in) }
    }

    /// A person with no role signs in, named `login` by the identity provider; the owner stays the deployment's
    /// signed-in session.
    pub fn sign_in_person(&mut self, login: &str) -> Person {
        let owner = self.world.signed_in.take();
        let key = self.next_key();
        self.world.send(engine::Event::Party(engine::PartyInput::SignedIn {
            until: None,
            held: None,
            reply_to: ReplyTo::new(Token::new(u64::from(key))),
            identity: people::Identity {
                key: people::IdentityKey { provider: 3, subject: login.as_bytes().into() },
                login: login.as_bytes().into(),
                name: login.as_bytes().into(),
            },
        }));
        self.world.until(Until::SignedIn);
        let sign_in = std::mem::replace(&mut self.world.signed_in, owner).expect("the person's session");
        Person { sign_in, party: self.party_of(sign_in) }
    }

    pub(crate) fn party_of(&self, sign_in: u64) -> u64 {
        let key = Key::Core(jig_domain_core::Key::People(people::Key::SignIn(sign_in)));
        let Some(Record::Core(jig_domain_core::Record::People(people::Stored::SignIn { person, .. }))) =
            self.world.store.rows.get(&key)
        else {
            panic!("a durable session {sign_in}")
        };
        *person
    }

    /// The forge is kept as a record of its own, with the browser address `web` its link pages need: a forge the
    /// deployment is configured with has none, and offers no link.
    pub fn forge_web(&mut self, forge: u16, web: &str) {
        assert!(self.world.root.forge_record(forge).is_none(), "a configured forge has no record yet");
        let record = forge_top::ForgeRecord {
            link_client: None,
            number: forge,
            kind: forge_top::Kind::Forgejo,
            mode: forge_top::Mode::Connected,
            state: forge_top::ForgeState::Kept,
            place: forge_top::Place {
                api: forge_top::Address { host: b"api.forgejo.test".as_slice().into(), port: 443, tls: None },
                git: b"forgejo.test".as_slice().into(),
                web: Some(web.as_bytes().into()),
            },
            read_only: false,
            bot: forge_top::Bot { login: b"bot".as_slice().into(), name: Box::new([]), email: Box::new([]) },
            asked: false,
            first: None,
            git_program: None,
            person: None,
        };
        let row = Box::new(forge_top::Stored::Forge(record));
        self.world.store.seed(Box::new([Record::Forge { row }]), Box::new([]));
        self.world.restart_same();
        crate::hello(&mut self.world, self.spend, self.closing);
        self.run_until_quiet();
    }

    /// The owner keeps the OAuth client the forge's link pages go by: the answer they see.
    pub fn keep_link_client(&mut self, forge: u16, client: &str) -> LinkAccountAnswer {
        let owner = self.owner();
        let ask = forge_top::Ask::LinkClient { forge, client: Some(client.as_bytes().into()) };
        self.ask_link(owner, engine::Application::Forge(ask))
    }

    /// The person links their account on the forge to its user `user`, as the web pages do: start, authorize on
    /// the forge as that user, finish. The answer they see.
    pub fn link_forge_account(&mut self, person: Person, forge: u16, user: u64) -> LinkAccountAnswer {
        let start =
            self.ask_link(person, engine::Application::LinkAccount(forge_top::LinkAccount { forge, code: None }));
        let LinkAccountAnswer::Link(address) = start else { panic!("the start gives the forge's address: {start:?}") };
        let place = self.world.root.forge_record(forge).and_then(|record| record.place.web.clone());
        assert!(
            place.is_some_and(|web| address.0.starts_with(&web)),
            "the address is on the forge's pages: {address:?}"
        );
        let code = self.authorize(person, forge, user);
        self.finish_link(person, forge, &code)
    }

    /// The person authorizes temper on the forge as its user `user`: the code the forge gives them to bring back.
    pub fn authorize(&mut self, person: Person, forge: u16, user: u64) -> String {
        let code = self.world.authorize(person.party, forge, user);
        String::from_utf8(code.into_vec()).expect("a code is text")
    }

    /// The person returns from the forge with `code`, one it never gave them or one already used: the answer they
    /// see.
    pub fn finish_link(&mut self, person: Person, forge: u16, code: &str) -> LinkAccountAnswer {
        let call = forge_top::LinkAccount { forge, code: Some(code.as_bytes().into()) };
        self.ask_link(person, engine::Application::LinkAccount(call))
    }

    /// Who is linked to whom on the forge, as the root keeps it: (person, user) in person order.
    #[must_use]
    pub fn linked(&self, forge: u16) -> Vec<(u64, u64)> {
        let mut linked: Vec<(u64, u64)> = self
            .world
            .store
            .rows
            .values()
            .filter_map(|row| {
                let Record::Forge { row } = row else { return None };
                let forge_top::Stored::PersonLink(link) = row.as_ref() else { return None };
                (link.forge == forge).then_some((link.person, link.user))
            })
            .collect();
        linked.sort_unstable();
        linked
    }

    /// A request of the person's own session, and the link answer it was given once the deployment is quiet.
    fn ask_link(&mut self, person: Person, request: engine::Application) -> LinkAccountAnswer {
        let key = self.next_key();
        let reply = Token::new(u64::from(key));
        let scope = match request {
            engine::Application::LinkAccount(_) => people::ApplicationScope::Own,
            _ => people::ApplicationScope::Deployment,
        };
        self.world.send(engine::Event::Party(engine::PartyInput::Application {
            scope,
            reply_to: ReplyTo::new(reply),
            sign_in: person.sign_in,
            key: [key; 16],
            digest: [key; 32],
            carried: None,
            request,
        }));
        self.run_until_quiet();
        match self.world.link_answers.iter().rev().find(|(to, _)| *to == reply) {
            Some((_, answer)) => answer.clone(),
            None => panic!("no link answer to request {key}"),
        }
    }
}
