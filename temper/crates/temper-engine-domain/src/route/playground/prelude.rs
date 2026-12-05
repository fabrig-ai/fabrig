//! Route the prelude's signed-in admissions and replies.
mod person;

use super::{ArrivalAttempt, Domain, Env, History, Limits, Reply, Work, applications, fail, forge, people, reply_to};
use crate::Application;
use forge::playground_story::Story;
use jig_domain_contract::requests::ApplicationScope;
use skein_lib::{ReplyTo, Token, sha256};
use temper_engine_domain_settings::playground::{Action, Stage};

pub(super) fn adopted(domain: &mut Domain) {
    let start = domain.playground_calls.start().expect("admitted adoption belongs to the start");
    domain.playground_history = Some(History::new(start));
    domain.work.push(Work::Forge(forge::Event::PlaygroundAdopted { request: start.request }));
}

pub(crate) fn arriving(domain: &Domain) -> Option<&ArrivalAttempt> {
    let attempt = domain.playground_history.as_ref()?.arriving()?;
    if super::live(domain, Some(attempt.request)) { Some(attempt) } else { None }
}

pub(crate) fn arrived(domain: &mut Domain, request: Token) {
    if let Some(attempt) = arriving(domain)
        && attempt.request == request
    {
        complete(domain, request);
    }
}

fn complete(domain: &mut Domain, request: Token) {
    domain.playground_history = None;
    domain.playground_calls.finish();
    domain.work.push(Work::Forge(forge::Event::PlaygroundMade { request }));
}

fn story(domain: &Domain) -> &Story {
    &domain.forge.playground_config().expect("active playground has a story").story
}

fn refuse(domain: &mut Domain) {
    let history = domain.playground_history.as_ref().expect("active history");
    let why = history.failure(story(domain));
    fail(domain, why);
}

pub(super) fn advance(domain: &mut Domain, env: &Env<Limits>) -> bool {
    let Some(history) = &mut domain.playground_history else { return false };
    let project = history.attempt().project;
    let request = history.attempt().request;
    match history.advance(&domain.forge) {
        Action::Wait => return false,
        Action::Continue => {}
        Action::Complete => complete(domain, request),
        Action::Refuse => refuse(domain),
        Action::Ways => match super::super::work::catalog(domain, project) {
            Ok(_) => {
                begin(domain, Stage::Acknowledging, Application::Dismiss { what: forge::PersonFact::Ways { project } });
            }
            Err(super::super::work::Refusal::Unread) => return false,
            Err(
                super::super::work::Refusal::Unresolved(_)
                | super::super::work::Refusal::Damaged { .. }
                | super::super::work::Refusal::Approval(_)
                | super::super::work::Refusal::Words(_)
                | super::super::work::Refusal::Core(_),
            ) => refuse(domain),
        },
        Action::Baseline => {
            begin(domain, Stage::Baselining, Application::Looked { project, act: forge::LookAct::Read });
        }
        Action::SetTriager(task) => person::set_triager(domain, project, task),
        Action::Create { shape, words } => person::create(domain, env, shape, words),
        Action::Admit(request) => begin(domain, Stage::Acting, request),
    }
    true
}

fn signer(domain: &mut Domain, stage: Stage) -> (ReplyTo, u64, [u8; 16], u32) {
    let history = domain.playground_history.as_mut().expect("active history");
    let project = history.attempt().project;
    let original = domain.playground_calls.start().expect("start signer").signer.key;
    let signer = history.sign(stage, original);
    (reply_to(domain, Reply::Prelude), signer.sign_in, signer.key, project)
}

pub(super) fn refresh(domain: &mut Domain, project: u32) {
    begin(domain, Stage::Arrival, Application::Looked { project, act: forge::LookAct::Refresh });
}

fn begin(domain: &mut Domain, stage: Stage, request: Application) {
    let (reply_to, sign_in, key, project) = signer(domain, stage);
    applications::start(
        domain,
        applications::Admission {
            reply_to,
            sign_in,
            key,
            digest: sha256::digest(&key),
            scope: ApplicationScope::Project(project),
            carried: None,
        },
        request,
    );
}

pub(super) fn application(domain: &mut Domain, answer: Option<forge::Answered>) {
    let story = &domain.forge.playground_config().expect("active playground has a story").story;
    let history = domain.playground_history.as_mut().expect("prelude reply belongs to history");
    if !history.application(story, answer) {
        refuse(domain);
    }
}

pub(super) fn person(domain: &mut Domain, outcome: Option<people::Outcome>) {
    let story = &domain.forge.playground_config().expect("active playground has a story").story;
    let history = domain.playground_history.as_mut().expect("prelude reply belongs to history");
    if !history.person(story, outcome) {
        refuse(domain);
    }
}
