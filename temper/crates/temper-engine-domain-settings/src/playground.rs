//! In-process playground start and reset act continuations.
pub mod arrival;
pub mod laying;
pub mod person;
mod prelude;
pub mod tours;

const BRANCH_PREFIX: &[u8] = b"temper/";

pub use prelude::{Action, ArrivalAttempt, History, Stage};

use alloc::boxed::Box;
use jig_domain_contract::{
    Connector,
    ops::{Act, Actor, Op},
    requests::ApplicationScope,
};
use jig_domain_core::{self as core, engine::application};
use jig_domain_core_vocabulary::people;
use skein_lib::{Duration, Map, Queue, ReplyTo, Token};
use temper_engine_domain_boundary::routing::Work;
use temper_engine_domain_forge as forge;
#[derive(Hash, Debug)]
pub struct Context {
    pub sign_in: u64,
    pub key: [u8; 16],
    pub carried: Option<core::Carried>,
}
#[derive(Clone, Copy, Hash, Debug)]
pub struct Signer {
    pub sign_in: u64,
    pub party: u64,
    pub key: [u8; 16],
}
#[derive(Hash, Debug)]
pub struct Start {
    pub request: Token,
    pub forge: u16,
    pub signer: Signer,
    pub account: Option<u32>,
    pub project: Option<u32>,
}
#[derive(Clone, Copy, Hash, Debug)]
pub enum Reply {
    Account,
    Project,
    Uses,
    Adoption,
    Prelude,
    Reset { key: [u8; 16], act: forge::ResetAct },
}

/// The next root action after a live playground-start person reply.
#[derive(Debug)]
pub enum StartReply {
    Account,
    Project { account: u32, project: u32 },
    Adopt,
    Prelude(Option<people::Outcome>),
    Failed(forge::StartFailure),
}

#[derive(Hash, Debug)]
pub struct Calls {
    contexts: Map<Token, (Context, u64)>,
    start: Option<Start>,
    replies: Map<Token, (Option<Token>, Reply)>,
    next_reply: u64,
}
impl Calls {
    #[must_use]
    pub fn new(limit: u32) -> Self {
        Self {
            contexts: Map::with_capacity(limit),
            start: None,
            replies: Map::with_capacity(limit),
            next_reply: u64::MAX,
        }
    }
    pub fn context_mut(&mut self, request: &Token) -> Option<&mut (Context, u64)> {
        self.contexts.get_mut(request)
    }
    #[must_use]
    pub fn start(&self) -> Option<&Start> {
        self.start.as_ref()
    }
    pub fn start_mut(&mut self) -> Option<&mut Start> {
        self.start.as_mut()
    }
    pub fn begin(&mut self, start: Start) {
        self.start = Some(start);
    }
    pub fn finish(&mut self) {
        self.start = None;
    }
    pub fn take_start(&mut self) -> Option<Start> {
        self.start.take()
    }
    pub fn take_context(&mut self, request: &Token) -> Option<Context> {
        let (context, _) = self.contexts.remove(request)?;
        Some(context)
    }
    pub fn stage(&mut self, request: Token, context: Context, party: u64) {
        self.contexts.insert(request, (context, party)).expect("bounded playground starts");
    }
    #[must_use]
    pub fn full(&self) -> bool {
        self.contexts.len() == self.contexts.capacity()
    }
    #[must_use]
    pub fn awaiting(&self, token: &Token) -> bool {
        self.replies.contains_key(token)
    }
    pub fn take_reply(&mut self, token: &Token) -> Option<(Option<Token>, Reply)> {
        self.replies.remove(token)
    }
    pub fn start_reply(&mut self, current: Option<Token>, token: Token, reply: people::Reply) -> Option<StartReply> {
        use people::{Outcome, Reply as PersonReply};
        let (request, phase) = self.take_reply(&token).expect("playground reply");
        let start = self.start.as_mut()?;
        if request != Some(start.request) || current != request {
            return None;
        }
        let outcome = match reply {
            PersonReply::Outcome(outcome) => Some(outcome),
            PersonReply::SignedIn { .. }
            | PersonReply::SignedOut
            | PersonReply::Again(_)
            | PersonReply::Full { .. }
            | PersonReply::Refused(_)
            | PersonReply::Signer(_) => None,
        };
        let next = match phase {
            Reply::Account => {
                if let Some(Outcome::AccountKeyKept { .. }) = outcome {
                    StartReply::Account
                } else {
                    StartReply::Failed(forge::StartFailure::Account)
                }
            }
            Reply::Project => {
                if let Some(Outcome::ProjectMade { project }) = outcome {
                    start.project = Some(project);
                    let account = start.account.expect("scripted account");
                    StartReply::Project { account, project }
                } else {
                    StartReply::Failed(forge::StartFailure::Adoption)
                }
            }
            Reply::Uses => {
                if let Some(Outcome::AccountChanged) = outcome {
                    StartReply::Adopt
                } else {
                    StartReply::Failed(forge::StartFailure::Account)
                }
            }
            Reply::Adoption => StartReply::Failed(forge::StartFailure::Adoption),
            Reply::Prelude => StartReply::Prelude(outcome),
            Reply::Reset { .. } => unreachable!("people start reply"),
        };
        Some(next)
    }

