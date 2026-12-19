//! A GitHub forge at domain level: the fake forge's Apps and the setup the world plays through the coordinator
//! (`temper_engine_domain_world::forge_setup`), without HTTP. A person pastes an App's key, accepts an installation
//! and reads the repositories it reaches, as the web pages' requests do.
use crate::D;
use jig_domain_contract::ops::{Act, Actor, Op};
use jig_domain_people as people;
use skein_fake_forge_domain::{self as fake, api as raw};
use skein_fake_forge_setup::FakeHost;
use skein_lib::{ReplyTo, Token};
use std::num::NonZeroU64;
use temper_engine_domain as engine;
use temper_engine_domain_forge as forge_top;
pub use temper_engine_domain_forge::{CreateStep, FirstState};
pub use temper_engine_domain_forge_setup::setup::Browser;
use temper_engine_domain_forge_setup::setup::Visit;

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
    /// Why the forge's last connect or replacement ended without connecting it, in the words the row shows.
    pub ended: Option<Box<[u8]>>,
    /// What an admin's connect that ended without connecting the forge tells the person to mend.
    pub stop: Option<forge_top::AdminStop>,
    /// The App a GitHub forge is connected as, where it holds one.
    pub app: Option<App>,
    /// The first repository the row names, where one was asked at set up.
    pub first: Option<FirstRow>,
}

/// The first repository a forge's row names, with how its making stands.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct FirstRow {
    /// The repository asked, "org/name".
    pub full: String,
    pub state: FirstState,
}

