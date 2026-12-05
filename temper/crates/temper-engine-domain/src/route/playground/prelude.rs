//! The start's ordered, signed-in admissions (temper/docs/design/protocol/setup/playground.md, 2).
mod person;

use super::{Domain, Env, Limits, Reply, Work, applications, arrival, fail, forge, key, people, reply_to};
use crate::{Application, StartChat};
use alloc::boxed::Box;
use forge::playground_story::{Act, Arrival, Story};
use jig_domain_contract::requests::ApplicationScope;
use skein_lib::{List, Map, Token, bytes, sha256};

#[derive(Hash, Debug)]
pub(crate) struct History {
    attempt: ArrivalAttempt,
    next: usize,
    stage: Stage,
    pub(super) observation: arrival::Observation,
}

#[derive(Hash, Debug)]
pub(crate) struct ArrivalAttempt {
    pub(crate) request: Token,
    pub(crate) project: u32,
    pub(crate) party: u64,
    pub(crate) sign_in: u64,
    pub(crate) forge: u16,
    tasks: Map<Box<[u8]>, u64>,
}

impl ArrivalAttempt {
    /// A named receipt belonging to this start, never resolved by a title search.
    pub(crate) fn task(&self, name: &[u8]) -> Option<u64> {
        self.tasks.get(name).copied()
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Stage {
    Ways,
    Acknowledging,
    Baseline,
    Baselining,
    Ready,
    Acting,
    SetTriager(u64),
    SettingTriager(u64),
    Arrival,
}

pub(super) fn adopted(domain: &mut Domain) {
    let start = domain.playground_calls.start().expect("admitted adoption belongs to the start");
    domain.playground_history = Some(History {
        attempt: ArrivalAttempt {
            request: start.request,
            project: start.project.expect("adopted in the playground project"),
            party: start.signer.party,
            sign_in: start.signer.sign_in,
            forge: start.forge,
            tasks: Map::uncapped(),
        },
        next: 0,
        stage: Stage::Ways,
        observation: arrival::Observation::new(),
    });
    domain.work.push(Work::Forge(forge::Event::PlaygroundAdopted { request: start.request }));
}

pub(crate) fn arriving(domain: &Domain) -> Option<&ArrivalAttempt> {
    let history = domain.playground_history.as_ref()?;
    if history.stage == Stage::Arrival && super::live(domain, Some(history.attempt.request)) {
        Some(&history.attempt)
    } else {
        None
    }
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

fn name(act: &Act) -> &[u8] {
    match act {
        Act::Chat { name, .. } | Act::Accept { name, .. } | Act::Work { name, .. } | Act::Triager { name, .. } => name,
        Act::Await { .. } => b"await",
    }
}

fn refuse(domain: &mut Domain) {
    let history = domain.playground_history.as_ref().expect("active history");
    let act = match history.stage {
        Stage::Ways | Stage::Acknowledging => b"keep-ways".as_slice(),
        Stage::Baseline | Stage::Baselining => b"brief-baseline".as_slice(),
        Stage::Ready | Stage::Acting | Stage::SetTriager(_) | Stage::SettingTriager(_) | Stage::Arrival => {
            name(story(domain).prelude.get(history.next).expect("refused act"))
        }
    };
    let act = bytes::copy_of(act.get(..act.len().min(256)).expect("bounded act name"));
    fail(domain, forge::StartFailure::Prelude { act });
}

fn marks(arrival: &Arrival) -> bool {
    !arrival.landed.is_empty()
        || arrival.question.is_some()
        || arrival.triager.is_some()
        || arrival.checking.is_some()
        || arrival.landing.is_some()
        || arrival.brief
}

pub(super) fn advance(domain: &mut Domain, env: &Env<Limits>) -> bool {
    let Some(history) = &domain.playground_history else { return false };
    let project = history.attempt.project;
    match history.stage {
        Stage::Ways => match super::super::work::catalog(domain, project) {
            Ok(_) => {
                begin(domain, Stage::Acknowledging, Application::Dismiss { what: forge::PersonFact::Ways { project } });
                true
            }
            Err(super::super::work::Refusal::Unread) => false,
            Err(
                super::super::work::Refusal::Unresolved(_)
                | super::super::work::Refusal::Damaged { .. }
                | super::super::work::Refusal::Approval(_)
                | super::super::work::Refusal::Words(_)
                | super::super::work::Refusal::Core(_),
            ) => {
                refuse(domain);
                true
            }
        },
        Stage::Baseline => {
            begin(domain, Stage::Baselining, Application::Looked { project, act: forge::LookAct::Read });
            true
        }
        Stage::Ready => advance_act(domain, env),
        Stage::SetTriager(task) => {
            person::set_triager(domain, project, task);
            true
        }
        Stage::Acknowledging | Stage::Baselining | Stage::Acting | Stage::SettingTriager(_) | Stage::Arrival => false,
    }
}

fn advance_act(domain: &mut Domain, env: &Env<Limits>) -> bool {
    let history = domain.playground_history.as_ref().expect("active history");
    let project = history.attempt.project;
    let story = story(domain);
    let Some(act) = story.prelude.get(history.next) else {
        if marks(&story.arrival) {
            domain.playground_history.as_mut().expect("active history").stage = Stage::Arrival;
            return false;
        }
        complete(domain, history.attempt.request);
        return true;
    };
    match act {
        Act::Await { landed } => {
            let Some(home) = arrival::story_home(domain, &history.attempt) else { return false };
            if !arrival::landed(domain, &history.attempt, home, landed) {
                return false;
            }
            // No admission or reply to bind; the next drain advances the following act.
            let history = domain.playground_history.as_mut().expect("active history");
            history.next = history.next.checked_add(1).expect("one step per act");
        }
        Act::Chat { words, ask_temper: true, .. } => person::create(domain, env, person::Shape::Ask, words.clone()),
        Act::Chat { words, ask_temper: false, .. } => begin(
            domain,
            Stage::Acting,
            Application::StartChat(Box::new(StartChat {
                project,
                words: words.clone(),
                budget: None,
                deadline: None,
                llm: None,
                after: Box::new([]),
            })),
        ),
        Act::Triager { words, .. } => person::create(domain, env, person::Shape::Triager, words.clone()),
        Act::Accept { chat, way, .. } => {
            let Some(task) = history.attempt.task(chat) else {
                refuse(domain);
                return true;
            };
            let Some(offer) = standing(domain, task, way) else { return false };
            begin(
                domain,
                Stage::Acting,
                Application::AcceptOffer(forge::AcceptOffer {
                    project,
                    task,
                    offer,
                    budget: forge::OpenBudget::AsAllowed,
                }),
            );
        }
        Act::Work { way, words, after, .. } => {
            let mut call = temper_engine_domain_ways::work::creation(project, words.clone());
            call.way = Some(way.clone());
            let mut dependencies = List::uncapped();
            for name in after {
                let Some(task) = history.attempt.task(name) else {
                    refuse(domain);
                    return true;
                };
                dependencies.push(task).expect("one dependency per name");
            }
            call.after = dependencies.into_boxed();
            begin(domain, Stage::Acting, Application::StartWork(Box::new(call)));
        }
    }
    true
}

fn standing(domain: &Domain, task: u64, way: &[u8]) -> Option<u32> {
    let copy = domain.forge.copy(task)?;
    // Landing offers may also be the legacy single offer. Pick the latest
    // standing exit of the named way, not the latest offer across all ways.
    let mut latest = None;
    if let Some(offer) = &copy.offer {
        latest = standing_number(offer, way);
    }
    for entry in &copy.offers {
        latest = latest.max(standing_number(&entry.offer, way));
    }
    latest
}

fn standing_number(offer: &forge::CopyOffer, way: &[u8]) -> Option<u32> {
    if offer.state == forge::CopyOfferState::Standing && offer.way.as_deref() == Some(way) {
        Some(offer.number)
    } else {
        None
    }
}

fn signer(domain: &mut Domain, stage: Stage) -> (skein_lib::ReplyTo, u64, [u8; 16], u32) {
    let history = domain.playground_history.as_mut().expect("active history");
    history.stage = stage;
    let index = u64::try_from(history.next).expect("act index").to_be_bytes();
    let purpose = match stage {
        Stage::Acknowledging => b"prelude-ways".as_slice(),
        Stage::Baselining => b"prelude-brief-baseline",
        Stage::Arrival => b"prelude-brief-refresh",
        Stage::Acting => b"prelude-act\0",
        Stage::SettingTriager(_) => b"prelude-triager\0",
        Stage::Ways | Stage::Baseline | Stage::Ready | Stage::SetTriager(_) => {
            unreachable!("an admission's stage")
        }
    };
    let project = history.attempt.project;
    let sign_in = history.attempt.sign_in;
    let original = domain.playground_calls.start().expect("start signer").signer.key;
    let key = key(original, &bytes::concat(&[purpose, &index]));
    (reply_to(domain, Reply::Prelude), sign_in, key, project)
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
    let history = domain.playground_history.as_ref().expect("prelude reply belongs to history");
    if history.stage == Stage::Acknowledging
        && let Some(forge::Answered::Dismiss(forge::DismissAnswer::Dismissed)) = answer
    {
        let next = if story(domain).arrival.brief { Stage::Baseline } else { Stage::Ready };
        domain.playground_history.as_mut().expect("active history").stage = next;
        return;
    }
    if history.stage == Stage::Baselining
        && let Some(forge::Answered::Looked(forge::LookedAnswer::Looked)) = answer
    {
        domain.playground_history.as_mut().expect("active history").stage = Stage::Ready;
        return;
    }
    if history.stage == Stage::Arrival {
        // Refresh is an ordinary request; only its committed status report can satisfy the mark.
        return;
    }
    if history.stage == Stage::Acting {
        let act = story(domain).prelude.get(history.next).expect("sent act");
        if let (
            Act::Chat { ask_temper: false, .. } | Act::Work { .. },
            Some(forge::Answered::Work(forge::WorkOutcome::Started { task, .. })),
        ) = (act, &answer)
        {
            bind(domain, *task, &[]);
            return;
        }
        if let Act::Accept { goals, .. } = act {
            if let Some(forge::Answered::Adopt(forge::ApplicationOutcome::OfferLanding { task })) = &answer
                && goals.is_empty()
            {
                bind(domain, *task, &[]);
                return;
            }
            if let Some(forge::Answered::Adopt(forge::ApplicationOutcome::OfferStarted { task, goals: made, .. })) =
                &answer
                && goals.len() == made.len()
            {
                bind(domain, *task, made);
                return;
            }
        }
    }
    refuse(domain);
}

pub(super) fn person(domain: &mut Domain, outcome: Option<people::Outcome>) {
    let history = domain.playground_history.as_ref().expect("prelude reply belongs to history");
    let act = story(domain).prelude.get(history.next);
    if let Some(people::Outcome::Created { first, .. }) = &outcome
        && history.stage == Stage::Acting
    {
        if let Some(Act::Chat { ask_temper: true, .. }) = act {
            bind(domain, *first, &[]);
            return;
        }
        if let Some(Act::Triager { .. }) = act {
            domain.playground_history.as_mut().expect("active history").stage = Stage::SetTriager(*first);
            return;
        }
    }
    if let (Stage::SettingTriager(task), Some(Act::Triager { .. }), Some(people::Outcome::SettingsChanged { .. })) =
        (history.stage, act, outcome)
    {
        bind(domain, task, &[]);
        return;
    }
    refuse(domain);
}

fn bind(domain: &mut Domain, task: u64, made: &[u64]) {
    let history = domain.playground_history.as_ref().expect("active history");
    let act = story(domain).prelude.get(history.next).expect("sent act");
    let named = bytes::copy_of(name(act));
    let goals = if let Act::Accept { goals, .. } = act { goals.clone() } else { Box::new([]) };
    let history = domain.playground_history.as_mut().expect("active history");
    assert_eq!(goals.len(), made.len(), "validated receipt count");
    for (name, task) in [(named, task)].into_iter().chain(goals.into_iter().zip(made.iter().copied())) {
        if history.attempt.task(&name).is_some() {
            refuse(domain);
            return;
        }
        history.attempt.tasks.insert(name, task).expect("one task per story name");
    }
    history.next = history.next.checked_add(1).expect("one step per act");
    history.stage = Stage::Ready;
}
