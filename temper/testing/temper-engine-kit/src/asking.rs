//! What an asking chat is told of the deployment: the facts its `see` reads answer, as the root
//! gave them and before the text that renders them (`temper-engine-smith`'s `settings` words that).
use crate::D;
use crate::script::{Act, Who};
use jig_domain_people::Role;
use temper_engine_domain as engine;
use temper_engine_domain::Tool;

/// A repository the chat is told of: its forge's host, its name there and the branch its work lands in.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Repository {
    pub host: String,
    /// `OWNER/NAME`.
    pub name: String,
    pub landing: String,
}

/// A person of the chat's project, as the chat is told of them.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Member {
    /// The party number a `Person` has.
    pub party: u64,
    /// Where the person has signed in: what they are called, none where they have not.
    pub login: String,
    pub role: Role,
    /// The chat's own person.
    pub you: bool,
}

/// What the root told a run's read: only an inventory names the project's repositories and people, and the models
/// that may be offered.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Facts {
    pub repositories: Vec<Repository>,
    pub people: Vec<Member>,
    /// The hosts of the forges whose own person the chat is told of, with their logins.
    pub forge_people: Vec<(String, String)>,
    /// The names of the models the project may offer.
    pub offer: Vec<String>,
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn role(number: u32) -> Role {
    match number {
        0 => Role::Owner,
        1 => Role::Maintainer,
        2 => Role::Member,
        3 => Role::Observer,
        role => Role::Policy { role },
    }
}

impl Facts {
    /// The facts of a `see` the root answered.
    pub(crate) fn of(answer: &engine::SeeAnswer) -> Self {
        match answer {
            engine::SeeAnswer::Settings(see) => {
                Self::from_parts(&see.repositories, &see.people, &see.forge_people, &see.offer)
            }
            _ => Self::default(),
        }
    }

    fn from_parts(
        repositories: &[engine::RepositoryIdentity],
        people: &[engine::ProjectPerson],
        forge_people: &[engine::ForgePerson],
        offer: &[engine::OfferedModel],
    ) -> Self {
        Self {
            repositories: repositories
                .iter()
                .map(|repository| Repository {
                    host: text(&repository.host),
                    name: format!("{}/{}", text(&repository.owner), text(&repository.name)),
                    landing: text(&repository.landing),
                })
                .collect(),
            people: people
                .iter()
                .map(|person| Member {
                    party: person.person,
                    login: text(&person.login),
                    role: role(person.role),
                    you: person.you,
                })
                .collect(),
            forge_people: forge_people.iter().map(|person| (text(&person.host), text(&person.login))).collect(),
            offer: offer.iter().map(|model| text(&model.name)).collect(),
        }
    }
}

impl D {
    /// What the root told the runs' reads, in order.
    #[must_use]
    pub fn reads(&self) -> &[Facts] {
        &self.reads
    }

    /// The chat's run reads the address `line` (`settings`, `settings charter 17`, `revisions`) and the facts the
    /// root told it come back.
    pub fn see(&mut self, chat: u64, line: &str) -> Facts {
        self.run_until_quiet();
        let tool = Tool::See { line: line.as_bytes().into(), from: 0, page: None };
        self.next(Who::Task(chat), Act::Call(vec![tool]));
        self.tell(chat, "Look");
        self.run_until_quiet();
        self.reads.last().cloned().unwrap_or_else(|| panic!("the chat's run read {line:?} and was told nothing"))
    }
}
