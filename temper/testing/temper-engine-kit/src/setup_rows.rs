//! The first repository a person asked at an owned forge's set up, as the forges' rows show it, and a set up asked
//! again after one failed.
use crate::{D, SetUpAnswer, people};
use skein_lib::{ReplyTo, Token};
use temper_engine_domain as engine;
use temper_engine_domain_forge as forge_top;

pub use temper_engine_domain_forge::{CreateStep, FirstState};

/// The first repository a forge's row names, with how its making stands.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct FirstRow {
    /// The repository asked, "org/name".
    pub full: String,
    pub state: FirstState,
}

impl D {
    /// The first repository the forge's row names, or none.
    pub fn first_repository(&mut self, forge: u16) -> Option<FirstRow> {
        let forges = self.world.root.forges();
        let row = forges.rows.iter().find(|row| row.number == forge).unwrap_or_else(|| panic!("no forge {forge}"));
        row.first.as_ref().map(|first| FirstRow {
            full: format!("{}/{}", String::from_utf8_lossy(&first.org), String::from_utf8_lossy(&first.repository)),
            state: first.state,
        })
    }

    /// A person asks the owned forge's set up again, with a first repository `org`/`repository`, after a set up
    /// failed: the answer they see. The box's preparation leaves another admin's token in the handover file first.
    pub fn set_up_first_again(&mut self, forge: u16, org: &str, repository: &str) -> SetUpAnswer {
        let admin = self.forgejo_user("second-admin", true);
        let token = self.forgejo_token(admin, "handover");
        self.world.handover_file(forge, Some(token.as_bytes()));
        let first = forge_top::SetUpFirst::Empty {
            org: org.as_bytes().into(),
            repository: repository.as_bytes().into(),
            playground: false,
            sample: false,
        };
        let ask = forge_top::Ask::SetUp { forge: forge_top::Making::Kept(forge), first };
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
        self.run_until_quiet();
        match self.world.setup.answers.iter().rev().find(|(to, _)| *to == reply) {
            Some((_, engine::ApplicationAnswer::SetUp(answer))) => *answer,
            other => panic!("a set up's answer: {other:?}"),
        }
    }
}

impl D {
    /// The person dismisses the failed making of `org`/`name` on the forge, as the project it was made into asks:
    /// what the root answers, once the deployment is quiet.
    pub fn dismiss_making_as_asked(&mut self, forge: u16, org: &str, name: &str) -> forge_top::MakeAnswer {
        let key = forge_top::MakingKey { forge, org: org.as_bytes().into(), name: name.as_bytes().into() };
        let into = self.world.root.making(&key).and_then(|row| row.into.as_ref().map(|into| into.project));
        let ask = forge_top::Ask::DismissMaking { forge, org: key.org, name: key.name, into };
        match self.apply(engine::Application::Forge(ask), None) {
            engine::ApplicationAnswer::Make(answer) => answer,
            answer => panic!("a dismissal's answer: {answer:?}"),
        }
    }
}
