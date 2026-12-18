//! The repositories of one project, at domain level: a second repository adopted or made into a project that has
//! its home, a first repository the forge made at set up adopted by the first-home request, and a failed making
//! dismissed, each as the person's pages ask it.
use crate::{D, people};
use skein_lib::{ReplyTo, Token};
use temper_engine_domain as engine;
use temper_engine_domain_forge as forge_top;

/// The host the project's repositories name their forge by.
const HOST: &[u8] = b"forgejo.test";

/// A repository asked into a project, not yet answered: `D::answered_into` gives the answer.
#[derive(Clone, Copy)]
pub struct IntoAsk(Token);

/// A repository being made, as the root shows its row: what it is made from and for which project.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct MakingFor {
    /// The repository asked, "org/name".
    pub full: String,
    /// The address it is copied from, where it is a copy.
    pub copy: Option<String>,
    /// The project it is made for and whether it is to be that project's home, where it has a project.
    pub into: Option<(u32, bool)>,
    pub state: forge_top::MakingState,
}

impl D {
    /// A project of its own, made by the owner, named `name`: its number.
    pub fn project_named(&mut self, name: &str) -> u32 {
        self.make_project(name)
    }

    /// A person adopts the repository `owner`/`name` of the managed Forgejo as the home of a new project of its own:
    /// the project, and the answer they see, once the deployment is quiet.
    pub fn adopt_forgejo_as_home(
        &mut self,
        forge: u16,
        owner: &str,
        name: &str,
    ) -> (u32, forge_top::ApplicationOutcome) {
        self.adoption(forge, HOST, owner, name)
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
        let request = forge_top::Adoption {
            project,
            home,
            forge,
            host: Box::from(HOST),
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

    /// The person asks the forge to make `org`/`name`, a copy of the public repository at `from` or an empty one,
    /// into the existing project `project`, as its home or not: not waited for.
    pub fn ask_repository_into(
        &mut self,
        forge: u16,
        project: u32,
        org: &str,
        name: &str,
        from: Option<&str>,
        home: bool,
    ) -> IntoAsk {
        let from = match from {
            Some(address) => forge_top::MakeFrom::Copy { address: address.as_bytes().into() },
            None => forge_top::MakeFrom::Empty,
        };
        let into = Some(forge_top::MakeInto { project, home, host: HOST.into() });
        let ask = forge_top::Ask::MakeRepository {
            forge,
            org: org.as_bytes().into(),
            name: name.as_bytes().into(),
            from,
            into,
        };
        self.send_making(ask)
    }

    /// The answer the root gave an ask into a project, once there is one.
    pub fn answered_into(&mut self, ask: IntoAsk) -> forge_top::MakeAnswer {
        match self.world.setup.answers.iter().rev().find(|(to, _)| *to == ask.0) {
            Some((_, engine::ApplicationAnswer::Make(answer))) => *answer,
            Some((_, answer)) => panic!("a making's answer: {answer:?}"),
            None => panic!("no answer to the making {:?}", ask.0),
        }
    }

    /// The person dismisses the failed row of `org`/`name` of the project `project`: what the root answers, once the
    /// deployment is quiet.
    pub fn dismiss_making(&mut self, forge: u16, project: u32, org: &str, name: &str) -> forge_top::MakeAnswer {
        let ask = forge_top::Ask::DismissMaking {
            forge,
            org: org.as_bytes().into(),
            name: name.as_bytes().into(),
            into: Some(project),
        };
        let ask = self.send_making(ask);
        self.run_until_quiet();
        self.answered_into(ask)
    }

    fn send_making(&mut self, ask: forge_top::Ask) -> IntoAsk {
        let key = self.next_key();
        let reply = Token::new(u64::from(key));
        self.world.send(engine::Event::Party(engine::PartyInput::Application {
            scope: people::ApplicationScope::Deployment,
            reply_to: ReplyTo::new(reply),
            sign_in: self.world.signed_in.expect("deployment owner signed in"),
            key: [key; 16],
            digest: [key; 32],
            carried: None,
            request: engine::Application::Forge(ask),
        }));
        IntoAsk(reply)
    }

    /// The forge's rows of repositories being made, as the root shows them, with what each is made from and for.
    pub fn making_for(&mut self, forge: u16) -> Vec<MakingFor> {
        let forges = self.world.root.forges();
        let row = forges.rows.iter().find(|row| row.number == forge).unwrap_or_else(|| panic!("no forge {forge}"));
        row.makings
            .iter()
            .map(|making| MakingFor {
                full: format!(
                    "{}/{}",
                    String::from_utf8_lossy(&making.key.org),
                    String::from_utf8_lossy(&making.key.name)
                ),
                copy: match &making.from {
                    forge_top::MakeFrom::Copy { address } => Some(String::from_utf8_lossy(address).into_owned()),
                    forge_top::MakeFrom::Empty => None,
                },
                into: making.into.as_ref().map(|into| (into.project, into.home)),
                state: making.state.clone(),
            })
            .collect()
    }
}
