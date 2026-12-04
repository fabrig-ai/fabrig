//! In-process playground start and reset act continuations.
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
#[derive(Hash, Debug)]
pub struct Start {
    pub request: Token,
    pub forge: u16,
    pub account: Option<u32>,
    pub project: Option<u32>,
}
#[derive(Clone, Copy, Hash, Debug)]
pub enum Reply {
    Account,
    Project,
    Uses,
    Adoption,
    Reset { key: [u8; 16], act: forge::ResetAct },
}

#[derive(Hash, Debug)]
pub struct Calls {
    contexts: Map<Token, Context>,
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
    #[must_use]
    pub fn context(&self, request: &Token) -> Option<&Context> {
        self.contexts.get(request)
    }
    pub fn context_mut(&mut self, request: &Token) -> Option<&mut Context> {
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
        self.contexts.remove(request)
    }
    pub fn stage(&mut self, request: Token, context: Context) {
        self.contexts.insert(request, context).expect("bounded playground starts");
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
    pub fn next_reply(&mut self, reason: &'static str) -> Token {
        let token = Token::new(self.next_reply);
        self.next_reply = self.next_reply.checked_sub(1).expect(reason);
        token
    }
    pub fn reply_to(&mut self, phase: Reply) -> ReplyTo {
        let token = self.next_reply("playground reply sequence");
        let request = match phase {
            Reply::Account | Reply::Project | Reply::Uses | Reply::Adoption => {
                Some(self.start.as_ref().expect("active start").request)
            }
            Reply::Reset { .. } => None,
        };
        self.replies.insert(token, (request, phase)).expect("bounded playground replies");
        ReplyTo::new(token)
    }
}

pub fn fail(calls: &mut Calls, work: &mut Queue<Work>, why: forge::StartFailure) {
    calls.start = None;
    work.push(Work::Forge(forge::Event::PlaygroundFailed { why }));
}

pub fn adopted(calls: &mut Calls, work: &mut Queue<Work>, token: Token, outcome: Option<forge::Answered>) {
    let (request, phase) = calls.replies.remove(&token).expect("adoption reply");
    let Some(start) = &calls.start else { return };
    if request != Some(start.request) {
        return;
    }
    match phase {
        Reply::Adoption => {}
        Reply::Account | Reply::Project | Reply::Uses | Reply::Reset { .. } => unreachable!("adoption reply"),
    }
    let success = match outcome {
        Some(forge::Answered::Adopt(forge::ApplicationOutcome::Adopted(_))) => true,
        Some(
            forge::Answered::Adopt(
                forge::ApplicationOutcome::Work(_)
                | forge::ApplicationOutcome::Opened { .. }
                | forge::ApplicationOutcome::OpenRefused(_)
                | forge::ApplicationOutcome::WaysPushed(_)
                | forge::ApplicationOutcome::WaysWriting(_)
                | forge::ApplicationOutcome::WaysWriteFailed(_)
                | forge::ApplicationOutcome::OfferLanding { .. }
                | forge::ApplicationOutcome::OfferStarted { .. }
                | forge::ApplicationOutcome::LandRefused { .. }
                | forge::ApplicationOutcome::Follow(_)
                | forge::ApplicationOutcome::CoreRefused(_)
                | forge::ApplicationOutcome::ForgeRefused(_)
                | forge::ApplicationOutcome::MakeKept
                | forge::ApplicationOutcome::MakeRefused(_),
            )
            | forge::Answered::Tier(_)
            | forge::Answered::Follow(_)
            | forge::Answered::Make(_)
            | forge::Answered::SetUp(_)
            | forge::Answered::Device(_)
            | forge::Answered::SetAway(_)
            | forge::Answered::Overturn(_)
            | forge::Answered::FileFinding(_)
            | forge::Answered::HandFinding(_)
            | forge::Answered::TriageFinding(_)
            | forge::Answered::Looked(_)
            | forge::Answered::Dismiss(_)
            | forge::Answered::Attend(_)
            | forge::Answered::RemoveForge(_)
            | forge::Answered::StartPlayground(_)
            | forge::Answered::EndPlayground(_)
            | forge::Answered::Connect(_)
            | forge::Answered::Install(_)
            | forge::Answered::LinkAccount(_)
            | forge::Answered::Accept(_)
            | forge::Answered::Reachable(_)
            | forge::Answered::Work(_)
            | forge::Answered::WaysRefused { .. },
        )
        | None => false,
    };
    if success {
        if let Some(start) = calls.start.take() {
            work.push(Work::Forge(forge::Event::PlaygroundMade {
                project: start.project.expect("project"),
                account: start.account.expect("account"),
            }));
        }
    } else {
        fail(calls, work, forge::StartFailure::Adoption);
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
        Reply::Account | Reply::Project | Reply::Uses | Reply::Adoption => unreachable!("reset act reply"),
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
