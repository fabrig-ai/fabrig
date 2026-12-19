//! Repositories a person asks a managed Forgejo to make, at domain level: a copy of a public repository or an empty one
//! with the starter workflow, each adopted as the home of a project of its own, without HTTP.
use crate::{D, people};
use skein_lib::Token;
use temper_engine_domain as engine;
use temper_engine_domain_forge as forge_top;

/// The host a project's repositories name their forge by.
pub(crate) const HOST: &[u8] = b"forgejo.test";

/// A repository a person asked, not yet answered: `D::answered` gives the answer.
#[derive(Clone, Copy)]
pub struct MakeAsk(Token);

/// A repository being made, as the root shows its row: what it is made from and for which project.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Making {
    /// The repository asked, "org/name".
    pub full: String,
    /// The address it is copied from, where it is a copy.
    pub copy: Option<String>,
    /// The project it is made for and whether it is to be that project's home, where it has a project.
    pub into: Option<(u32, bool)>,
    pub state: forge_top::MakingState,
}

impl D {
    /// A public repository `owner`/`name` of the fake Forgejo, with `files` (path, content) on its main beside its
    /// README: the address a copy of it names.
    pub fn forgejo_public_repository(&mut self, owner: &str, name: &str, files: &[(&str, &str)]) -> String {
        let files: Vec<(&[u8], &[u8])> =
            files.iter().map(|(path, content)| (path.as_bytes(), content.as_bytes())).collect();
        let address = self.world.forgejo_public_repository(owner.as_bytes(), name.as_bytes(), &files);
        String::from_utf8(address).expect("an address is text")
    }

    /// The person asks the forge to make `org`/`name`, a copy of the public repository at `from` or an empty one, as
    /// the home of a project of its own: what the root answers, once the deployment is quiet.
    pub fn make_repository(&mut self, forge: u16, org: &str, name: &str, from: Option<&str>) -> forge_top::MakeAnswer {
        let ask = self.ask_repository(forge, org, name, from, None);
        self.run_until_quiet();
        self.answered(ask)
    }

    /// The person asks the forge to make `org`/`name`, a copy of the public repository at `from` or an empty one, into
    /// the project `into` (its number, and whether it is to be its home), or as the home of a project of its own made
    /// for it: sent and not waited for.
    pub fn ask_repository(
        &mut self,
        forge: u16,
        org: &str,
        name: &str,
        from: Option<&str>,
        into: Option<(u32, bool)>,
    ) -> MakeAsk {
        let (project, home) = match into {
            Some(into) => into,
            None => (self.make_project(&format!("{org}-{name}")), true),
        };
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

    /// Dismiss a failed making in this project, as its page allows, and return the answer.
    pub fn dismiss_making(&mut self, forge: u16, project: u32, org: &str, name: &str) -> forge_top::MakeAnswer {
        let ask = self.send_making(forge_top::Ask::DismissMaking {
            forge,
            org: org.as_bytes().into(),
            name: name.as_bytes().into(),
            into: Some(project),
        });
        self.run_until_quiet();
        self.answered(ask)
    }

    fn send_making(&mut self, ask: forge_top::Ask) -> MakeAsk {
        let key = self.next_key();
        let reply = Token::new(u64::from(key));
        self.world.send(engine::Event::Party(engine::PartyInput::Application {
            scope: people::ApplicationScope::Deployment,
            reply_to: skein_lib::ReplyTo::new(reply),
            sign_in: self.world.signed_in.expect("deployment owner signed in"),
            key: [key; 16],
            digest: [key; 32],
            carried: None,
            request: engine::Application::Forge(ask),
        }));
        MakeAsk(reply)
    }

    /// The answer the root gave an ask, once there is one.
    pub fn answered(&mut self, ask: MakeAsk) -> forge_top::MakeAnswer {
        match self.world.setup.answers.iter().rev().find(|(to, _)| *to == ask.0) {
            Some((_, engine::ApplicationAnswer::Make(answer))) => *answer,
            Some((_, answer)) => panic!("a making's answer: {answer:?}"),
            None => panic!("no answer to the making {:?}", ask.0),
        }
    }

    /// The forge's rows of repositories being made, as the root shows them, with what each is made from and for: a made
    /// one is gone once adopted.
    pub fn making(&mut self, forge: u16) -> Vec<Making> {
        let forges = self.world.root.forges();
        let row = forges.rows.iter().find(|row| row.number == forge).unwrap_or_else(|| panic!("no forge {forge}"));
        row.makings
            .iter()
            .map(|making| Making {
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