    pub fn next_reply(&mut self, reason: &'static str) -> Token {
        let token = Token::new(self.next_reply);
        self.next_reply = self.next_reply.checked_sub(1).expect(reason);
        token
    }
    pub fn reply_to(&mut self, phase: Reply) -> ReplyTo {
        let token = self.next_reply("playground reply sequence");
        let request = match phase {
            Reply::Account | Reply::Project | Reply::Uses | Reply::Adoption | Reply::Prelude => {
                Some(self.start.as_ref().expect("active start").request)
            }
            Reply::Reset { .. } => None,
        };
        self.replies.insert(token, (request, phase)).expect("bounded playground replies");
        ReplyTo::new(token)
    }
}

impl Calls {
    pub fn add_account(&mut self, provider: u32, carried: core::Carried) -> Work {
        let op = Op::AccountChange {
            holder: people::AccountHolder::Deployment,
            change: people::AccountChange::AddKey { provider, join: None, digest: carried.digest },
        };
        self.act(Reply::Account, b"account", ApplicationScope::Own, op, Some(core::Carrying::Key(carried)))
    }

    #[expect(clippy::disallowed_methods, reason = "the composition supplies story bytes; MakeProject takes a string")]
    pub fn make_project(&mut self, policy: u32, name: &[u8]) -> Option<Work> {
        let name = Box::from(::core::str::from_utf8(name).ok()?);
        Some(self.act(
            Reply::Project,
            b"project",
            ApplicationScope::Deployment,
            Op::MakeProject { name, policy, maker: None },
            None,
        ))
    }

    pub fn set_uses(&mut self, account: u32, project: u32) -> Work {
        let op = Op::AccountChange {
            holder: people::AccountHolder::Deployment,
            change: people::AccountChange::SetUses { account, uses: Some(Box::new([people::Use::Project(project)])) },
        };
        self.act(Reply::Uses, b"uses", ApplicationScope::Own, op, None)
    }

    fn act(
        &mut self,
        phase: Reply,
        purpose: &[u8],
        scope: ApplicationScope,
        op: Op,
        carrying: Option<core::Carrying>,
    ) -> Work {
        let signer = self.start().expect("active start").signer;
        let key = key(signer.key, purpose);
        let reply = self.reply_to(phase);
        party_act(signer.sign_in, key, reply, scope, op, carrying)
    }
}

fn party_act(
    sign_in: u64,
    key: [u8; 16],
    reply: ReplyTo,
    scope: ApplicationScope,
    op: Op,
    carrying: Option<core::Carrying>,
) -> Work {
    Work::Engine(core::Event::Party(core::engine::party::In::Act {
        act: Box::new(Act::one(Actor::Party { reply, sign_in, key }, scope, op)),
        carrying,
        models: Box::new([]),
    }))
}

#[must_use]
pub fn chat_grace(facts: &jig_domain_contract::settings::Facts) -> Option<Duration> {
    // Temper's chat template (temper/docs/design/protocol/configuration/README.md, 2).
    const CHAT_TEMPLATE: u32 = 1;
    for template in &facts.current.templates {
        if template.number == CHAT_TEMPLATE {
            return template.grace;
        }
    }
    None
}

#[must_use]
pub fn adoption(project: u32, forge: u16, host: Box<[u8]>, story: &forge::playground_story::Story) -> forge::Adoption {
    adoption_at(project, forge, host, story.owner.clone(), story.name.clone(), story.landing.clone())
}

fn adoption_at(
    project: u32,
    forge: u16,
    host: Box<[u8]>,
    owner: Box<[u8]>,
    name: Box<[u8]>,
    landing: Box<[u8]>,
) -> forge::Adoption {
    forge::Adoption {
        project,
        home: true,
        forge,
        host,
        owner,
        name,
        prefix: Box::from(BRANCH_PREFIX),
        role: forge::Role::Owned,
        landing,
        ci: true,
        checks: Box::new([]),
    }
}

