//! A GitHub forge at domain level: the fake forge's Apps and the setup the world plays through the coordinator
//! (`temper_engine_domain_world::github_setup`), without HTTP. A person pastes an App's key, accepts an installation
//! and reads the repositories it reaches, as the web pages' requests do.
use crate::D;
use jig_domain_people as people;
use skein_fake_forge_setup::FakeHost;
use skein_lib::{ReplyTo, Token};
use std::num::NonZeroU64;
use temper_engine_domain as engine;
use temper_engine_domain_forge as forge_top;

/// An App made on the fake GitHub.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct App {
    pub id: u64,
}

/// A forge as the root shows it: its connection and the installations it knows.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ForgeView {
    pub connection: forge_top::Connection,
    /// By installation id, as the forge's row lists them.
    pub installations: Vec<(u64, forge_top::Installation)>,
}

impl D {
    /// An account of the fake GitHub (a user, not an organization). Apps are enabled with the first.
    pub fn github_account(&mut self, login: &str) -> u64 {
        self.world.github_account(login.as_bytes())
    }

    /// An App `slug` of the account `owner`, as made on GitHub (its manifest's conversion is not played).
    pub fn github_app(&mut self, owner: u64, slug: &str) -> App {
        App { id: self.world.github_app(owner, slug.as_bytes()) }
    }

    /// A repository `name` of the account `owner_login`: its id on the fake GitHub.
    pub fn github_repository(&mut self, owner_login: &str, name: &str) -> u32 {
        self.world.github_repository(owner_login.as_bytes(), name.as_bytes())
    }

    /// Install the App on the account, reaching the listed repositories: the installation's id.
    pub fn install(&mut self, app: App, account: u64, repositories: &[u32]) -> u64 {
        let id = self.world.github_install(app.id, account, repositories);
        self.run_until_quiet();
        id
    }

    /// Suspend the installation, and let its App's forges hear of it.
    pub fn suspend(&mut self, installation: u64) {
        self.world.github_suspend(installation);
        self.run_until_quiet();
    }

    /// A person pastes the App's key to connect a new GitHub forge: its number, once the deployment is quiet.
    pub fn paste_app(&mut self, app: App) -> u16 {
        let key = FakeHost::key(app.id);
        let pasted = temper_protocol_records::encode_pasted(&[(11, key.expose())]).expect("a pasted key");
        let (number, digest) = self.world.github.carry(pasted.expose());
        let before = self.forge_numbers();
        let how = forge_top::How::GitHubApp { app: NonZeroU64::new(app.id).expect("an App id"), read_only: false };
        let ask = forge_top::Ask::Connect { forge: forge_top::Making::New(forge_top::ForgeAsk::GitHub), how };
        let carried = Some(jig_domain_core::Carried { number, digest });
        let answer = self.apply(engine::Application::Forge(ask), carried);
        assert!(
            matches!(answer, engine::ApplicationAnswer::Connect(forge_top::ConnectAnswer::Connecting)),
            "the paste was taken: {answer:?}"
        );
        let made: Vec<u16> = self.forge_numbers().into_iter().filter(|forge| !before.contains(forge)).collect();
        let [forge] = made.as_slice() else { panic!("one forge was made by the paste: {made:?}") };
        *forge
    }

    /// The owner accepts the installation on the forge: the answer.
    pub fn accept(&mut self, forge: u16, installation: u64) -> forge_top::AcceptAnswer {
        let installation = NonZeroU64::new(installation).expect("an installation id");
        let ask = forge_top::Ask::Accept { forge, installation };
        match self.apply(engine::Application::Forge(ask), None) {
            engine::ApplicationAnswer::Accept(answer) => answer,
            other => panic!("accept's answer: {other:?}"),
        }
    }

    /// The forge's row as the root shows it.
    pub fn forge(&mut self, number: u16) -> ForgeView {
        let forges = self.world.root.forges();
        let row = forges.rows.iter().find(|row| row.number == number).unwrap_or_else(|| panic!("no forge {number}"));
        ForgeView { connection: row.connection.clone(), installations: row.installations.to_vec() }
    }

    /// The names of the repositories the installation reaches, as the picker lists them, page after page. An
    /// installation the root or the forge refuses to read (a suspended one) lists none.
    pub fn reachable(&mut self, forge: u16, installation: u64) -> Vec<Box<[u8]>> {
        let mut names = Vec::new();
        for page in 1.. {
            let ask = forge_top::Ask::Reachable { forge, installation: Some(installation), page };
            match self.apply(engine::Application::Forge(ask), None) {
                engine::ApplicationAnswer::Reachable(forge_top::ReachableAnswer::Page(read)) => {
                    names.extend(read.rows.iter().map(|row| row.name.clone()));
                    if !read.more {
                        break;
                    }
                }
                // The root takes no read of a suspended installation, and the forge may refuse one it cannot read.
                engine::ApplicationAnswer::Reachable(
                    forge_top::ReachableAnswer::ForgeRefused(_)
                    | forge_top::ReachableAnswer::Refused(forge_top::ForgeRefusal::NotTaken),
                ) => break,
                other => panic!("reachable's answer: {other:?}"),
            }
        }
        names
    }

    fn forge_numbers(&mut self) -> Vec<u16> {
        self.world.root.forges().rows.iter().map(|row| row.number).collect()
    }

    /// A deployment-wide request of the owner, and the answer it was last given once the deployment is quiet.
    fn apply(
        &mut self,
        request: engine::Application,
        carried: Option<jig_domain_core::Carried>,
    ) -> engine::ApplicationAnswer {
        let key = self.next_key();
        let reply = Token::new(u64::from(key));
        self.world.send(engine::Event::Party(engine::PartyInput::Application {
            scope: people::ApplicationScope::Deployment,
            reply_to: ReplyTo::new(reply),
            sign_in: self.world.signed_in.expect("deployment owner signed in"),
            key: [key; 16],
            digest: [key; 32],
            carried,
            request,
        }));
        self.run_until_quiet();
        match self.world.github.answers.iter().rev().find(|(to, _)| *to == reply) {
            Some((_, answer)) => answer.clone(),
            None => panic!("no answer to request {key}"),
        }
    }
}