/// What GitHub tells a forge of one of its installations.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum InstallationChange {
    /// The App is uninstalled from the account.
    Uninstalled,
    /// The installation is suspended.
    Suspended,
    /// The installation's suspension is lifted.
    Unsuspended,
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

    /// GitHub changes the installation, and its App's forges hear of it.
    pub fn installation_changed(&mut self, installation: u64, change: InstallationChange) {
        match change {
            InstallationChange::Uninstalled => self.world.github_uninstall(installation),
            InstallationChange::Suspended => self.world.github_suspend(installation),
            InstallationChange::Unsuspended => self.world.github_unsuspend(installation),
        }
        self.run_until_quiet();
    }

    /// A person pastes the App's key to connect a new GitHub forge: its number, once the deployment is quiet.
    pub fn paste_app(&mut self, app: App) -> u16 {
        let forge = self.paste_key(None, app, app);
        assert!(
            matches!(self.forge(forge).connection, forge_top::Connection::Connected { .. }),
            "the paste connected the forge"
        );
        forge
    }

    /// A person replaces the key of the connected App on the forge by the key of `key_of`: the forge reconnects as the
    /// App with it, or keeps its connection with the reason on its row.
    pub fn replace_key(&mut self, forge: u16, key_of: App) {
        let carried = self.carry(key_of);
        let answer = self.apply(engine::Application::Forge(forge_top::Ask::Replace { forge }), Some(carried));
        assert!(
            matches!(answer, engine::ApplicationAnswer::Connect(forge_top::ConnectAnswer::Connecting)),
            "the replacement was taken: {answer:?}"
        );
    }

    /// Revoke the App's key on GitHub, and let the forges connected as it hear of it.
    pub fn revoke_key(&mut self, app: App) {
        self.world.github_revoke_key(app.id);
        self.run_until_quiet();
    }

    /// The pasted key of `key_of`, kept for a request to carry.
    fn carry(&mut self, key_of: App) -> jig_domain_core::Carried {
        let key = FakeHost::key(key_of.id);
        let pasted = temper_protocol_records::encode_pasted(&[(11, key.expose())]).expect("a pasted key");
        let (number, digest) = self.world.setup.carry(pasted.expose());
        jig_domain_core::Carried { number, digest }
    }

    /// A person pastes the key of `key_of` as `app`'s, on the forge they made (`forge`) or on a new one: the forge it
    /// was for, once the deployment is quiet. GitHub refuses the key of another App: the forge is left unconnected
    /// with its words.
    pub fn paste_key(&mut self, forge: Option<u16>, app: App, key_of: App) -> u16 {
        let carried = self.carry(key_of);
        let before = self.forge_numbers();
        let how = forge_top::How::GitHubApp { app: NonZeroU64::new(app.id).expect("an App id"), read_only: false };
        let making = forge.map_or(forge_top::Making::New(forge_top::ForgeAsk::GitHub), forge_top::Making::Kept);
        let ask = forge_top::Ask::Connect { forge: making, how };
        let answer = self.apply(engine::Application::Forge(ask), Some(carried));
        assert!(
            matches!(answer, engine::ApplicationAnswer::Connect(forge_top::ConnectAnswer::Connecting)),
            "the paste was taken: {answer:?}"
        );
        if let Some(forge) = forge {
            return forge;
        }
        let made: Vec<u16> = self.forge_numbers().into_iter().filter(|forge| !before.contains(forge)).collect();
        let [forge] = made.as_slice() else { panic!("one forge was made by the paste: {made:?}") };
        *forge
    }

    /// A person asks for the manifest page of a new GitHub forge and submits its form; GitHub makes the App `slug` of
    /// the account `owner` and redirects the browser back with its code, which converts into the App's records. The
    /// forge it made, once the deployment is quiet.
    pub fn make_app_by_manifest(&mut self, owner: u64, slug: &str) -> u16 {
        let before = self.forge_numbers();
        let how = forge_top::How::GitHubManifest { back: None };
        let ask = forge_top::Ask::Connect { forge: forge_top::Making::New(forge_top::ForgeAsk::GitHub), how };
        let engine::ApplicationAnswer::Connect(forge_top::ConnectAnswer::Link(link)) =
            self.apply(engine::Application::Forge(ask), None)
        else {
            panic!("the manifest's page link answers")
        };
        let made: Vec<u16> = self.forge_numbers().into_iter().filter(|forge| !before.contains(forge)).collect();
        let [forge] = made.as_slice() else { panic!("one forge was made by the manifest: {made:?}") };
        let state = state_of(&link);
        let page = self.browse(*forge, Visit::Page { state: state.clone() });
        assert!(matches!(page, Browser::Manifest(_)), "the page holds the manifest: {page:?}");
        let (_, code) = self.world.github_make_app(owner, slug.as_bytes());
        let back = self.browse(*forge, Visit::Redirect { state, code });
        assert!(
            matches!(&back, Browser::Location { status: 302, to } if skein_lib::bytes::find(to, b"/installations/new").is_some()),
            "GitHub's redirect goes on to the App's install page: {back:?}"
        );
        *forge
    }

    /// A person asks the forge for the link to install its App, leaving the browser to return to `back`: the link's
    /// state, which GitHub's setup URL carries back.
    pub fn install_link(&mut self, forge: u16, back: Option<&str>) -> Box<[u8]> {
        let ask = forge_top::Ask::Install { forge, back: back.map(|back| back.as_bytes().into()) };
        match self.apply(engine::Application::Forge(ask), None) {
            engine::ApplicationAnswer::Install(forge_top::InstallAnswer::Link(link)) => state_of(&link),
            other => panic!("install's answer: {other:?}"),
        }
    }

    /// GitHub sends the browser back to the forge's setup URL with the state of the link the person followed: after
    /// they installed the App as `installation`, or, with none, after an organization member's request, which is not
    /// an installation. What the browser is answered.
    pub fn visit_setup(&mut self, forge: u16, installation: Option<u64>, state: &[u8]) -> Browser {
        let installation = installation.map(|id| NonZeroU64::new(id).expect("an installation id"));
        let visit = Visit::Setup { installation, state: Some(state.into()), request: installation.is_none() };
        self.browse(forge, visit)
    }

    fn browse(&mut self, forge: u16, visit: Visit) -> Browser {
        let call = self.world.github_visit(forge, visit);
        self.run_until_quiet();
        self.world.github_browsed(call).expect("the browser was answered")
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
        ForgeView {
            connection: row.connection.clone(),
            installations: row.installations.to_vec(),
            ended: row.ended.clone(),
            stop: row.ended_stop,
            app: self.world.github_forge_app(number).map(|id| App { id }),
            first: row.first.as_ref().map(|first| FirstRow {
                full: format!("{}/{}", String::from_utf8_lossy(&first.org), String::from_utf8_lossy(&first.repository)),
                state: first.state,
            }),
        }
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
                    | forge_top::ReachableAnswer::Refused(
                        forge_top::ForgeRefusal::NotTaken | forge_top::ForgeRefusal::NotConnected,
                    ),
                ) => break,
                other => panic!("reachable's answer: {other:?}"),
            }
        }
        names
    }

    /// The person adopts the repository `full` ("owner/name") of the GitHub forge as the home of a new project of its
    /// own, as the first home of a project: the adoption's outcome, once the deployment is quiet. The project's
    /// number is `adopted_project`'s.
    pub fn adopt(&mut self, forge: u16, full: &str) -> forge_top::ApplicationOutcome {
        let (owner, name) = full.split_once('/').expect("an owner/name");
        let project = self.make_project(&format!("{owner}-{name}"));
        let outcome = self.adoption_of(forge, b"github.test", project, true, owner, name);
        if let forge_top::ApplicationOutcome::Adopted(row) = &outcome {
            self.world.github_credential(forge);
            self.adopted.insert(full.to_string(), project);
            self.repositories.push((full.to_string(), row.repository));
            // The person who pushes and the worker, as on the home repository; the installation gates only what the
            // engine calls.
            for (user, permission) in [(1, raw::Permission::Admin), (2, raw::Permission::Write)] {
                fake::grant(&mut self.world.fake, full.as_bytes(), user, permission);
            }
        }
        outcome
    }

    /// The project the adoption of the repository `full` ("owner/name") made for it.
    pub fn adopted_project(&self, full: &str) -> u32 {
        *self.adopted.get(full).unwrap_or_else(|| panic!("{full} is not adopted"))
    }

    /// A project of its own `name`, made by the owner: its number.
    pub(crate) fn make_project(&mut self, name: &str) -> u32 {
        let key = self.next_key();
        let before = self.world.web_replies.len();
        let op = Op::MakeProject { name: name.into(), policy: 1, maker: None };
        self.world.send(engine::Event::Party(engine::PartyInput::Act {
            act: Box::new(Act::one(
                Actor::Party {
                    reply: ReplyTo::new(Token::new(u64::from(key))),
                    sign_in: self.world.signed_in.expect("deployment owner signed in"),
                    key: [key; 16],
                },
                people::ApplicationScope::Deployment,
                op,
            )),
            carrying: None,
            models: Box::new([]),
            kinds: Box::new([]),
        }));
        for _ in 0..crate::TICKS {
            match self.world.web_replies.get(before) {
                Some(people::Reply::Outcome(people::Outcome::ProjectMade { project })) => return *project,
                Some(reply) => panic!("the project was not made: {reply:?}"),
                None => self.world.tick(),
            }
        }
        panic!("no project was made");
    }

    /// Whether the forge's row lists the repository `full` ("owner/name") as adopted.
    pub fn is_adopted(&mut self, forge: u16, full: &str) -> bool {
        !self.adopted_into(forge, full).is_empty()
    }

    /// The mark of the adopted repository `full`: what its calls now meet at once, as the installations gate them
    /// (`NotInstalled` once its account has no accepted installation, `Forbidden` while it is suspended), or none.
    pub fn adoption_mark(&mut self, forge: u16, full: &str) -> Option<skein_forge::api::Error> {
        assert!(self.is_adopted(forge, full), "{full} is adopted");
        self.world.github_gated(forge, full.as_bytes())
    }

    pub(crate) fn forge_numbers(&mut self) -> Vec<u16> {
        self.world.root.forges().rows.iter().map(|row| row.number).collect()
    }

    /// A deployment-wide request of the owner, and the answer it was last given once the deployment is quiet.
    pub(crate) fn apply(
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
        match self.world.setup.answers.iter().rev().find(|(to, _)| *to == reply) {
            Some((_, answer)) => answer.clone(),
            None => panic!("no answer to request {key}"),
        }
    }
}

/// What follows `state=` in a link.
fn state_of(link: &[u8]) -> Box<[u8]> {
    let at = skein_lib::bytes::find(link, b"state=").expect("a link with a state") + b"state=".len();
    link[at..].into()
}
