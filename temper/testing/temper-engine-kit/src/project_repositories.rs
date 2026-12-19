//! The repositories of one project, at domain level: a second repository adopted into a project that has its home,
//! and a first repository the forge made at set up adopted by the first-home request, each as the person's pages ask
//! it.
use crate::making::HOST;
use crate::{D, people};
use skein_lib::{ReplyTo, Token};
use temper_engine_domain as engine;
use temper_engine_domain_forge as forge_top;

impl D {
    /// A project of its own, made by the owner, named `name`: its number.
    pub fn project_named(&mut self, name: &str) -> u32 {
        self.make_project(name)
    }

    /// A person adopts the repository `owner`/`name` of the managed Forgejo into the project `project`, as its home or
    /// not: the answer they see, once the deployment is quiet.
    pub fn adopt_forgejo_into(
        &mut self,
        forge: u16,
        project: u32,
        owner: &str,
        name: &str,
        home: bool,
    ) -> forge_top::ApplicationOutcome {
        self.adoption_of(forge, HOST, project, home, owner, name)
    }

    /// The person's adoption of the repository `owner`/`name` of the forge at `host` into the project `project`, as
    /// its home or not: the outcome, once the deployment is quiet.
    pub(crate) fn adoption_of(
        &mut self,
        forge: u16,
        host: &[u8],
        project: u32,
        home: bool,
        owner: &str,
        name: &str,
    ) -> forge_top::ApplicationOutcome {
        let request = forge_top::Adoption {
            project,
            home,
            forge,
            host: Box::from(host),
            owner: owner.as_bytes().into(),
            name: name.as_bytes().into(),
            prefix: format!("{owner}/").into_bytes().into(),
            role: forge_top::Role::Owned,
            landing: Box::from(&b"main"[..]),
            ci: true,
            checks: Box::new([]),
        };
        self.adoption_asked(project, forge_top::Ask::Adopt(request))
    }

    /// A person's first home for a new project of its own is the first repository `org`/`name` the forge made at set
    /// up: the project, and the answer they see, once the deployment is quiet.
    pub fn adopt_first_made(&mut self, forge: u16, org: &str, name: &str) -> (u32, forge_top::ApplicationOutcome) {
        let project = self.make_project(&format!("{org}-{name}"));
        let first = forge_top::AdoptFirst {
            project,
            forge,
            host: Box::from(HOST),
            owner: org.as_bytes().into(),
            name: name.as_bytes().into(),
            source: forge_top::FirstSource::Made,
        };
        (project, self.adoption_asked(project, forge_top::Ask::AdoptFirst(first)))
    }

    fn adoption_asked(&mut self, project: u32, ask: forge_top::Ask) -> forge_top::ApplicationOutcome {
        let key = self.next_key();
        self.world.adopted.clear();
        self.world.send(engine::Event::Party(engine::PartyInput::Application {
            scope: people::ApplicationScope::Project(project),
            reply_to: ReplyTo::new(Token::new(u64::from(key))),
            sign_in: self.world.signed_in.expect("deployment owner signed in"),
            key: [key; 16],
            digest: [key; 32],
            carried: None,
            request: engine::Application::Forge(ask),
        }));
        self.run_until_quiet();
        self.world.adopted.last().cloned().expect("an outcome of the adoption")
    }

    /// The projects the forge's row lists the repository `full` ("owner/name") as adopted into, one for each record.
    pub fn adopted_into(&mut self, forge: u16, full: &str) -> Vec<u32> {
        let (owner, name) = full.split_once('/').expect("an owner/name");
        let view = self.world.root.forges();
        let row = view.rows.iter().find(|row| row.number == forge).unwrap_or_else(|| panic!("no forge {forge}"));
        row.repositories
            .iter()
            .filter(|adopted| adopted.owner.as_ref() == owner.as_bytes() && adopted.name.as_ref() == name.as_bytes())
            .map(|adopted| adopted.project)
            .collect()
    }
}
