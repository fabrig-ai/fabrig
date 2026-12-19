//! A project's second repository on the home forge: its owner adopts it beside the home, and changes are made in
//! it as they are in the home one.
use crate::D;
use crate::palette::{Ask, HOME, Starts, Way};
use jig_domain_people as people;
use skein_lib::{ReplyTo, Token};
use temper_engine_domain as engine;
use temper_engine_domain_forge as forge_top;
use temper_engine_domain_world::starting;
use temper_engine_forge_world as forge_world;

/// The second repository the forge holds when a deployment is made with `StoryLimits::across`.
const LIBRARY: (&[u8], &[u8]) = (b"org", b"lib");

impl D {
    /// The owner adopts `org/lib`, the forge's second repository, into the home project beside its home, and CI
    /// judges its heads as it does the home's. The deployment must be made with `StoryLimits::across`.
    pub fn adopt_library(&mut self) {
        let key = self.next_key();
        self.world.adopted.clear();
        self.world.send(engine::Event::Party(engine::PartyInput::Application {
            scope: people::ApplicationScope::Project(HOME),
            reply_to: ReplyTo::new(Token::new(u64::from(key))),
            sign_in: self.world.signed_in.expect("deployment owner signed in"),
            key: [key; 16],
            digest: [key; 32],
            carried: None,
            request: engine::Application::Forge(forge_top::Ask::Adopt(forge_top::Adoption {
                project: HOME,
                home: false,
                forge: forge_world::REPO.forge,
                host: b"forge.example".as_slice().into(),
                owner: LIBRARY.0.into(),
                name: LIBRARY.1.into(),
                prefix: b"temper/".as_slice().into(),
                role: forge_top::Role::Owned,
                landing: b"main".as_slice().into(),
                ci: true,
                checks: Box::new([]),
            })),
        }));
        self.run_until_quiet();
        let [forge_top::ApplicationOutcome::Adopted(row)] = self.world.adopted.as_slice() else {
            panic!("the library is adopted: {:?}", self.world.adopted)
        };
        self.repositories.push(("org/lib".to_string(), row.repository));
    }

    /// Start work in a way, as `work` does, in the repository `repository` ("owner/name") of the home project.
    pub fn work_in(&mut self, repository: &str, way: &Way, mut ask: Ask) -> u64 {
        let Starts::StartWork { way: name } = way.starts else { panic!("a chat is made in no repository") };
        let (owner, name_of) = repository.split_once('/').expect("an owner/name");
        let key = self.next_key();
        let mut call = starting::call(Some(name.as_bytes()));
        call.project = ask.project.unwrap_or(HOME);
        call.words = std::mem::take(&mut ask.words);
        call.after = std::mem::take(&mut ask.after).into();
        call.repository =
            Some(forge_top::DraftRepository { owner: owner.as_bytes().into(), name: name_of.as_bytes().into() });
        if let Some(budget) = ask.budget {
            call.values.budget = Some(jig_domain_tasks::TemplateBudget::Amount(budget));
        }
        let answer = starting::start(&mut self.world, key, call);
        self.settle(way, answer, ask)
    }
}