pub fn reset(
    calls: &mut Calls,
    work: &mut Queue<Work>,
    connector_number: u16,
    grace: Option<Duration>,
    key: [u8; 16],
    act: forge::ResetAct,
) {
    let reply_to = calls.reply_to(Reply::Reset { key, act });
    let (scope, op) = match act {
        forge::ResetAct::RemoveProject { project } => (ApplicationScope::Project(project), Op::RemoveProject { grace }),
        forge::ResetAct::RemoveAccount { account } => (ApplicationScope::Deployment, Op::RemoveAccount { account }),
    };
    work.push(Work::Engine(jig_domain_core::Event::Application(application::In::Act {
        act: Box::new(Act::one(
            Actor::Deployment { connector: Connector(connector_number), key, reply: Some(reply_to) },
            scope,
            op,
        )),
        carrying: None,
        models: Box::new([]),
    })));
}

pub fn acted(
    calls: &mut Calls,
    work: &mut Queue<Work>,
    token: Token,
    outcome: people::Outcome,
) -> Option<&'static [u8]> {
    let (_, phase) = calls.replies.remove(&token).expect("reset reply");
    let (key, act) = match phase {
        Reply::Reset { key, act } => (key, act),
        Reply::Account | Reply::Project | Reply::Uses | Reply::Adoption | Reply::Prelude => {
            unreachable!("reset act reply")
        }
    };
    let (keep, why) = match outcome {
        people::Outcome::Again(_) => (true, None),
        people::Outcome::Refused(people::Refused {
            at: None,
            why: people::Why::Refusal(people::Refusal::NotOffered),
        }) => (
            true,
            Some(match act {
                forge::ResetAct::RemoveProject { .. } => {
                    b"the forge connector is not granted remove_project (engine.acts)".as_slice()
                }
                forge::ResetAct::RemoveAccount { .. } => {
                    b"the forge connector is not granted remove_account (engine.acts)".as_slice()
                }
            }),
        ),
        people::Outcome::Refused(people::Refused {
            at: None,
            why: people::Why::Refusal(people::Refusal::Role { held: None }),
        }) => (true, Some(b"no first owner configured".as_slice())),
        people::Outcome::Restored { .. }
        | people::Outcome::Refused(_)
        | people::Outcome::Compound { .. }
        | people::Outcome::AccountRemoved { .. }
        | people::Outcome::SettingsChanged { .. }
        | people::Outcome::MovedToNewest { .. }
        | people::Outcome::BudgetsSet { .. }
        | people::Outcome::Renamed { .. }
        | people::Outcome::ProjectMade { .. }
        | people::Outcome::ProjectRemoved { .. }
        | people::Outcome::VisibilitySet { .. }
        | people::Outcome::Created { .. }
        | people::Outcome::MarkedSeen { .. }
        | people::Outcome::Applied { .. }
        | people::Outcome::SignedOut
        | people::Outcome::NoteEdited { .. }
        | people::Outcome::ServiceMade { .. }
        | people::Outcome::ServiceReissued { .. }
        | people::Outcome::Adopted { .. }
        | people::Outcome::Proposed { .. }
        | people::Outcome::Withdrawn { .. }
        | people::Outcome::Left { .. }
        | people::Outcome::Stopped { .. }
        | people::Outcome::Concluded { .. }
        | people::Outcome::Cancelled { .. }
        | people::Outcome::Released { .. }
        | people::Outcome::PersonTaken { .. }
        | people::Outcome::PersonHandedBack { .. }
        | people::Outcome::PersonAnswered { .. }
        | people::Outcome::Moved { .. }
        | people::Outcome::ProposalDecided { .. }
        | people::Outcome::Said { .. }
        | people::Outcome::QuestionAnswered { .. }
        | people::Outcome::Amended { .. }
        | people::Outcome::RolesSet { .. }
        | people::Outcome::PolicyChanged { .. }
        | people::Outcome::PoolSet { .. }
        | people::Outcome::EscalationDecided { .. }
        | people::Outcome::AccountSignInStarted { .. }
        | people::Outcome::AccountFinishing { .. }
        | people::Outcome::AccountSignedOut { .. }
        | people::Outcome::AccountKeyKept { .. }
        | people::Outcome::AccountProgramDeclared { .. }
        | people::Outcome::AccountReading { .. }
        | people::Outcome::AccountLoginAsked { .. }
        | people::Outcome::WorkerPauseAsked { .. }
        | people::Outcome::AccountChanged
        | people::Outcome::AccountMovingOut { .. }
        | people::Outcome::Lifted { .. }
        | people::Outcome::AccountMovedIn { .. } => (false, None),
    };
    work.push(Work::Forge(forge::Event::ResetActAnswered { key, keep }));
    why
}

#[must_use]
pub fn key(original: [u8; 16], purpose: &[u8]) -> [u8; 16] {
    let mut hash = skein_lib::sha256::Sha256::new();
    hash.update(b"temper playground start\0");
    hash.update(&original);
    hash.update(purpose);
    hash.finish().get(..16).expect("digest prefix").try_into().expect("16-byte key")
}
